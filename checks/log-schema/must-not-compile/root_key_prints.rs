//! The cluster's root key has no `Debug` either.
use temper_kernel::keys::RootKey;
pub fn shown(key: &RootKey) -> String {
    format!("{key:?}")
}
