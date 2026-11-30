//! A key has no `Debug`, so it can't reach a log line.
use temper_kernel::seal::KeyMaterial;
pub fn shown(key: &KeyMaterial) -> String {
    format!("{key:?}")
}
