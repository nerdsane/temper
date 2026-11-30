//! A change names a key by its id. The key itself does not fit.
use temper_kernel::outside::OutsideChange;
use temper_kernel::seal::KeyMaterial;
pub fn carried(key: KeyMaterial) -> OutsideChange {
    OutsideChange::KeyMade { key }
}
