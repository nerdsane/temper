//! A key is destroyed for a commit that names it, and no other way: a change alone does not do.
use temper_kernel::keys::{KeyTable, KeyWrapper, ObjectStep};
use temper_kernel::outside::OutsideChange;
pub fn destroyed<W: KeyWrapper>(table: &KeyTable<W>, change: &OutsideChange) -> Vec<ObjectStep> {
    table.destroy(change).unwrap()
}
