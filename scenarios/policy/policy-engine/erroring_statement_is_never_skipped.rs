//! covers = ["S-AUTH-11"]
//! route = "dst"
//!
//! upstream's audit: Cedar skips a statement whose evaluation errors, so a forbid fed a value the kernel cannot convert
//! stops forbidding. A number past the evaluator's integers, and two
//! that overflow when a statement adds them, must end the move with a typed engine error: under a permit that
//! matches, under a forbid that matches, and when the statement that errors is the only permit. It is never a
//! permit and never a policy refusal. Beside each case the same statements decide a clean one, so the door decides.
use super::judge::{Ends, run_moves, shuffled};
use super::ledger::{
    BUMP, CLAIM, DENY, HALF_OF_WHAT_OVERFLOWS, LARGE, LedgerApp, PAST_THE_LINE, SMALL, SPEND, UNDER_THE_LINE, open,
    past_the_evaluator, with_number,
};
use crate::Ending;
use temper_sim::{Options, Schedule};

pub fn run(seed: u64) -> Ending {
    let mut rng = Schedule::stream(seed, "erroring_statement_is_never_skipped");
    let mut poison = || past_the_evaluator(&mut rng);
    let moves = vec![
        with_number(SPEND, SMALL, UNDER_THE_LINE, Ends::Applied),
        with_number(SPEND, SMALL, PAST_THE_LINE, Ends::PolicyRefused),
        with_number(SPEND, SMALL, poison(), Ends::EngineError),
        with_number(BUMP, SMALL, 1, Ends::Applied),
        with_number(BUMP, SMALL, PAST_THE_LINE, Ends::PolicyRefused),
        with_number(BUMP, LARGE, 1, Ends::PolicyRefused),
        with_number(BUMP, LARGE, HALF_OF_WHAT_OVERFLOWS, Ends::EngineError),
        with_number(DENY, SMALL, UNDER_THE_LINE, Ends::PolicyRefused),
        with_number(DENY, SMALL, poison(), Ends::EngineError),
        with_number(CLAIM, SMALL, UNDER_THE_LINE, Ends::PolicyRefused),
        with_number(CLAIM, SMALL, PAST_THE_LINE, Ends::Applied),
        with_number(CLAIM, SMALL, poison(), Ends::EngineError),
    ];
    let opens = [open(SMALL, UNDER_THE_LINE), open(LARGE, HALF_OF_WHAT_OVERFLOWS)];
    let walk = shuffled(moves.clone(), &mut rng);
    run_moves::<LedgerApp>(seed, Options::default(), &opens, moves, &walk)
}
