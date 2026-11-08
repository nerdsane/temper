//! The type itself. `create` and `open` reach no further than `secret`, and the compiler keeps it so.

use temper_ir::values::Name;

/// A secret value: a vault key or a credential a caller presents. It has no `Display`, `Debug` or
/// `Serialize`, no canonical encoding and no copy, so it can't be printed, written or sent, and a writer
/// shows only its [`handle`](Secret::handle).
pub struct Secret {
    handle: Name,
    bytes: Vec<u8>,
}

impl Secret {
    pub(super) fn create(handle: Name, bytes: Vec<u8>) -> Self {
        Self { handle, bytes }
    }

    pub(super) fn open(&self) -> &[u8] {
        &self.bytes
    }

    /// What everything but the two crossings knows this secret by.
    pub fn handle(&self) -> &Name {
        &self.handle
    }
}
