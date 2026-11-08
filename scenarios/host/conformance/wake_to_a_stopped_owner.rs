//! covers = ["S-LOG-06", "C-09"]
//! route = "dst"
//! fact = "a timer is delivered at least once while set, even on an unloaded actor"
//!
//! A timer's owner stalls past its lease and stops, with its process still up and every connection open,
//! as a stall shorter than a keepalive or a brief loss of the bucket leaves it. Nothing here ends that
//! process, so it stays stopped for the rest of the run. The other nodes have a route to it, so a wake
//! takes that route, and a node that can load nothing has to say so. Then the route goes, a later scan
//! looks the actor up again, finds its lease has run out, and another node runs the timer.
use super::wake_scripted::{
    ACTOR, IDLE_MS, WATCHED_MS, Watch, knows_the_way, scan_at_the_minute, timer_set_on, up_to_the_minute,
};
use crate::Ending;
use crate::sample::Sample;
use crate::workload::ending;
use temper_sim::{Failure, Sim, Step};

const OWNER: u64 = 2;
const SCANNER: u64 = 1;
const OTHER: u64 = 3;

fn scripted(seed: u64, checks: &mut Watch) -> Result<Sim<Sample>, Failure> {
    let (mut sim, minute) = timer_set_on(OWNER, seed, checks)?;
    knows_the_way(&mut sim, SCANNER, checks)?;
    knows_the_way(&mut sim, OTHER, checks)?;
    // It unloads, so what a wake finds on its owner is an actor to load.
    sim.pass(2 * IDLE_MS, &[1, 2, 3], checks)?;
    sim.apply(Step::Pause(OWNER), checks)?;
    let past_its_lease = 2 * sim.lease_ms();
    sim.pass(past_its_lease, &[SCANNER, OTHER], checks)?;
    sim.apply(Step::Resume(OWNER), checks)?;
    sim.apply(Step::Timer(OWNER), checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    up_to_the_minute(&mut sim, minute, &[1, 2, 3], checks)?;
    checks.wakes.clear();
    scan_at_the_minute(&mut sim, SCANNER, checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    sim.pass(WATCHED_MS, &[1, 2, 3], checks)?;
    Ok(sim)
}

pub fn run(seed: u64) -> Ending {
    let mut checks = Watch::default();
    let sim = match scripted(seed, &mut checks) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let to_owner = checks.wakes.iter().filter(|(_, to)| *to == OWNER).count();
    let last = if !checks.answered {
        Err("the timer's setting was never answered: nothing tested".to_owned())
    } else if !checks.unloaded_from.contains(&OWNER) {
        Err("the actor never unloaded from its owner: nothing tested".to_owned())
    } else if !checks.stopped.contains(&OWNER) {
        Err("the owner never stopped: nothing tested".to_owned())
    } else if to_owner == 0 {
        Err(format!(
            "no wake took the route to the stopped owner, of {:?}: nothing tested",
            checks.wakes
        ))
    } else if checks.fired_on.is_empty() {
        Err(format!(
            "{to_owner} wakes went to the stopped owner, of {}, and in {} ms nothing ran the timer of {ACTOR}, on nodes {:?}",
            checks.wakes.len(),
            sim.world().elapsed_ms(),
            checks.restored_on
        ))
    } else if checks.fired_on.contains(&OWNER) {
        Err("the timer ran on the node that stopped".to_owned())
    } else {
        Ok(())
    };
    ending(&sim, None, last)
}
