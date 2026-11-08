//! covers = ["S-LOG-06", "C-09"]
//! route = "dst"
//! fact = "a timer is delivered at least once while set, even on an unloaded actor"
//!
//! A wake's connection breaks with the frame still out, and the frame is lost. The scan has no way to tell
//! whether it arrived, and it needs none: the entry stays, a later scan sends another wake, and the timer
//! runs on its owner, which stayed up throughout.
use super::wake_scripted::{
    WATCHED_MS, Watch, frames_held_back, knows_the_way, scan_at_the_minute, timer_set_on, up_to_the_minute,
};
use crate::Ending;
use crate::sample::Sample;
use crate::workload::ending;
use temper_sim::{Failure, FaultKind, Sim, Step};

const OWNER: u64 = 2;
const SCANNER: u64 = 1;

fn scripted(seed: u64, checks: &mut Watch) -> Result<Sim<Sample>, Failure> {
    let (mut sim, minute) = timer_set_on(OWNER, seed, checks)?;
    knows_the_way(&mut sim, SCANNER, checks)?;
    up_to_the_minute(&mut sim, minute, &[1, 2, 3], checks)?;
    scan_at_the_minute(&mut sim, SCANNER, checks)?;
    frames_held_back(&mut sim, checks)?;
    if let Some(frame) = sim.wake_frames().first().copied() {
        sim.apply(Step::NetBreak(SCANNER, OWNER), checks)?;
        sim.apply(Step::NetLose(frame), checks)?;
    }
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
    let lost = sim
        .landed()
        .get(&FaultKind::MessageLost)
        .map_or(0, |landed| landed.times);
    let last = if !checks.answered {
        Err("the timer's setting was never answered: nothing tested".to_owned())
    } else if lost == 0 {
        Err(format!(
            "no wake's frame was lost, of {:?}: nothing tested",
            checks.wakes
        ))
    } else if !checks.fired_on.contains(&OWNER) {
        Err(format!(
            "a wake was lost and in {} ms the timer ran on {:?}, and not on its owner, node {OWNER}",
            sim.world().elapsed_ms(),
            checks.fired_on
        ))
    } else {
        Ok(())
    };
    ending(&sim, None, last)
}
