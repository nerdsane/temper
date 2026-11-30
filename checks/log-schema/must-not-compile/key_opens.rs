//! A key's bytes stay inside the crate that seals with it.
use temper_kernel::seal::KeyMaterial;
pub fn bytes(key: &KeyMaterial) -> usize {
    key.0.len()
}
