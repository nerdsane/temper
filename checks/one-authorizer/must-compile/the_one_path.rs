//! The path the refused programs go around, which has to compile, so each of those is refused for what it says and
//! not because the names it uses are gone (S-AUTH-04).
use temper_kernel::commit::{WrittenRecord, written_records};
use temper_step::authorized::{PolicySide, authorize};
use temper_step::{ActorRecords, Move, Moved};

pub fn the_one_path<Side: PolicySide>(
    moved: Moved,
    before: &ActorRecords,
    one: &Move,
    position: u64,
    authorizer: &Side,
) -> Option<Vec<WrittenRecord>> {
    let authorized = authorize(moved, before, one, position, authorizer).ok()?;
    written_records(&authorized).ok()
}
