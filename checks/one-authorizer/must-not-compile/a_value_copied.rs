//! One `Authorized` value spent on two writes: it can't be copied (S-AUTH-04).
use temper_step::authorized::{Authorized, WriteRecord};

pub fn twice(one: &Authorized<WriteRecord>) -> Authorized<WriteRecord> {
    one.clone()
}
