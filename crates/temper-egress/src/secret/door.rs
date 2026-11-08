//! The egress door's crossing: where a key leaves in a call. No other code outbound opens a secret.

use super::Secret;
use crate::client::{Bounds, Client, ClientError, Reply, Request};

/// Sends `request` with `key` attached in the header `name`, behind its fixed `prefix`. What comes back
/// holds nothing of the key but what the far side chose to send.
pub async fn send_with_key(
    client: &Client,
    request: &Request<'_>,
    (name, prefix): (&str, &str),
    key: &Secret,
    bounds: Bounds,
) -> Result<Reply, ClientError> {
    let plain = core::str::from_utf8(key.open()).map_err(|_| ClientError::Header)?;
    let value = format!("{prefix}{plain}");
    let mut headers = request.headers.to_vec();
    headers.push((name, &value));
    let attached = Request {
        method: request.method,
        target: request.target,
        headers: &headers,
        body: request.body,
    };
    client.send(&attached, bounds).await
}
