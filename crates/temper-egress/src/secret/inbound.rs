//! The inbound check's crossing: where a credential a caller presents becomes a [`Secret`], and is checked
//! against what is kept.

use temper_ir::values::Name;

use super::Secret;

/// What a caller presented, read off its request, under the handle of the key it is checked against.
pub fn presented(handle: Name, bytes: Vec<u8>) -> Secret {
    Secret::create(handle, bytes)
}

/// Is what the caller presented what is kept? The time this takes does not depend on where they differ.
pub fn matches(presented: &Secret, kept: &Secret) -> bool {
    let (presented, kept) = (presented.open(), kept.open());
    let differences = presented
        .iter()
        .zip(kept)
        .fold(0, |seen, (one, other)| seen | (one ^ other));
    presented.len() == kept.len() && differences == 0
}
