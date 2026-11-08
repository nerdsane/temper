//! A key's id comes from a scope handle, so a request or a record can't name another scope's key.
use temper_kernel::keys::KeyId;
pub fn forged(scope: String) -> KeyId {
    KeyId { scope, kind: todo!() }
}
