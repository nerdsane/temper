//! covers = ["S-WORK-09", "S-COMMIT-05"]
//! route = "dst"
//!
//! Under the seed's faults, crashes, partitions and clock skew, a node runs every module a committed move asks for: a sound
//! one, one with state, and each way a call can fail. Each call ends in one journaled outcome with what it ran, whatever
//! crashed, and takes its declared path, on every transition. Once the faults end, what each call came to is what its module
//! does, however many times a crash made a node run it, so a failure stays in its call and nothing is left pending.
use temper_kernel::module_call::{FailedCall, ModuleEnded};

use super::world::{
    ALLOCATES, ANSWERS_NOTHING, ANSWERS_WRONGLY, COMES_TO_ITS_OUTCOME_WITHIN_MS, COUNTS, DOUBLES, Going, LOOPS, Run,
    STARTS_TOO_BIG, TRAPS, ask, holds, int, order,
};
use crate::Ending;

const MOVES: u32 = 32;
const STEPS: usize = 4_000;
/// What a fresh instance of `counts` answers.
const FRESH: i64 = 42_011;

/// What this module's call comes to, on an order numbered `n`, whatever the faults did.
fn comes_to(module: &str, number: i64) -> Option<ModuleEnded> {
    Some(match module {
        DOUBLES => ModuleEnded::Answered(Some(int(number * 2))),
        COUNTS => ModuleEnded::Answered(Some(int(FRESH))),
        TRAPS => ModuleEnded::Failed(FailedCall::Trapped),
        LOOPS => ModuleEnded::Failed(FailedCall::OutOfInstructions),
        ALLOCATES | STARTS_TOO_BIG => ModuleEnded::Failed(FailedCall::OverMemory),
        ANSWERS_WRONGLY => ModuleEnded::Failed(FailedCall::AnswerDidNotDecode),
        ANSWERS_NOTHING => ModuleEnded::Answered(None),
        _ => return None,
    })
}

fn script(run: &mut Run) -> Going<()> {
    run.through_the_seeds_faults()?;
    // One more, with the faults over, so at least one call is known to go through.
    let last = order("last");
    run.ask_of(&ask(DOUBLES), &last, 21)?;
    run.until_outcomes(&last, 1, COMES_TO_ITS_OUTCOME_WITHIN_MS)?;
    let touched: Vec<String> = run.ledger.touched.iter().cloned().collect();
    let mut ended = 0_usize;
    for actor in &touched {
        run.read_through(actor)?;
        let asked = run.ledger.calls(actor)?.len();
        for call in run.until_outcomes(actor, asked, COMES_TO_ITS_OUTCOME_WITHIN_MS)? {
            let Some(entry) = call.entry else {
                continue;
            };
            ended += 1;
            let number = actor
                .rsplit('w')
                .next()
                .and_then(|digits| digits.parse().ok())
                .unwrap_or(21);
            let wanted = comes_to(call.module.as_str(), number);
            holds(wanted.as_ref() == Some(&entry.ended), || {
                format!(
                    "{actor}'s call of {} came to {:?}, and that module comes to {wanted:?}",
                    call.module.as_str(),
                    entry.ended
                )
            })?;
        }
    }
    holds(ended > 0, || {
        "no call came to an outcome, so nothing here was tried".to_owned()
    })
}

pub fn run(seed: u64) -> Ending {
    let mut run = match Run::under_faults(seed, MOVES, STEPS) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let went = script(&mut run);
    run.finish(went)
}
