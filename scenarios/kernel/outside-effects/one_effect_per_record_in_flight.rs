//! covers = ["S-WORK-07"]
//! route = "dst"
//!
//! At most one effect per record is in flight, and a second waits as a durable intent in log order (L2-043), so
//! a record's own effects wait behind its stuck call. A slow destination delays only its own: another record's
//! effect goes out, to it or to another destination, and comes to its outcome while the first still waits. The
//! rule on the log's fold holds on every transition.
use temper_sim::outside::Turn;

use super::world::{
    FIRST, Going, KEYED, OTHER, PAY_SIBLING, PAY_THIRD, PAY_TWO, REACHES_WITHIN_MS, Run, SECOND, SIBLING, THIRD,
    THIRTY_ONE_DAYS_MS, charge_target, done_answer, holds, pay, target_of,
};
use crate::Ending;

const STUCK_FOR_MS: u64 = 100_000;

fn script(run: &mut Run) -> Going<()> {
    run.script(
        KEYED,
        &target_of(FIRST),
        vec![Turn::AnswerAfter(STUCK_FOR_MS, done_answer())],
    );
    run.ask(PAY_TWO, "slow")?;
    run.ask(PAY_THIRD, "slow")?;
    run.pass_until(
        REACHES_WITHIN_MS,
        || "the first effect of a record never went out".to_owned(),
        |run| !run.heard(KEYED, &target_of(FIRST)).is_empty(),
    )?;
    run.ask(PAY_SIBLING, "sibling")?;
    run.ask(&pay(OTHER), "elsewhere")?;
    run.until_outcome("sibling", REACHES_WITHIN_MS)?;
    run.until_outcome("elsewhere", REACHES_WITHIN_MS)?;
    holds(!run.heard(KEYED, &target_of(SIBLING)).is_empty(), || {
        "another record's effect to the same destination did not go out".to_owned()
    })?;
    holds(!run.heard(OTHER, &charge_target()).is_empty(), || {
        "another record's effect to another destination did not go out".to_owned()
    })?;
    let first_end = run.effects("slow")?;
    holds(first_end.first().is_some_and(|fold| fold.outcome.is_none()), || {
        format!("the stuck effect had to be stuck still, and came to {first_end:?}")
    })?;
    holds(run.heard(KEYED, &target_of(SECOND)).is_empty(), || {
        "a record's second effect went out while its first was in flight".to_owned()
    })?;
    holds(run.heard(KEYED, &target_of(THIRD)).is_empty(), || {
        "a record's third effect went out while its first was in flight".to_owned()
    })?;
    run.pass_until(
        STUCK_FOR_MS + THIRTY_ONE_DAYS_MS,
        || "a record's waiting effects did not all come to an outcome".to_owned(),
        |run| {
            let folds = run.ledger.effects("slow").unwrap_or_default();
            folds.len() == 3 && folds.iter().all(|fold| fold.outcome.is_some())
        },
    )?;
    let heard = run.heard_at(KEYED);
    let keys: Vec<&str> = heard
        .iter()
        .map(|one| one.target.as_str())
        .filter(|target| *target == target_of(FIRST) || *target == target_of(SECOND) || *target == target_of(THIRD))
        .collect();
    let wanted = [target_of(FIRST), target_of(SECOND), target_of(THIRD)];
    holds(keys == wanted, || format!("a record's effects went out as {keys:?}"))
}

pub fn run(seed: u64) -> Ending {
    super::world::scripted(seed, script)
}
