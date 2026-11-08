//! covers = ["S-LOG-06", "C-09"]
//! route = "dst"
//! fact = "a timer is delivered at least once while set, even on an unloaded actor"
//!
//! A wake's frame arrives many times: at once, soon after, while the timer runs, after it has run and its
//! entry has gone, and with the actor's next timer set. The timer runs on its owner and its history holds
//! that run once, the next timer waits for its own deadline and runs once too, no other node loads the
//! actor, and a copy's only cost is a load of the owner's.
use super::wake_scripted::{
    ACTOR, Counting, WATCHED_MS, Watch, frames_held_back, knows_the_way, scan_at_the_minute, timer_set_on,
    up_to_the_minute,
};
use crate::Ending;
use crate::workload::ending;
use temper_sim::{Failure, FaultKind, Sim, Step};

const OWNER: u64 = 2;
const SCANNER: u64 = 1;
const COPIES: u64 = 5;
/// Long enough that the timer has run and its actor has gone idle, with the last copy still out.
const AFTER_IT_RAN_MS: u64 = 60_000;
const NEXT_DUE_IN_MS: u64 = 10 * 60_000;

/// Returns when the next timer comes due.
fn scripted(seed: u64, checks: &mut Watch) -> Result<(Sim<Counting>, u64), Failure> {
    let (mut sim, minute) = timer_set_on(OWNER, seed, checks)?;
    knows_the_way(&mut sim, SCANNER, checks)?;
    up_to_the_minute(&mut sim, minute, &[1, 2, 3], checks)?;
    scan_at_the_minute(&mut sim, SCANNER, checks)?;
    frames_held_back(&mut sim, checks)?;
    if let Some(frame) = sim.wake_frames().first().copied() {
        for _ in 0..COPIES {
            sim.apply(Step::NetCopy(frame), checks)?;
        }
        let sent = sim.world().wall_ms();
        let holds = [
            0,
            50 + seed % 500,
            2_000 + seed % 4_000,
            AFTER_IT_RAN_MS / 2,
            4 * AFTER_IT_RAN_MS,
        ];
        let copies: Vec<u64> = sim.wake_frames().into_iter().skip(1).collect();
        for (copy, hold) in copies.into_iter().zip(holds).filter(|(_, hold)| *hold > 0) {
            sim.apply(Step::NetHold(copy, sent + hold), checks)?;
        }
    }
    sim.drive(checks, |_| true, |_| false)?;
    sim.pass(AFTER_IT_RAN_MS, &[1, 2, 3], checks)?;
    let next_due = sim.world().wall_ms() + NEXT_DUE_IN_MS;
    sim.send(OWNER, ACTOR, format!("timer u {NEXT_DUE_IN_MS} 8 0").as_bytes(), checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    sim.pass(WATCHED_MS / 2, &[1, 2, 3], checks)?;
    Ok((sim, next_due))
}

pub fn run(seed: u64) -> Ending {
    let mut checks = Watch::default();
    let (sim, next_due) = match scripted(seed, &mut checks) {
        Ok(ran) => ran,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let copied = sim
        .landed()
        .get(&FaultKind::MessageDuplicated)
        .map_or(0, |landed| landed.times);
    let strangers: Vec<u64> = checks
        .restored_on
        .iter()
        .copied()
        .filter(|node| *node != OWNER)
        .collect();
    let applied_at = |timer: &str| checks.first_applied_ms.get(timer).copied();
    let last = if !checks.answered {
        Err("the timer's setting was never answered: nothing tested".to_owned())
    } else if copied < COPIES {
        Err(format!(
            "no wake's frame arrived twice, of {:?}: nothing tested",
            checks.wakes
        ))
    } else if !checks.fired_on.contains(&OWNER) {
        Err(format!(
            "the timer ran on {:?}, and not on its owner, node {OWNER}",
            checks.fired_on
        ))
    } else if applied_at("t").is_none() {
        Err("the timer's history holds no run of it".to_owned())
    } else if applied_at("u").is_none() {
        Err("the next timer never ran".to_owned())
    } else if applied_at("u").is_some_and(|at| at < next_due) {
        Err(format!(
            "the next timer ran at {:?}, before its deadline {next_due}, on a copy of the old wake",
            applied_at("u")
        ))
    } else if !strangers.is_empty() {
        Err(format!("{ACTOR} loaded on {strangers:?} too, on a wake for its owner"))
    } else {
        Ok(())
    };
    ending(&sim, None, last)
}
