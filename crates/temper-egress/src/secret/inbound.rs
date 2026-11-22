//! The inbound check's crossing: where a credential a caller presents becomes a [`Secret`], and is checked
//! against what is kept.

use temper_ir::hash::hex_of;
use temper_ir::kinds::door::VerifierKind;
use temper_ir::values::Name;

use super::Secret;
use crate::mac::hmac;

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
            let Some(said) = delivery.carried.strip_prefix(prefix.as_str().as_bytes()) else {
                return false;
            };
            let mut message = Vec::new();
            if let Some(time) = delivery.signed_time {
                message.extend_from_slice(time);
                message.push(b'.');
            }
            message.extend_from_slice(delivery.body);
            let expected = hex_of(&hmac(*digest, kept.open(), &message));
            same(said, expected.as_bytes())
        }
        VerifierKind::Token => same(delivery.carried, kept.open()),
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
