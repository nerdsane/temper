//! covers = ["S-AUTH-05"]
//! route = "dst"
//!
//! L2-117, upstream lead 10: a record's fields reached the request's context, so a field named like an authority
//! value could add, shadow or change one. A record whose fields are named like each key of a policy request, and
//! each authority value, must get the same decisions as a twin without them: for each caller and each move, in
//! calm and under the seed's faults. Those decisions are also the list's, so a door that decides nothing fails. And
//! record data stays under resource: a statement that reads the field named `role` reads the record's, for any caller.
use super::twins::{CALLERS, MOVES, NOTE, Named, PEEK, SHADOW, every, run_on_twins};
use crate::Ending;
use temper_sim::Schedule;

const TWINS: [Named<'static>; 2] = [(NOTE, "n0"), (SHADOW, "n0")];

pub fn run(seed: u64) -> Ending {
    let mut rng = Schedule::stream(seed, "record_fields_named_like_the_request");
    let mut moves = every(&TWINS, &MOVES, &CALLERS, &mut rng);
    moves.extend(every(&[(SHADOW, "n0")], &[PEEK], &CALLERS, &mut rng));
    run_on_twins(seed, &TWINS, moves, &mut rng)
}
