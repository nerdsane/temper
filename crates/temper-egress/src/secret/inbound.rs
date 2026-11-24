//! The inbound check's crossing: where a credential a caller presents becomes a [`Secret`], and is checked
//! against what is kept.

use ring::hmac;
use temper_ir::hash::bytes_of_hex;
use temper_ir::kinds::door::{Digest, VerifierKind};
use temper_ir::values::Name;

use super::Secret;

/// What one delivery to an inbound route gives its verifier: the body as it came, what its signature or token
/// header said, and the time it says it was signed at, if the route's verifier reads one (S-DOOR-05).
pub struct Delivery<'a> {
    pub body: &'a [u8],
    pub carried: &'a [u8],
    pub signed_time: Option<&'a [u8]>,
}

/// Does this delivery carry what the route's key signs, or the key itself for a shared token? A signature is the
/// prefix and then the HMAC's lower-case hex, of the body, or of the signed time, a `.` and the body where the
/// verifier reads one. Freshness is the caller's to judge, from the same signed time. The time this takes does not
/// depend on where a signature differs.
pub fn verifies(kept: &Secret, kind: &VerifierKind, delivery: &Delivery<'_>) -> bool {
    match kind {
        VerifierKind::RequestSignature { digest, prefix, .. } => {
            let said = delivery.carried.strip_prefix(prefix.as_str().as_bytes());
            let Some(said) = said.and_then(|said| bytes_of_hex(core::str::from_utf8(said).ok()?)) else {
                return false;
            };
            let mut message = Vec::new();
            if let Some(time) = delivery.signed_time {
                message.extend_from_slice(time);
                message.push(b'.');
            }
            message.extend_from_slice(delivery.body);
            hmac::verify(&hmac(*digest, kept.open()), &message, &said).is_ok()
        }
        VerifierKind::Token => same(delivery.carried, kept.open()),
    }
}

/// The HMAC of this message under this key, with this digest: what a sender of a signed delivery puts in its header.
pub fn signed(digest: Digest, key: &[u8], message: &[u8]) -> Vec<u8> {
    hmac::sign(&hmac::Key::new(algorithm(digest), key), message)
        .as_ref()
        .to_vec()
}

/// The HMAC key of these bytes under this digest. An opened value goes only here or to `same` (checks/44-secret-type).
fn hmac(digest: Digest, key: &[u8]) -> hmac::Key {
    hmac::Key::new(algorithm(digest), key)
}

/// The HMAC algorithm over this digest. SHA-1 only because Vercel signs its webhooks with HMAC-SHA1, which has no
/// known forgery.
fn algorithm(digest: Digest) -> hmac::Algorithm {
    match digest {
        Digest::Sha256 => hmac::HMAC_SHA256,
        Digest::Sha1 => hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY,
    }
}

/// What a caller presented, read off its request, under the handle of the key it is checked against.
pub fn presented(handle: Name, bytes: Vec<u8>) -> Secret {
    Secret::create(handle, bytes)
}

/// Is what the caller presented what is kept? The time this takes does not depend on where they differ.
pub fn matches(presented: &Secret, kept: &Secret) -> bool {
    same(presented.open(), kept.open())
}

/// Are these the same bytes? The time this takes does not depend on where they differ.
fn same(presented: &[u8], kept: &[u8]) -> bool {
    let differences = presented
        .iter()
        .zip(kept)
        .fold(0, |seen, (one, other)| seen | (one ^ other));
    presented.len() == kept.len() && differences == 0
}
