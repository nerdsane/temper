//! A key is stored for a commit that names it, and no other way: an id alone does not do.
use temper_kernel::keys::{KeyId, KeyTable, KeyWrapper, ObjectStep};
use temper_kernel::seal::{KeyMaterial, Nonce};
pub fn made<W: KeyWrapper>(table: &KeyTable<W>, key: &KeyId, plain: &KeyMaterial, nonce: &Nonce) -> ObjectStep {
    table.make(key, plain, nonce).unwrap()
}
