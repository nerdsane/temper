//! covers = ["S-DOOR-12", "S-WORK-07"]
//! route = "dst"
//!
//! An unknown outcome goes first to the destination's status query, with the effect's key. A done answer is
//! journaled as the effect's outcome, on the declared move it feeds, and no further attempt begins, so a target
//! whose query says the first send is done performs it once.
use temper_egress::effects::KEY_HEADER;
use temper_kernel::effects::{AttemptEnd, EffectOutcome};
use temper_sim::outside::Turn;

use super::world::{Going, QUERIED, REACHES_WITHIN_MS, Run, charge_target, done_answer, holds, pay, status_target};
use crate::Ending;

/// Long enough that an attempt begun after the done answer would have been heard.
const THEN_MS: u64 = 600_000;

fn script(run: &mut Run) -> Going<()> {
    run.script(QUERIED, &charge_target(), vec![Turn::Break]);
    run.script(QUERIED, &status_target(), vec![Turn::Answer(done_answer())]);
    run.ask(&pay(QUERIED), "p1")?;
    run.until_heard(QUERIED, 2, REACHES_WITHIN_MS)?;
    let heard = run.heard_at(QUERIED);
    holds(
        heard[0].target == charge_target() && heard[1].target == status_target(),
        || {
            let order: Vec<&str> = heard.iter().map(|one| one.target.as_str()).collect();
            format!("an unknown went out as {order:?}, and had to go to its status query first")
        },
    )?;
    holds(heard[0].header(KEY_HEADER) == heard[1].header(KEY_HEADER), || {
        format!(
            "the query asked under {:?}, and the effect went out under {:?}",
            heard[1].header(KEY_HEADER),
            heard[0].header(KEY_HEADER)
        )
    })?;
    let fold = run.until_outcome("p1", REACHES_WITHIN_MS)?;
    holds(fold.ends() == [AttemptEnd::Unknown], || {
        format!("the attempts ended {:?}", fold.ends())
    })?;
    holds(fold.queried == [(1, true)], || {
        format!("the log holds the queries {:?}", fold.queried)
    })?;
    holds(fold.outcome == Some(EffectOutcome::Answered), || {
        format!("a done answer came to {:?}", fold.outcome)
    })?;
    run.pass(THEN_MS)?;
    let again = run.heard(QUERIED, &charge_target()).len();
    holds(again == 1, || {
        format!("an effect its target reported done went out {again} times")
    })?;
    let fold = run.effect("p1").ok_or_else(|| "the effect has gone".to_owned())?;
    holds(fold.started.len() == 1, || {
        format!("{} attempts began, and one had to", fold.started.len())
    })
}

pub fn run(seed: u64) -> Ending {
    super::world::scripted(seed, script)
}
