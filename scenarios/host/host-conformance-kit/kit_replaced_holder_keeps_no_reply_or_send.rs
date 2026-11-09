//! covers = ["S-LOG-06"]
//! route = "dst"
//! fact = "a replaced holder's handler keeping no reply or unconfirmed send"
//!
//! The kit's stale-holder scenario. A holder stalls past a takeover, wakes and finishes what it had open
//! or takes a write that sends a message. Its answer and its message must never leave. A runtime that
//! releases either fails here, on the transition it does.
use super::kit::{Condition, Stale, StallAt, soak, stall_a_holder, start, verdict};
use crate::Ending;
use crate::sample::Sample;
use temper_sim::{Failure, Sim};

const ROUNDS: usize = 8;

fn script(sim: &mut Sim<Sample>, condition: Condition, checks: &mut Stale) -> Result<(), Failure> {
    for at in [StallAt::RunOpen, StallAt::NothingOpen]
        .into_iter()
        .cycle()
        .take(ROUNDS)
    {
        soak(sim, condition, checks)?;
        stall_a_holder(sim, checks, at)?;
        if condition.met(&sim.world()).is_ok() && !checks.stale.is_empty() {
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
    } else {
        Ok(())
    };
    verdict(&sim, condition, failure, fact)
}
