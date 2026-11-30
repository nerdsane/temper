//! A key has no canonical encoding, so it can't be written to a row in the log's form.
use temper_ir::encoding::Canonical;
use temper_kernel::seal::KeyMaterial;
pub fn row(key: &KeyMaterial, out: &mut Vec<u8>) {
    Canonical::encode(key, out);
}
