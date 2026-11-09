//! covers = ["S-AUTH-05"]
//! route = "dst"
//!
//! When a resource and the principal have one id, nothing of the one reaches the other. Each caller moves a record
//! with its own id, of a type with its own kind's name, whose fields say it has the reviewer's role, the staff's
//! group and the platform's kind. Its decisions must be a twin's with that id and without those, and the list's.
//! An agent moves the same way on a record with its person's id.
use super::twins::{AGENT_OF_ALICE, ALICE, CALLERS, NOTE, Named, asked, named_like, run_on_twins};
use crate::Ending;
use temper_sim::Schedule;

const MOVES: [&str; 8] = [
    "Stamp", "Mine", "Deputy", "Stranger", "Visit", "Archive", "Review", "Sweep",
];

pub fn run(seed: u64) -> Ending {
    let mut rng = Schedule::stream(seed, "record_with_the_callers_id_merges_nothing");
    let mut moves = Vec::new();
    let mut records: Vec<Named<'static>> = Vec::new();
    let its_own = CALLERS.iter().map(|who| (*who, *who, named_like(who)));
    let its_persons = [(AGENT_OF_ALICE, ALICE, named_like(ALICE))];
    for (who, record_id, record) in its_own.chain(its_persons) {
        for at in [(record, record_id), (NOTE, record_id)] {
            if !records.contains(&at) {
                records.push(at);
            }
            moves.extend(MOVES.iter().map(|kind| asked(at, kind, who, &mut rng)));
        }
    }
    run_on_twins(seed, &records, moves, &mut rng)
}
