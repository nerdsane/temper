//! Only a commit that names a change gives a `Journaled`.
use temper_kernel::outside::{Journaled, OutsideChange};
pub fn forged(change: OutsideChange) -> Journaled {
    Journaled { position: 0, change }
}
