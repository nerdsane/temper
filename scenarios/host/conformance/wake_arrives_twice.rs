//! covers = ["S-LOG-06", "C-09"]
//! route = "dst"
//! fact = "a timer is delivered at least once while set, even on an unloaded actor"
//!
//! A wake's frame arrives twice. On some seeds the copy comes straight after, while the actor is loading.
//! On the others it comes long after, when the timer has run and its entry has gone. Either way the timer
//! runs on its owner, no other node loads the actor, and the copy's only cost is a load of the owner's.
use super::wake_scripted::{
    ACTOR, WATCHED_MS, Watch, frames_held_back, knows_the_way, scan_at_the_minute, timer_set_on, up_to_the_minute,
};
use crate::Ending;
use crate::sample::Sample;
use crate::workload::ending;
use temper_sim::{Failure, FaultKind, Sim, Step};

const OWNER: u64 = 2;
const SCANNER: u64 = 1;
/// Long enough that the first copy's timer has run and its actor has gone idle.
const COPY_LATE_MS: u64 = 90_000;

fn scripted(seed: u64, checks: &mut Watch) -> Result<Sim<Sample>, Failure> {
    let (mut sim, minute) = timer_set_on(OWNER, seed, checks)?;
    knows_the_way(&mut sim, SCANNER, checks)?;
    up_to_the_minute(&mut sim, minute, &[1, 2, 3], checks)?;
    scan_at_the_minute(&mut sim, SCANNER, checks)?;
    frames_held_back(&mut sim, checks)?;
    if let Some(frame) = sim.wake_frames().first().copied() {
        sim.apply(Step::NetCopy(frame), checks)?;
        let copy = sim.wake_frames().last().copied();
        if let (Some(copy), 1) = (copy, seed % 2) {
            let late = sim.world().wall_ms() + COPY_LATE_MS;
            sim.apply(Step::NetHold(copy, late), checks)?;
        }
    }
    sim.drive(checks, |_| true, |_| false)?;
    sim.pass(WATCHED_MS / 9, &[1, 2, 3], checks)?;
    Ok(sim)
}

pub fn run(seed: u64) -> Ending {
    let mut checks = Watch::default();
    let sim = match scripted(seed, &mut checks) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let twice = sim
        .landed()
        .get(&FaultKind::MessageDuplicated)
        .map_or(0, |landed| landed.times);
    let strangers: Vec<u64> = checks
        .restored_on
        .iter()
        .copied()
        .filter(|node| *node != OWNER)
        .collect();
    let last = if !checks.answered {
        Err("the timer's setting was never answered: nothing tested".to_owned())
    } else if twice == 0 {
        Err(format!(
            "no wake's frame arrived twice, of {:?}: nothing tested",
            checks.wakes
        ))
    } else if !checks.fired_on.contains(&OWNER) {
        Err(format!(
            "the timer ran on {:?}, and not on its owner, node {OWNER}",
            checks.fired_on
        ))
    } else if !strangers.is_empty() {
        Err(format!("{ACTOR} loaded on {strangers:?} too, on a wake for its owner"))
    } else {
        Ok(())
    };
    ending(&sim, None, last)
}
