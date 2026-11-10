//! What a real HTTP client does under the simulator, measured, on the stack `reqwest` is built on, against a real server on
//! loopback. Nothing in the simulator runs a future for it or wakes one: a schedule polls, with a waker that does nothing.
//!
//! - With no async runtime around it, as a handler written for production has, it panics at its first await.
//! - On a runtime of its own, with the handler awaiting the answer, the handler waits on real time, and a schedule's polls race
//!   the socket. On loopback the answer usually comes first, and then the call works, the number of polls in its trace depends on
//!   real time, and the run no longer reproduces. If the answer does not come within the cluster's polls, the handler is reported
//!   by name.
//! - Blocking on a runtime of its own works, and it stops the simulated world while it does. It is real I/O the run cannot
//!   repeat, and nothing here can tell.
//!
//! So a fake through `provide` is the supported route, as `names.rs` shows.
mod common;
use http_body_util::{BodyExt, Empty};
use hyper::body::Bytes;
use hyper_util::client::legacy::Client;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::rt::TokioExecutor;
use std::io::{Read as _, Write as _};
use std::net::TcpListener;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::Duration;
use temperd::*;
use temperd_testing::TestCluster;
use tokio::runtime::Runtime;
use tokio::sync::oneshot;

type Http = Client<HttpConnector, Empty<Bytes>>;

/// A real server, which answers every connection.
fn server() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut request = [0; 1024];
            let _ = stream.read(&mut request);
            let _ = stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok");
        }
    });
    address
}

/// A real server, which takes every connection and never answers.
fn silent_server() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    std::thread::spawn(move || {
        let mut held = vec![];
        for stream in listener.incoming() {
            held.push(stream);
        }
    });
    address
}

/// How a handler reaches the outside, which is what an application would provide at start.
struct Outside {
    url: String,
    client: Http,
    /// A runtime of the handler's own, for the two ways that use one.
    runtime: Option<Runtime>,
}

async fn fetch(client: &Http, url: String) -> std::result::Result<u64, String> {
    let response = client
        .get(
            url.parse()
                .map_err(|e: hyper::http::uri::InvalidUri| e.to_string())?,
        )
        .await
        .map_err(|e| e.to_string())?;
    let body = response
        .into_body()
        .collect()
        .await
        .map_err(|e| e.to_string())?;
    Ok(body.to_bytes().len() as u64)
}

#[derive(Clone, PartialEq, prost::Message)]
struct Fetch {
    /// 0 awaits the client here, 1 waits for a task on the client's runtime, 2 blocks on that runtime, 3 awaits a timer.
    #[prost(uint32, tag = "1")]
    how: u32,
}
#[derive(Clone, PartialEq, prost::Message)]
struct Fetched {
    #[prost(uint64, tag = "1")]
    bytes: u64,
}
impl prost::Name for Fetch {
    const NAME: &'static str = "Fetch";
    const PACKAGE: &'static str = "outside";
}
impl Message for Fetch {
    type Reply = Fetched;
}

#[actor(name = "fetcher", handles(Fetch))]
#[derive(Debug)]
struct Fetcher;
impl Actor for Fetcher {
    async fn activate(_: &mut Ctx<Self>) -> Result<Self> {
        Ok(Self)
    }
}
impl Handler<Fetch> for Fetcher {
    async fn handle(&mut self, msg: Fetch, ctx: &mut Ctx<Self>) -> Result<Fetched> {
        let outside = ctx.dep::<Outside>()?;
        let bytes = match msg.how {
            0 => fetch(&outside.client, outside.url.clone()).await?,
            1 => {
                let runtime = outside.runtime.as_ref().ok_or("no runtime")?;
                let (done, answer) = oneshot::channel();
                let (client, url) = (outside.client.clone(), outside.url.clone());
                runtime.spawn(async move {
                    let _ = done.send(fetch(&client, url).await);
                });
                answer.await.map_err(|e| e.to_string())??
            }
            2 => {
                let runtime = outside.runtime.as_ref().ok_or("no runtime")?;
                runtime.block_on(fetch(&outside.client, outside.url.clone()))?
            }
            _ => {
                tokio::time::sleep(Duration::from_millis(1)).await;
                0
            }
        };
        Ok(Fetched { bytes })
    }
}

fn cluster(runtime: Option<Runtime>) -> TestCluster {
    cluster_of(runtime, &server())
}

fn cluster_of(runtime: Option<Runtime>, address: &str) -> TestCluster {
    let url = format!("http://{address}/");
    // The client's builder needs no runtime to run under, only to do anything.
    let client = Client::builder(TokioExecutor::new()).build_http();
    TestCluster::builder()
        .register::<Fetcher>()
        .provide(Outside {
            url,
            client,
            runtime,
        })
        .start()
        .unwrap()
}

fn own_runtime() -> Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap()
}

#[test]
fn a_real_client_with_no_runtime_panics_and_the_call_says_why() {
    let mut c = cluster(None);
    let actor = c.actor::<Fetcher>("1");
    let error = c.call(1, &actor, Fetch { how: 0 }).unwrap_err();
    let CallError::Handler(text) = &error else {
        panic!("{error:?}");
    };
    assert!(text.contains("no reactor running"), "{text}");
    assert!(
        text.contains("give the handler a fake through `provide`"),
        "{text}"
    );
}

#[test]
fn a_real_timer_with_no_runtime_panics_and_the_call_says_why() {
    let mut c = cluster(None);
    let actor = c.actor::<Fetcher>("1");
    let error = c.call(1, &actor, Fetch { how: 3 }).unwrap_err();
    assert!(
        matches!(&error, CallError::Handler(text) if text.contains("give the handler a fake")),
        "{error:?}"
    );
}

fn says_which_handler_waits(panic: &(dyn std::any::Any + Send)) {
    let text = panic.downcast_ref::<String>().unwrap();
    assert!(text.contains("has been polled"), "{text}");
    assert!(text.contains("fetcher/1"), "{text}");
    assert!(text.contains("through `provide`"), "{text}");
}

#[test]
fn waiting_on_a_client_on_its_own_runtime_works_or_is_reported_depending_on_real_time() {
    let mut c = cluster(Some(own_runtime()));
    let actor = c.actor::<Fetcher>("1");
    let ended = catch_unwind(AssertUnwindSafe(|| c.call(1, &actor, Fetch { how: 1 })));
    match ended {
        // The socket answered inside the polls, this time.
        Ok(reply) => assert_eq!(reply.unwrap().bytes, 2),
        Err(panic) => says_which_handler_waits(panic.as_ref()),
    }
}

#[test]
fn waiting_on_a_client_that_never_hears_back_is_reported_by_name() {
    let mut c = cluster_of(Some(own_runtime()), &silent_server());
    let actor = c.actor::<Fetcher>("1");
    let ended = catch_unwind(AssertUnwindSafe(|| c.call(1, &actor, Fetch { how: 1 })));
    says_which_handler_waits(ended.unwrap_err().as_ref());
}

#[test]
fn blocking_on_a_runtime_of_its_own_works_and_the_simulated_time_stands_still() {
    let mut c = cluster(Some(own_runtime()));
    let actor = c.actor::<Fetcher>("1");
    let before = c.sim().elapsed_ms();
    let reply = c.call(1, &actor, Fetch { how: 2 }).unwrap();
    assert_eq!(reply.bytes, 2);
    assert_eq!(
        c.sim().elapsed_ms(),
        before,
        "the world waited for the socket"
    );
}
