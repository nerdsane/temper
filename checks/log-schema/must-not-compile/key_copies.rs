//! A key has no `Clone`, so no copy of it outlives the one that was asked for.
use temper_kernel::seal::KeyMaterial;
pub fn copied(key: KeyMaterial) -> KeyMaterial {
    key.clone()
}
