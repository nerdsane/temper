//! An `Authorized` value made with no mint: its fields are private, so only the mint builds one (S-AUTH-04).
use core::marker::PhantomData;
use temper_ir::values::{Name, OpaqueId};
use temper_step::authorized::{Authorized, WriteRecord};

pub fn by_hand(record: Name, id: OpaqueId) -> Authorized<WriteRecord> {
    Authorized {
        record,
        id,
        position: 0,
        op: PhantomData,
    }
}
