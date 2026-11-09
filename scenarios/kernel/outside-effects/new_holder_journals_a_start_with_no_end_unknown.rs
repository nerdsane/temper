//! covers = ["S-WORK-07"]
//! route = "dst"
//!
//! Only the node that journaled a start sends that attempt, and a new holder that finds a start with no end
//! journals it unknown. The holder is lost while the far side has the request and has not answered, and with
//! nothing else asking, the next holder ends that attempt unknown and resends with the same key, as a new
//! attempt with its own start.
use temper_egress::effects::KEY_HEADER;
use temper_kernel::effects::{AttemptEnd, EffectOutcome};
use temper_sim::outside::Turn;

use super::world::{Going, KEYED, REACHES_WITHIN_MS, Run, THIRTY_ONE_DAYS_MS, charge_target, done_answer, holds, pay};
use crate::Ending;

/// Long enough for the holder to be lost with no answer, and inside the destination's deadline.
const ANSWERS_AFTER_MS: u64 = 100_000;

fn script(run: &mut Run) -> Going<()> {
    run.script(
        KEYED,
        &charge_target(),
        vec![
            Turn::AnswerAfter(ANSWERS_AFTER_MS, done_answer()),
            Turn::Answer(done_answer()),
        ],
    );
    run.ask(&pay(KEYED), "p1")?;
    run.until_heard(KEYED, 1, REACHES_WITHIN_MS)?;
    run.lose_holder("p1")?;
    let fold = run.until_outcome("p1", THIRTY_ONE_DAYS_MS)?;
    let wanted = [AttemptEnd::Unknown, AttemptEnd::Answered];
    holds(fold.ends() == wanted, || {
        format!("after the holder was lost, the attempts ended {:?}", fold.ends())
    })?;
    holds(fold.started.len() == 2, || {
        format!("the log started {:?}", fold.started)
    })?;
    holds(fold.outcome == Some(EffectOutcome::Answered), || {
        format!("the effect came to {:?}", fold.outcome)
    })?;
    let heard = run.heard(KEYED, &charge_target());
    holds(heard.len() == 2, || {
        format!("two attempts went out as {} requests", heard.len())
    })?;
    holds(heard[0].header(KEY_HEADER) == heard[1].header(KEY_HEADER), || {
        format!(
            "the resend went out with {:?}, and the first with {:?}",
            heard[1].header(KEY_HEADER),
            heard[0].header(KEY_HEADER)
        )
    })
}

pub fn run(seed: u64) -> Ending {
    super::world::scripted(seed, script)
}
