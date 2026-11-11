//! A vault key's scope comes from its app's data key, so a request or a record can't name another app's.
use temper_ir::values::Name;
use temper_kernel::keys::{KeyId, VaultKey};
pub fn forged(app: KeyId, name: Name) -> VaultKey {
    VaultKey { app, user: None, name }
}
