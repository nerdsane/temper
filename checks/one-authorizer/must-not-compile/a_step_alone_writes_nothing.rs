//! A dispatch entry that takes what the step computed and no `Authorized` value, as v1's HttpEndpoint bridge did
//! (L2-111): what a commit writes comes only from what the authorizer let through (S-AUTH-04).
use temper_kernel::commit::{WrittenRecord, written_records};
use temper_kernel::MachineError;
use temper_step::Moved;

pub fn dispatch(moved: &Moved) -> Result<Vec<WrittenRecord>, MachineError> {
    written_records(moved)
}
