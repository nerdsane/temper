//! The path the refused programs go around, which has to compile, so each of those is refused for what it says and
//! not because the names it uses are gone (S-AUTH-04).
use temper_kernel::commit::{WrittenRecord, written_records};
use temper_step::authorized::{PolicySide, through_the_door};
use temper_step::{ActorRecords, Move, Moved};

pub fn the_one_path<Door: PolicySide>(
    moved: Moved,
    before: &ActorRecords,
    one: &Move,
    position: u64,
    door: &Door,
) -> Option<Vec<WrittenRecord>> {
    let authorized = through_the_door(moved, before, one, position, door).ok()?;
    written_records(&authorized, position).ok()
}
