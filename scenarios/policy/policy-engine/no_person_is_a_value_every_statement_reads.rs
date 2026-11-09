//! covers = ["S-AUTH-05"]
//! route = "dst"
//!
//! acting_for is always present, as a typed value meaning no person when no person is behind the move, so no
//! statement tests for its presence. With no person behind a move, a permit that needs the owner's person does not
//! match, one that needs anyone else's does, and a forbid that needs anyone else's fires: each a decision, none an
//! engine error and none a statement skipped. With a person behind it, the same statements read that person.
use super::twins::{
    AGENT_OF_ALICE, AGENT_OF_DAVE, ALICE, DAVE, NOBODY, NOTE, Named, ROOT, SERVICE, every, run_on_twins,
};
use crate::Ending;
use temper_sim::Schedule;

const MOVES: [&str; 6] = ["Mine", "Deputy", "Stranger", "Visit", "Keep", "Sweep"];
const CALLERS: [&str; 7] = [ALICE, DAVE, AGENT_OF_ALICE, AGENT_OF_DAVE, SERVICE, ROOT, NOBODY];
const RECORDS: [Named<'static>; 1] = [(NOTE, "n0")];

pub fn run(seed: u64) -> Ending {
    let mut rng = Schedule::stream(seed, "no_person_is_a_value_every_statement_reads");
    let moves = every(&RECORDS, &MOVES, &CALLERS, &mut rng);
    run_on_twins(seed, &RECORDS, moves, &mut rng)
}
