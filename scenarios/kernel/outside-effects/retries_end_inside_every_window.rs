//! covers = ["S-WORK-07", "S-DOOR-12"]
//! route = "dst"
//!
//! Resends stop inside the 30-day dedup window, so none outlives v2's record of its key, and inside the time a
//! destination says its target keeps keys, and the effect then ends unknown. One destination stays unreachable
//! for 31 simulated days and another answers 503 for good, and each must hear nothing past its bound.
use temper_ir::limits::HISTORY_WINDOW;
use temper_ir::values::Time;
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

fn ended_unknown_inside(fold: &Fold, bound_ms: u64) -> Going<()> {
    holds(fold.outcome == Some(EffectOutcome::Unknown), || {
        format!("an effect past its retries came to {:?}", fold.outcome)
    })?;
    let last = fold.ended.last().map_or(0, |(_, _, at)| *at);
    let took = last - fold.asked_at;
    holds(took <= i128::from(bound_ms), || {
        format!("{} kept trying for {took} ms, past its bound of {bound_ms} ms", fold.asked.key)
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
    run.jump(KEEPS_KEYS_MS + SLACK_MS, TEN_MINUTES_MS, |_| Ok(()))?;
    let heard_at_its_bound = run.heard_at(BRIEF).len();
    holds(heard_at_its_bound > 0, || "the stand-in that answers 503 heard nothing".to_owned())?;
    run.jump(2 * TEN_MINUTES_MS, TEN_MINUTES_MS, |_| Ok(()))?;
    let later = run.heard_at(BRIEF).len();
    holds(later == heard_at_its_bound, || {
        format!("a target keeps its keys {KEEPS_KEYS_MS} ms, and heard {} resends after that", later - heard_at_its_bound)
    })?;
    let fold = run.until_outcome("brief", SIX_HOURS_MS)?;
    ended_unknown_inside(&fold, KEEPS_KEYS_MS)?;

    let so_far = u64::try_from(run.sim.world().elapsed_ms()).unwrap_or(0);
    run.jump(window.saturating_sub(so_far), SIX_HOURS_MS, |_| Ok(()))?;
    let dials_at_the_window = run.dials_to(KEYED).len();
    run.jump(THIRTY_ONE_DAYS_MS - window, SIX_HOURS_MS, |_| Ok(()))?;
    let later = run.dials_to(KEYED).len();
    holds(later == dials_at_the_window, || {
        format!("{} attempts went out past the dedup window", later - dials_at_the_window)
    })?;
    let fold = run.until_outcome("away", SIX_HOURS_MS)?;
    ended_unknown_inside(&fold, window)?;
    let asked_commit = run.ledger.log("away").first().map(|commit| commit.commit_time.clone());
    holds(asked_commit != Some(Time(temper_ir::values::Int::from_i128(0))), || {
        "the effect's commit has no time".to_owned()
    })
}

pub fn run(seed: u64) -> Ending {
    super::world::scripted(seed, script)
}
