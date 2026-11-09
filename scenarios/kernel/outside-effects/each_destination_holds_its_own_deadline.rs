//! covers = ["S-WORK-07"]
//! route = "dst"
//!
//! A destination declares its own deadline, and no fixed clock stands in for them all. A far side that answers
//! at 300 s through a destination that declares 600 s succeeds, and through one that declares 30 s ends unknown
//! at 30 s. A declared deadline above the host's ceiling is refused at the loader, by the one check of it.
use temper_check::loader_checks::{Ceilings, Problem, check_app};
use temper_ir::kinds::door::Door;
use temper_ir::limits::{DESTINATION_DEADLINE_CEILING, Milliseconds};
use temper_kernel::effects::{AttemptEnd, EffectOutcome};
use temper_sim::outside::Turn;

use super::world::{
    Going, LONG, LONG_MS, REACHES_WITHIN_MS, Run, SHORT, SHORT_MS, THIRTY_ONE_DAYS_MS, app, charge_target, done_answer,
    holds, pay,
};
use crate::Ending;

const ANSWERS_AFTER_MS: u64 = 300_000;
/// How long past its deadline, or past its answer, an attempt's end may take to commit.
const SLACK_MS: i128 = 10_000;

/// This app's own destinations, the 600 s one among them, pass the loader under a ceiling that holds them, so what
/// the rest of this scenario runs is a real app.
fn this_app_loads() -> Going<()> {
    let ceilings = Ceilings {
        destination_deadline: Milliseconds(LONG_MS),
    };
    let said = check_app(&app(), &ceilings);
    holds(said.is_ok(), || format!("the loader says of this app: {said:?}"))
}

fn over_the_ceiling_is_refused() -> Going<()> {
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    let mut over = app();
    for door in &mut over.doors {
        if let Door::Destination(destination) = door {
            destination.deadline = Milliseconds(DESTINATION_DEADLINE_CEILING.value().0.saturating_add(1));
        }
    }
    let said = check_app(&over, &ceilings);
    let refused = said
        .as_ref()
        .is_err_and(|refusal| refusal.problem == Problem::DeadlineOverCeiling);
    holds(refused, || {
        format!("a deadline over the host's ceiling came to {said:?}")
    })
}

fn script(run: &mut Run) -> Going<()> {
    this_app_loads()?;
    over_the_ceiling_is_refused()?;
    let slow = Turn::AnswerAfter(ANSWERS_AFTER_MS, done_answer());
    run.script(LONG, &charge_target(), vec![slow.clone()]);
    run.script(SHORT, &charge_target(), vec![slow]);
    run.ask(&pay(LONG), "long")?;
    run.ask(&pay(SHORT), "short")?;
    run.until_heard(LONG, 1, REACHES_WITHIN_MS)?;
    run.until_heard(SHORT, 1, REACHES_WITHIN_MS)?;
    run.pass_until(
        u64::try_from(SLACK_MS).unwrap_or(0) + SHORT_MS,
        || format!("an attempt through a destination that declares {SHORT_MS} ms had not ended by then"),
        |run| run.effect("short").is_some_and(|fold| !fold.ended.is_empty()),
    )?;
    let short = run.effect("short").expect("the wait saw it");
    let (_, end, ended_at) = short.ended[0];
    let took = ended_at - short.started[0].1;
    holds(end == AttemptEnd::Unknown, || {
        format!("an attempt past its {SHORT_MS} ms deadline ended {end:?}")
    })?;
    let want = i128::from(SHORT_MS);
    holds(took >= want - SLACK_MS && took <= want + SLACK_MS, || {
        format!("an attempt with a deadline of {want} ms ended after {took} ms")
    })?;
    let long = run.until_outcome("long", ANSWERS_AFTER_MS + LONG_MS)?;
    holds(long.ends() == [AttemptEnd::Answered], || {
        format!("a far side that answers inside {LONG_MS} ms left {:?}", long.ends())
    })?;
    holds(long.outcome == Some(EffectOutcome::Answered), || {
        format!("a far side that answers inside {LONG_MS} ms came to {:?}", long.outcome)
    })?;
    let (_, _, ended_at) = long.ended[0];
    let took = ended_at - long.started[0].1;
    let want = i128::from(ANSWERS_AFTER_MS);
    holds(took >= want && took <= want + SLACK_MS, || {
        format!("a far side that answers after {want} ms ended its attempt after {took} ms")
    })?;
    run.until_outcome("short", THIRTY_ONE_DAYS_MS)?;
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    super::world::scripted(seed, script)
}
