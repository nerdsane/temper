//! Text a caller sends does not become a vault key.
use temper_kernel::keys::VaultKey;
pub fn forged(text: &str) -> VaultKey {
    VaultKey::parse(text).unwrap()
}
