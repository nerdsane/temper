//! covers = ["S-AUTH-05"]
//! route = "dst"
//!
//! Action input sits only under its own typed key. A move whose declared input keys are named like each key of a
//! policy request, and each authority value, each holding what its caller chose, must get the same decisions as a
//! twin's move without them: for each caller and each move, in calm and under the seed's faults. A statement that
//! reads the key named `role` reads the input's, for any caller.
use super::twins::{CALLERS, ECHO, MOVES, NOTE, Named, PEEK, every, run_on_twins};
use crate::Ending;
use temper_sim::Schedule;

const TWINS: [Named<'static>; 2] = [(NOTE, "n0"), (ECHO, "n0")];

pub fn run(seed: u64) -> Ending {
    let mut rng = Schedule::stream(seed, "input_keys_named_like_the_request");
    let mut moves = every(&TWINS, &MOVES, &CALLERS, &mut rng);
    moves.extend(every(&[(ECHO, "n0")], &[PEEK], &CALLERS, &mut rng));
    run_on_twins(seed, &TWINS, moves, &mut rng)
}
