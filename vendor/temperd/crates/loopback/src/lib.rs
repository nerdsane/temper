//! A loopback S3 server around `MemoryBucket`.
//!
//! This checks an adapter's requests, headers and error mapping, and gives a real-thread
//! test something to talk to. It does not check AWS.
use aws_sdk_s3::config::{Builder, Credentials, Region};
use axum::Router;
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response as HttpResponse};
use axum::routing::get;
use std::collections::BTreeMap;
use std::future::IntoFuture;
use std::sync::{Arc, Mutex};
use temper_sdk::determinism::time;
use temperd_dst::{MemoryBucket, sha256_base64};
use temperd_ownership::store::{Condition, Operation, Response};
use temperd_s3::Bucket;
use tokio::net::TcpListener;
use tokio::sync::{oneshot, watch};

pub const BUCKET: &str = "temperd-test";

/// One request a server answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Logged {
    /// When it arrived, in milliseconds on the monotonic clock.
    pub at_ms: u128,
    pub method: &'static str,
    pub key: String,
}

/// The bucket behind a server, which outlives any one node.
#[derive(Clone, Debug, Default)]
pub struct Store {
    bucket: Arc<Mutex<MemoryBucket>>,
    log: Arc<Mutex<Vec<Logged>>>,
    hold_files: Arc<Option<watch::Sender<bool>>>,
    delays: Arc<Mutex<Vec<Delay>>>,
}
/// How long the server takes over the requests this matches.
#[derive(Clone, Debug)]
struct Delay {
    method: Option<&'static str>,
    key_part: String,
    ms: u64,
}
impl Store {
    /// Requests of this method, or of any if `None`, whose key holds `key_part` wait this long
    /// before anything happens to them. The first delay that matches counts.
    pub fn delay(&self, method: Option<&'static str>, key_part: &str, ms: u64) {
        self.delays.lock().unwrap().push(Delay {
            method,
            key_part: key_part.to_owned(),
            ms,
        });
    }
    pub fn no_delays(&self) {
        self.delays.lock().unwrap().clear();
    }
    async fn wait_out_delay(&self, method: &str, key: &str) {
        let ms = self
            .delays
            .lock()
            .unwrap()
            .iter()
            .find(|d| d.method.is_none_or(|m| m == method) && key.contains(&d.key_part))
            .map_or(0, |d| d.ms);
        if ms > 0 {
            tokio::time::sleep(std::time::Duration::from_millis(ms)).await;
        }
    }
    /// A store that can hold back uploads of an actor's files.
    #[must_use]
    pub fn holding() -> Self {
        Self {
            hold_files: Arc::new(Some(watch::channel(false).0)),
            ..Self::default()
        }
    }
    /// Uploads of an actor's files wait while this is true.
    pub fn hold_files(&self, hold: bool) {
        if let Some(switch) = self.hold_files.as_ref() {
            switch.send_replace(hold);
        }
    }
    async fn wait_for_files(&self, key: &str) {
        let Some(switch) = self.hold_files.as_ref() else {
            return;
        };
        if !key.contains("/owner.json") && key.starts_with("actors/") {
            let mut held = switch.subscribe();
            let _ = held.wait_for(|hold| !hold).await;
        }
    }
    /// Run this store's server until `stop` fires, on the calling thread.
    pub fn serve_blocking(&self, listener: std::net::TcpListener, stop: oneshot::Receiver<()>) {
        // Enough threads that a large upload cannot hold a lease renewal back.
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(8)
            .enable_all()
            .build()
            .unwrap();
        listener.set_nonblocking(true).unwrap();
        runtime.block_on(async {
            let listener = TcpListener::from_std(listener).unwrap();
            serve(self.clone(), listener, stop).await;
        });
    }
    /// Every write so far.
    #[must_use]
    pub fn writes(&self) -> Vec<Logged> {
        self.log.lock().map_or_else(
            |_| vec![],
            |log| log.iter().filter(|l| l.method == "PUT").cloned().collect(),
        )
    }
    /// Every request so far.
    #[must_use]
    pub fn requests(&self) -> Vec<Logged> {
        self.log.lock().map_or_else(|_| vec![], |log| log.clone())
    }
    fn note(&self, method: &'static str, key: &str) {
        if let Ok(mut log) = self.log.lock() {
            log.push(Logged {
                at_ms: time::monotonic().as_millis(),
                method,
                key: key.to_owned(),
            });
        }
    }
    fn execute(&self, op: &Operation) -> Response {
        self.bucket.lock().unwrap().execute(op)
    }
}

fn failure(status: StatusCode, code: &str) -> HttpResponse {
    (
        status,
        [("content-type", "application/xml")],
        format!("<Error><Code>{code}</Code><Message>{code}</Message></Error>"),
    )
        .into_response()
}

async fn read(State(store): State<Store>, Path((_, key)): Path<(String, String)>) -> HttpResponse {
    store.wait_out_delay("GET", &key).await;
    store.note("GET", &key);
    let result = store.execute(&Operation::get(key));
    match result {
        Response::Found { etag, bytes } => ([("etag", etag)], bytes).into_response(),
        _ => failure(StatusCode::NOT_FOUND, "NoSuchKey"),
    }
}

async fn write(
    State(store): State<Store>,
    Path((_, key)): Path<(String, String)>,
    headers: HeaderMap,
    body: Bytes,
) -> HttpResponse {
    store.wait_for_files(&key).await;
    store.wait_out_delay("PUT", &key).await;
    store.note("PUT", &key);
    let header = |name| headers.get(name).and_then(|v| v.to_str().ok());
    // R2's status and body for an empty upload that named no length (a staging bucket, 1 December 2026).
    if header("content-length").is_none() {
        let body = concat!(
            r#"<?xml version="1.0" encoding="UTF-8"?><Error><Code>MissingContentLength</Code>"#,
            "<Message>You must provide the Content-Length HTTP header.</Message></Error>",
        );
        let xml = [("content-type", "application/xml")];
        return (StatusCode::LENGTH_REQUIRED, xml, body).into_response();
    }
    let condition = match (header("if-none-match"), header("if-match")) {
        (Some("*"), None) => Condition::Absent,
        (None, Some(tag)) => Condition::Matches(tag.into()),
        _ => return failure(StatusCode::BAD_REQUEST, "InvalidRequest"),
    };
    // Hashed here rather than under the bucket's lock, which every other request needs.
    if header("x-amz-checksum-sha256").is_some_and(|sum| sum != sha256_base64(&body)) {
        return failure(StatusCode::BAD_REQUEST, "BadDigest");
    }
    let result = store.execute(&Operation::put(key, condition, body.to_vec()));
    match result {
        Response::Stored { etag } => ([("etag", etag)], "").into_response(),
        _ => failure(StatusCode::PRECONDITION_FAILED, "PreconditionFailed"),
    }
}

async fn remove(
    State(store): State<Store>,
    Path((_, key)): Path<(String, String)>,
) -> HttpResponse {
    store.wait_out_delay("DELETE", &key).await;
    store.note("DELETE", &key);
    let result = store.execute(&Operation::delete(key));
    match result {
        Response::Deleted => StatusCode::NO_CONTENT.into_response(),
        _ => failure(StatusCode::INTERNAL_SERVER_ERROR, "InternalError"),
    }
}

/// `ListObjectsV2`: `GET /<bucket>?list-type=2&prefix=...&continuation-token=...`
async fn list(
    State(store): State<Store>,
    Query(query): Query<BTreeMap<String, String>>,
) -> HttpResponse {
    assert_eq!(query.get("list-type").map(String::as_str), Some("2"));
    let prefix = query.get("prefix").cloned().unwrap_or_default();
    let token = query.get("continuation-token").cloned();
    store.wait_out_delay("LIST", &prefix).await;
    store.note("LIST", &prefix);
    let result = store.execute(&Operation::list(prefix, token));
    let Response::Listed { keys, next } = result else {
        return failure(StatusCode::INTERNAL_SERVER_ERROR, "InternalError");
    };
    let contents: String = keys
        .iter()
        .map(|key| format!("<Contents><Key>{key}</Key></Contents>"))
        .collect();
    let truncated = next.is_some();
    let token = next.map_or(String::new(), |token| {
        format!("<NextContinuationToken>{token}</NextContinuationToken>")
    });
    (
        [("content-type", "application/xml")],
        format!(
            "<ListBucketResult><IsTruncated>{truncated}</IsTruncated>{token}{contents}</ListBucketResult>"
        ),
    )
        .into_response()
}

/// A client for a server at this address.
#[must_use]
pub fn client(endpoint: &str) -> Bucket {
    let config = Builder::new()
        .region(Region::new("us-east-1"))
        .credentials_provider(Credentials::new("local", "local", None, None, "test"));
    Bucket::new(config, BUCKET, Some(endpoint))
}

/// Serve this store on loopback until `stop` fires or is dropped.
pub async fn serve(store: Store, listener: TcpListener, stop: oneshot::Receiver<()>) {
    let app = Router::new()
        .route("/{bucket}/", get(list))
        .route("/{bucket}/{*key}", get(read).put(write).delete(remove))
        // S3 takes a snapshot of any size a node makes.
        .layer(DefaultBodyLimit::disable())
        .with_state(store);
    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            stop.await.ok();
        })
        .into_future()
        .await
        .unwrap();
}

/// Serve on loopback for the duration of `test`.
pub async fn with_server<F: AsyncFnOnce(Bucket)>(test: F) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let (stop, stopped) = oneshot::channel::<()>();
    let client_side = async {
        test(client(&endpoint)).await;
        stop.send(()).unwrap();
    };
    let ((), ()) = tokio::join!(serve(Store::default(), listener, stopped), client_side);
}
