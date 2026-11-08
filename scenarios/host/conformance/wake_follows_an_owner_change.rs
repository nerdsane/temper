//! covers = ["S-LOG-06", "C-09"]
//! route = "dst"
//! fact = "a timer is delivered at least once while set, even on an unloaded actor"
//!
//! A scanner's route to an actor is out of date. Node 3 learned the way to node 1, and then node 2 took
//! the actor over with node 1 still up, so nothing broke the connection or the route. The wake goes to
//! node 1, which no longer owns the actor and says who does, and it follows to node 2, which runs the
//! timer. Nothing else asks for the actor.
use super::scripted::node_2_creeps_past_node_1;
use super::wake_scripted::{
    ACTOR, IDLE_MS, Watch, WATCHED_MS, knows_the_way, scan_at_the_minute, timer_set_on, up_to_the_minute,
};
use crate::Ending;
use crate::sample::Sample;
use crate::workload::ending;
use temper_sim::{Failure, Sim, Step};

const FIRST_OWNER: u64 = 1;
const NEXT_OWNER: u64 = 2;
const SCANNER: u64 = 3;

fn scripted(seed: u64, checks: &mut Watch) -> Result<Sim<Sample>, Failure> {
    let (mut sim, minute) = timer_set_on(FIRST_OWNER, seed, checks)?;
    knows_the_way(&mut sim, SCANNER, checks)?;
    // It unloads from its first owner, which holds nothing of it from then on.
    sim.pass(2 * IDLE_MS, &[1, 2, 3], checks)?;
    node_2_creeps_past_node_1(&mut sim, |_| true, checks)?;
    sim.send(NEXT_OWNER, ACTOR, b"read", checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    sim.apply(Step::ClockAhead(NEXT_OWNER, 0), checks)?;
    up_to_the_minute(&mut sim, minute, &[1, 2, 3], checks)?;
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
    let moved = checks.restored_on.contains(&FIRST_OWNER) && checks.restored_on.contains(&NEXT_OWNER);
    let last = if !checks.answered {
        Err("the timer's setting was never answered: nothing tested".to_owned())
    } else if !checks.unloaded_from.contains(&FIRST_OWNER) || !checks.unloaded_from.contains(&NEXT_OWNER) {
        Err(format!(
            "unloaded only from {:?}: nothing tested",
            checks.unloaded_from
        ))
    } else if !moved {
        Err(format!(
            "restored only on {:?}, so ownership never moved: nothing tested",
            checks.restored_on
        ))
    } else if !checks.wakes.contains(&(SCANNER, FIRST_OWNER)) {
        Err(format!(
            "no wake took the old route to node {FIRST_OWNER}, only {:?}: nothing tested",
            checks.wakes
        ))
    } else if !checks.wakes.contains(&(SCANNER, NEXT_OWNER)) {
        Err(format!(
            "the wake met node {FIRST_OWNER}, which no longer owns the actor, and never went on to node {NEXT_OWNER}: {:?}",
            checks.wakes
        ))
    } else if !checks.fired_on.contains(&NEXT_OWNER) {
        Err(format!(
            "the timer ran on {:?}, and not on its owner, node {NEXT_OWNER}",
            checks.fired_on
        ))
    } else {
        Ok(())
    };
    ending(&sim, None, last)
}
