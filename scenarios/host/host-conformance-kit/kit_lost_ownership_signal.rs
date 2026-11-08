//! covers = ["S-LOG-06"]
//! route = "dst"
//! fact = "the lost-ownership signal"
//!
//! A holder stalls past a takeover and wakes. The node part of the seam must tell it that it no longer
//! holds the actor, naming the epoch it lost, and must never name an epoch that is still to come.
use super::kit::{Condition, Replaced, Stale, StallAt, run_until, soak, stall_a_holder, start, verdict};
use crate::Ending;
use crate::sample::Sample;
use temper_sim::{Failure, Sim};

const ROUNDS: usize = 8;

fn told(replaced: &[Replaced], checks: &Stale) -> bool {
    replaced
        .iter()
        .any(|holder| checks.lost_signals.contains(&holder.signal()))
}

fn script(
    sim: &mut Sim<Sample>,
    condition: Condition,
    checks: &mut Stale,
    replaced: &mut Vec<Replaced>,
) -> Result<(), Failure> {
    for _ in 0..ROUNDS {
        soak(sim, condition, checks)?;
        if let Some(holder) = stall_a_holder(sim, checks, StallAt::NothingOpen)? {
            run_until(sim, checks, |checks, _| checks.lost_signals.contains(&holder.signal()))?;
            replaced.push(holder);
        }
        if condition.met(&sim.world()).is_ok() && told(replaced, checks) {
            break;
        }
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let condition = Condition::of_seed(seed);
    let mut checks = Stale::default();
    let mut replaced = vec![];
    let mut sim = start::<Sample>(seed, condition, condition.options(3_000));
    let failure = script(&mut sim, condition, &mut checks, &mut replaced).err();
    let fact = if checks.stale.is_empty() {
        Err("no replaced holder finished a run: nothing tested".to_owned())
    } else if !told(&replaced, &checks) {
        Err(format!(
            "{} holders stalled past a takeover, and no signal told any of them",
            replaced.len()
        ))
    } else {
        Ok(())
    };
    verdict(&sim, condition, failure, fact)
}
