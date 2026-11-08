//! covers = ["S-LOG-06"]
//! route = "dst"
//! fact = "no restore after a later holder's first snapshot holds what a replaced holder wrote after it"
//!
//! A holder stalls and the next one answers, so it has stored its first snapshot. The old holder wakes
//! and writes. The new holder dies, and a later restore must not show what the old one wrote. A runtime
//! that restores it fails here.
use super::kit::{Condition, Stale, StallAt, is_up, run_until, soak, stall_a_holder, start, verdict};
use crate::Ending;
use crate::sample::Sample;
use temper_sim::{Failure, Sim, Step};

const ROUNDS: usize = 16;

fn script(sim: &mut Sim<Sample>, condition: Condition, checks: &mut Stale) -> Result<(), Failure> {
    for _ in 0..ROUNDS {
        soak(sim, condition, checks)?;
        let Some(replaced) = stall_a_holder(sim, checks, StallAt::NothingOpen)? else {
            continue;
        };
        let next_holder = checks.holder(&replaced.actor).filter(|node| *node != replaced.node);
        if let Some(next_holder) = next_holder.filter(|node| is_up(&sim.world(), *node)) {
            let before = checks.restores_checked;
            sim.apply(Step::Crash(next_holder), checks)?;
            checks.ask(Some(replaced.actor));
            run_until(sim, checks, |checks, _| checks.restores_checked > before)?;
            checks.ask(None);
        }
        if condition.met(&sim.world()).is_ok() && checks.restores_checked > 0 {
            break;
        }
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let condition = Condition::of_seed(seed);
    let mut checks = Stale::default();
    let mut sim = start::<Sample>(seed, condition, condition.options(3_000));
    let failure = script(&mut sim, condition, &mut checks).err();
    let fact = if checks.restores_checked == 0 {
        Err(format!(
            "no restore came after a replaced holder wrote past the next holder's first snapshot ({} such writes): nothing tested",
            checks.after_snapshot.len()
        ))
    } else {
        Ok(())
    };
    verdict(&sim, condition, failure, fact)
}
