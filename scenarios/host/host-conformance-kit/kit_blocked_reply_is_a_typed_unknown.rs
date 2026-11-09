//! covers = ["S-LOG-06"]
//! route = "dst"
//! fact = "a blocked reply reaching its caller as a typed unknown"
//!
//! A replaced holder finishes a run whose reply the runtime blocks. Its caller must hear that it may
//! have run, and never that it did not: the run's changes may survive in the window section 0 allows.
use super::kit::{Condition, Stale, StallAt, soak, stall_a_holder, start, verdict};
use crate::Ending;
use crate::sample::Sample;
use temper_sim::{Failure, Sim};

const ROUNDS: usize = 8;

fn script(sim: &mut Sim<Sample>, condition: Condition, checks: &mut Stale) -> Result<(), Failure> {
    for _ in 0..ROUNDS {
        soak(sim, condition, checks)?;
        stall_a_holder(sim, checks, StallAt::NothingOpen)?;
        if condition.met(&sim.world()).is_ok() && !checks.told_unknown.is_empty() {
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
    let fact = if checks.stale.is_empty() {
        Err("no replaced holder finished a run: nothing tested".to_owned())
    } else if checks.told_unknown.is_empty() {
        Err(format!(
            "replaced holders finished {:?}, and no caller heard a typed unknown",
            checks.stale
        ))
    } else {
        Ok(())
    };
    verdict(&sim, condition, failure, fact)
}
