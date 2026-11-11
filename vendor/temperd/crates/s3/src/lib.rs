//! The production executor for [`Operation`]s.
//!
//! The client never retries. A retry of a conditional write that already landed
//! comes back rejected, and the node would wrongly conclude that it lost a race.
use aws_sdk_s3::config::{
    Builder, Credentials, Region, RequestChecksumCalculation, retry::RetryConfig,
};
use aws_sdk_s3::primitives::ByteStream;
use temperd_ownership::store::{Answer, Condition, ObjectStore, Operation, Response};

/// What a bucket's client is given, in plain words: a program with no business naming this SDK's own
/// configuration can name this. It says nothing of how it prints, so its keys don't.
#[derive(Clone)]
pub struct PlainSettings {
    pub region: String,
    pub access_key: String,
    pub secret_key: String,
}

impl std::fmt::Debug for PlainSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlainSettings")
            .field("region", &self.region)
            .finish_non_exhaustive()
    }
}

impl From<PlainSettings> for Builder {
    fn from(settings: PlainSettings) -> Self {
        let keys = Credentials::new(
            settings.access_key,
            settings.secret_key,
            None,
            None,
            "plain-settings",
        );
        Self::new()
            .region(Region::new(settings.region))
            .credentials_provider(keys)
    }
}

/// Supply the deployment's SDK configuration, or its [`PlainSettings`]: region and credentials.
#[derive(Clone, Debug)]
pub struct Bucket {
    client: aws_sdk_s3::Client,
    bucket: String,
}

impl Bucket {
    pub fn new(
        config: impl Into<Builder>,
        bucket: impl Into<String>,
        endpoint: Option<&str>,
    ) -> Self {
        let mut config = config
            .into()
            .behavior_version_latest()
            .force_path_style(true)
            .retry_config(RetryConfig::disabled())
            .request_checksum_calculation(RequestChecksumCalculation::WhenRequired);
        if let Some(url) = endpoint {
            config = config.endpoint_url(url);
        }
        Self {
            client: aws_sdk_s3::Client::from_conf(config.build()),
            bucket: bucket.into(),
        }
    }
    /// Carry out one operation. The same as [`ObjectStore::execute`], for callers that hold a `Bucket` itself.
    pub async fn execute(&self, op: &Operation) -> Response {
        match op {
            Operation::Get { key } => self.get(key).await,
            Operation::Put {
                key,
                condition,
                bytes,
                checksum,
            } => self.put(key, condition, bytes, checksum.as_deref()).await,
            Operation::List { prefix, token } => self.list(prefix, token.as_deref()).await,
            Operation::Delete { key } => self.delete(key).await,
        }
    }
    async fn get(&self, key: &str) -> Response {
        let result = self
            .client
            .get_object()
            .bucket(&self.bucket)
            .key(key)
            .send()
            .await;
        match result {
            Ok(object) => {
                let Some(etag) = object.e_tag else {
                    return Response::Failed("GET missing ETag".into());
                };
                match object.body.collect().await {
                    Ok(body) => Response::Found {
                        etag,
                        bytes: body.into_bytes().to_vec(),
                    },
                    Err(e) => Response::Failed(e.to_string()),
                }
            }
            Err(e) if e.as_service_error().is_some_and(|e| e.is_no_such_key()) => Response::Missing,
            Err(e) => Response::Failed(format!("{e}: {:?}", e.as_service_error())),
        }
    }
    async fn put(
        &self,
        key: &str,
        condition: &Condition,
        bytes: &[u8],
        checksum: Option<&str>,
    ) -> Response {
        let put = self
            .client
            .put_object()
            .bucket(&self.bucket)
            .key(key)
            .body(ByteStream::from(bytes.to_vec()))
            .set_checksum_sha256(checksum.map(String::from));
        let put = match condition {
            Condition::Absent => put.if_none_match("*"),
            Condition::Matches(tag) => put.if_match(tag),
        };
        match put.send().await {
            Ok(object) => object.e_tag.map_or_else(
                || Response::Failed("PUT missing ETag".into()),
                |etag| Response::Stored { etag },
            ),
            Err(e) if e.raw_response().is_some_and(|r| r.status().as_u16() == 412) => {
                Response::Conflict
            }
            Err(e) if e.raw_response().is_some_and(|r| r.status().as_u16() == 409) => {
                Response::Contended
            }
            Err(e) => Response::Failed(format!("{e}: {:?}", e.as_service_error())),
        }
    }
    /// S3 reports success whether or not the key exists.
    async fn delete(&self, key: &str) -> Response {
        let result = self
            .client
            .delete_object()
            .bucket(&self.bucket)
            .key(key)
            .send()
            .await;
        match result {
            Ok(_) => Response::Deleted,
            Err(e) => Response::Failed(format!("{e}: {:?}", e.as_service_error())),
        }
    }
    async fn list(&self, prefix: &str, token: Option<&str>) -> Response {
        let page = self
            .client
            .list_objects_v2()
            .bucket(&self.bucket)
            .prefix(prefix)
            .set_continuation_token(token.map(String::from))
            .send()
            .await;
        match page {
            Ok(page) => {
                let keys = page
                    .contents()
                    .iter()
                    .filter_map(|o| o.key().map(String::from))
                    .collect();
                let next = page
                    .is_truncated()
                    .unwrap_or(false)
                    .then(|| page.next_continuation_token().map(String::from))
                    .flatten();
                Response::Listed { keys, next }
            }
            Err(e) => Response::Failed(format!("{e}: {:?}", e.as_service_error())),
        }
    }
}

impl ObjectStore for Bucket {
    fn execute<'a>(&'a self, op: &'a Operation) -> Answer<'a> {
        Box::pin(Self::execute(self, op))
    }
}
