//! The vault's end of a secret: where a value it has unsealed becomes a [`Secret`], and where a value goes out sealed.

use temper_ir::values::Name;
use temper_kernel::seal::{KeyMaterial, Nonce, seal};

use super::Secret;
use crate::client::{Bounds, Client, ClientError, Reply, Request};

/// A value the vault has just unsealed, under its handle.
pub fn unsealed(handle: Name, plain: Vec<u8>) -> Secret {
    Secret::create(handle, plain)
}

/// Sends `request` with this value as its body: the nonce and then the value sealed under `key` and bound to `bound`.
/// No other bytes of the value leave here.
pub async fn send_sealed(
    client: &Client,
    request: &Request<'_>,
    value: &Secret,
    (key, nonce, bound): (&KeyMaterial, &Nonce, &[u8]),
    bounds: Bounds,
) -> Result<Reply, ClientError> {
    let mut object = nonce.0.to_vec();
    object.extend(seal(key, nonce, bound, value.open()));
    let sealed = Request {
        method: request.method,
        target: request.target,
        headers: request.headers,
        body: &object,
    };
    client.send(&sealed, bounds).await
}
