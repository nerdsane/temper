//! Text a caller sends does not become a key's id.
use temper_kernel::keys::KeyId;
pub fn forged(text: &str) -> KeyId {
    KeyId::parse(text).unwrap()
}
