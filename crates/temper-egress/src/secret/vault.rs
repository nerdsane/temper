//! The vault's end of a secret: where a value it has unsealed becomes a [`Secret`].

use temper_ir::values::Name;

use super::Secret;

/// A value the vault has just unsealed, under its handle.
pub fn unsealed(handle: Name, plain: Vec<u8>) -> Secret {
    Secret::create(handle, plain)
}
