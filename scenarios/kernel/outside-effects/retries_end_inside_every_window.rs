//! covers = ["S-WORK-07", "S-DOOR-12"]
//! route = "dst"
//!
//! Resends stop at the stated bound, `EFFECT_RETRY_WINDOW`, which lies inside the 30-day dedup window, so none
//! outlives v2's record of its key, and inside the time a destination says its target keeps keys, and the effect then
//! ends unknown. One destination stays unreachable for 31 simulated days and another answers 503 for good, and each must
//! hear nothing past its bound.
use temper_ir::limits::{EFFECT_RETRY_WINDOW, HISTORY_WINDOW};
use temper_ir::values::{Int, Time};
use temper_kernel::effects::EffectOutcome;
use temper_sim::outside::{Answer, Turn};

use super::world::{
    BRIEF, Fold, Going, KEEPS_KEYS_MS, KEYED, REACHES_WITHIN_MS, Run, THIRTY_ONE_DAYS_MS, address_of, charge_target,
    holds, pay,
};
use crate::Ending;

const TEN_MINUTES_MS: u64 = 600_000;
const SIX_HOURS_MS: u64 = 21_600_000;
/// A little past the bound, for the commit that ends it to land.
const SLACK_MS: u64 = 120_000;

/// No attempt starts past the bound, none is still trying past it, and the effect ends unknown.
fn ended_unknown_inside(fold: &Fold, bound_ms: u64) -> Going<()> {
    holds(fold.outcome == Some(EffectOutcome::Unknown), || {
        format!("an effect past its retries came to {:?}", fold.outcome)
    })?;
    let last = fold.started.last().map_or(0, |(_, at)| *at);
    let took = last - fold.asked_at;
    holds(took <= i128::from(bound_ms), || {
        format!(
            "{} began an attempt {took} ms after its commit, past its bound of {bound_ms} ms",
            fold.asked.key
        )
    })?;
    let last_end = fold.ended.last().map_or(0, |(_, _, at)| *at);
    let kept_on = last_end - fold.asked_at;
    holds(kept_on <= i128::from(bound_ms), || {
        format!(
            "{} kept trying for {kept_on} ms, past its bound of {bound_ms} ms",
            fold.asked.key
        )
    })
}

fn script(run: &mut Run) -> Going<()> {
    let window = HISTORY_WINDOW.value().0;
    run.outside.set_reachable(address_of(KEYED), false);
    run.script(BRIEF, &charge_target(), vec![Turn::Answer(Answer::plain(503, ""))]);
    run.ask(&pay(KEYED), "away")?;
    run.ask(&pay(BRIEF), "brief")?;
    run.pass_until(
        REACHES_WITHIN_MS,
        || "no dial went to an unreachable destination for a move that committed".to_owned(),
        |run| !run.dials_to(KEYED).is_empty(),
    )?;
    run.jump(KEEPS_KEYS_MS + SLACK_MS, TEN_MINUTES_MS)?;
    let heard_at_its_bound = run.heard_at(BRIEF).len();
    holds(heard_at_its_bound > 0, || {
        "the stand-in that answers 503 heard nothing".to_owned()
    })?;
    run.jump(2 * TEN_MINUTES_MS, TEN_MINUTES_MS)?;
    let later = run.heard_at(BRIEF).len();
    holds(later == heard_at_its_bound, || {
        format!(
            "a target keeps its keys {KEEPS_KEYS_MS} ms, and heard {} resends after that",
            later - heard_at_its_bound
        )
    })?;
    let fold = run.until_outcome("brief", SIX_HOURS_MS)?;
    ended_unknown_inside(&fold, KEEPS_KEYS_MS)?;

    // A destination that keeps keys for no stated time is held to the one bound every effect shares, which S-WORK-07
    // states inside the dedup window: no attempt starts past it, and nothing at all goes out past the window.
    let bound = EFFECT_RETRY_WINDOW.value().0;
    holds(bound < window, || {
        format!("the stated retry bound of {bound} ms is not inside the dedup window of {window} ms")
    })?;
    let so_far = run.sim.world().elapsed_ms();
    run.jump((bound + SLACK_MS).saturating_sub(so_far), SIX_HOURS_MS)?;
    let dials_at_the_bound = run.dials_to(KEYED).len();
    run.jump(THIRTY_ONE_DAYS_MS - (bound + SLACK_MS), SIX_HOURS_MS)?;
    let later = run.dials_to(KEYED).len();
    holds(later == dials_at_the_bound, || {
        format!(
            "{} attempts went out past the stated bound of {bound} ms",
            later - dials_at_the_bound
        )
    })?;
    let fold = run.until_outcome("away", SIX_HOURS_MS)?;
    ended_unknown_inside(&fold, bound)?;
    let asked_commit = run.ledger.log("away").first().map(|commit| commit.commit_time.clone());
    holds(asked_commit != Some(Time(Int::from_i128(0))), || {
        "the effect's commit has no time".to_owned()
    })
}

pub fn run(seed: u64) -> Ending {
    super::world::scripted(seed, script)
}
