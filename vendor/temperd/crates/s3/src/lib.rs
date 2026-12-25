//! The production executor for [`Operation`]s.
//!
//! The client never retries. A retry of a conditional write that already landed
//! comes back rejected, and the node would wrongly conclude that it lost a race.
//!
//! An upload can be signed to expire (v2's own patch, t-v2-evolve-never-scans-actors):
//! its signature goes in the query, with X-Amz-Expires over X-Amz-Date, and the store
//! refuses it once that has passed, so an upload of a process that has ended can land
//! only for so long after its last signing.
use core::time::Duration;

use aws_runtime::auth::{HttpSignatureType, SigV4OperationSigningConfig};
use aws_sdk_s3::config::interceptors::BeforeTransmitInterceptorContextMut;
use aws_sdk_s3::config::{
    Builder, ConfigBag, Credentials, Intercept, Region, RequestChecksumCalculation,
    RuntimeComponents, retry::RetryConfig,
};
use aws_sdk_s3::primitives::ByteStream;
use aws_sdk_s3::types::{ChecksumAlgorithm, Delete, ObjectIdentifier};
use aws_sigv4::http_request::SignableBody;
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

/// Signs the request it is given in its query, to expire this long after its signing,
/// as the SDK's own presigning does, and lets it be sent. As there, its body is signed
/// unsigned, its length and type are left out of what is signed, and it carries no x-amz-
/// user agent. Its checksum header, which the store checks, is signed. Each upload names its
/// length once it is signed: the HTTP client names none for an empty body on HTTP/1.1, and R2 refuses that.
#[derive(Debug)]
struct SignedToExpire(Duration);

impl Intercept for SignedToExpire {
    fn name(&self) -> &'static str {
        "SignedToExpire"
    }

    fn modify_before_signing(
        &self,
        context: &mut BeforeTransmitInterceptorContextMut<'_>,
        _runtime_components: &RuntimeComponents,
        cfg: &mut ConfigBag,
    ) -> Result<(), aws_sdk_s3::error::BoxError> {
        let headers = context.request_mut().headers_mut();
        headers.remove("content-length");
        headers.remove("content-type");
        // The store counts every x-amz- header in what is signed, and the SDK's own presigning
        // sends no user agent of this name.
        headers.remove("x-amz-user-agent");
        let Some(mut config) = cfg.load::<SigV4OperationSigningConfig>().cloned() else {
            return Err("an upload signed to expire has no SigV4 signing to change".into());
        };
        config.signing_options.expires_in = Some(self.0);
        config.signing_options.signature_type = HttpSignatureType::HttpRequestQueryParams;
        config.signing_options.payload_override = Some(SignableBody::UnsignedPayload);
        cfg.interceptor_state().store_put(config);
        Ok(())
    }

    fn modify_before_transmit(
        &self,
        context: &mut BeforeTransmitInterceptorContextMut<'_>,
        _runtime_components: &RuntimeComponents,
        _cfg: &mut ConfigBag,
    ) -> Result<(), aws_sdk_s3::error::BoxError> {
        let request = context.request_mut();
        if request.method() == "PUT" {
            let Some(length) = request.body().content_length() else {
                return Err("an upload signed to expire has a body of no known length".into());
            };
            request
                .headers_mut()
                .insert("content-length", length.to_string());
        }
        Ok(())
    }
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
    /// An upload or a delete is signed to expire as the operation says ([`Operation::signed_to_expire_ms`]).
    pub async fn execute(&self, op: &Operation) -> Response {
        let expires = op.signed_to_expire_ms().map(Duration::from_millis);
        match op {
            Operation::Get { key } => self.get(key).await,
            Operation::Put {
                key,
                condition,
                bytes,
                checksum,
            } => {
                self.put(key, condition, bytes, checksum.as_deref(), expires)
                    .await
            }
            Operation::List { prefix, token } => self.list(prefix, token.as_deref()).await,
            Operation::Delete { key } => self.delete(key, expires).await,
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
                    return Response::Refused("GET missing ETag".into());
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
            Err(e) if refused_for_good(e.raw_response().map(|r| r.status().as_u16())) => {
                Response::Refused(format!("{e}: {:?}", e.as_service_error()))
            }
            Err(e) => Response::Failed(format!("{e}: {:?}", e.as_service_error())),
        }
    }
    async fn put(
        &self,
        key: &str,
        condition: &Condition,
        bytes: &[u8],
        checksum: Option<&str>,
        expires: Option<Duration>,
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
        let sent = match expires {
            Some(valid) => {
                put.customize()
                    .interceptor(SignedToExpire(valid))
                    .send()
                    .await
            }
            None => put.send().await,
        };
        match sent {
            Ok(object) => object.e_tag.map_or_else(
                || Response::Refused("PUT missing ETag".into()),
                |etag| Response::Stored { etag },
            ),
            Err(e) if e.raw_response().is_some_and(|r| r.status().as_u16() == 412) => {
                Response::Conflict
            }
            Err(e) if e.raw_response().is_some_and(|r| r.status().as_u16() == 409) => {
                Response::Contended
            }
            Err(e) if refused_for_good(e.raw_response().map(|r| r.status().as_u16())) => {
                Response::Refused(format!("{e}: {:?}", e.as_service_error()))
            }
            Err(e) => Response::Failed(format!("{e}: {:?}", e.as_service_error())),
        }
    }
    /// S3 reports success whether or not the key exists.
    async fn delete(&self, key: &str, expires: Option<Duration>) -> Response {
        let delete = self.client.delete_object().bucket(&self.bucket).key(key);
        let result = match expires {
            Some(valid) => {
                delete
                    .customize()
                    .interceptor(SignedToExpire(valid))
                    .send()
                    .await
            }
            None => delete.send().await,
        };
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

    /// One page of the keys under `prefix`, each with its size: the first page starts after `start_after`, if given,
    /// and a later one where `token` says. v2's own patch (t-v2-old-epoch-pruning), for the sweep of old epochs, which
    /// says what it keeps and deletes in bytes; an [`Operation::List`] says no sizes.
    ///
    /// # Errors
    /// The store did not answer, or refused.
    pub async fn list_sized(
        &self,
        prefix: &str,
        start_after: Option<&str>,
        token: Option<&str>,
    ) -> Result<SizedPage, String> {
        // A token already holds where the listing is, and S3 reads no start beside it.
        let start_after = start_after.filter(|_| token.is_none());
        let page = self
            .client
            .list_objects_v2()
            .bucket(&self.bucket)
            .prefix(prefix)
            .set_start_after(start_after.map(String::from))
            .set_continuation_token(token.map(String::from))
            .send()
            .await
            .map_err(|e| format!("{e}: {:?}", e.as_service_error()))?;
        let objects = page
            .contents()
            .iter()
            .filter_map(|o| {
                let bytes = u64::try_from(o.size().unwrap_or_default()).unwrap_or_default();
                o.key().map(|key| (key.to_owned(), bytes))
            })
            .collect();
        let next = page
            .is_truncated()
            .unwrap_or(false)
            .then(|| page.next_continuation_token().map(String::from))
            .flatten();
        Ok(SizedPage { objects, next })
    }

    /// Deletes these keys in one request, which takes at most [`DELETES_AT_ONCE`], and says each key the store did not
    /// delete, with why. A key that is not there counts as deleted, as with one delete, so asking again is harmless.
    /// v2's own patch (t-v2-old-epoch-pruning). S3 requires a checksum of this request's body; the SDK's own choice is
    /// CRC32, which R2 refused when the SDKs began sending it (January 2025), so it is SHA-256, which every upload of
    /// the node already sends this store.
    ///
    /// # Errors
    /// The store did not answer the request, or refused all of it.
    pub async fn delete_many(&self, keys: &[String]) -> Result<Vec<(String, String)>, String> {
        let objects = keys
            .iter()
            .map(|key| ObjectIdentifier::builder().key(key).build())
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        let delete = Delete::builder()
            .set_objects(Some(objects))
            .quiet(true)
            .build()
            .map_err(|e| e.to_string())?;
        let answer = self
            .client
            .delete_objects()
            .bucket(&self.bucket)
            .delete(delete)
            .checksum_algorithm(ChecksumAlgorithm::Sha256)
            .send()
            .await
            .map_err(|e| format!("{e}: {:?}", e.as_service_error()))?;
        Ok(answer
            .errors()
            .iter()
            .map(|e| {
                let why = format!(
                    "{}: {}",
                    e.code().unwrap_or("no code"),
                    e.message().unwrap_or("no message")
                );
                (e.key().unwrap_or("no key").to_owned(), why)
            })
            .collect())
    }
}

/// The most keys one [`Bucket::delete_many`] takes: S3's limit for one DeleteObjects request.
pub const DELETES_AT_ONCE: usize = 1000;

/// A page of a listing with each object's size in bytes ([`Bucket::list_sized`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SizedPage {
    pub objects: Vec<(String, u64)>,
    /// The token of the next page, if there is one.
    pub next: Option<String>,
}

impl ObjectStore for Bucket {
    fn execute<'a>(&'a self, op: &'a Operation) -> Answer<'a> {
        Box::pin(Self::execute(self, op))
    }
}

/// Whether S3 said a request can never succeed: a 4xx but 409 (another operation in progress), 412 (a condition) and
/// 429 (slow down), or a 501, such as a store that does not do conditional writes. Anything else may pass if asked
/// again. A 403 for a skewed clock (`RequestTimeTooSkewed`) counts, as the clock will not fix itself.
fn refused_for_good(status: Option<u16>) -> bool {
    status.is_some_and(|s| ((400..500).contains(&s) && !matches!(s, 409 | 412 | 429)) || s == 501)
}
