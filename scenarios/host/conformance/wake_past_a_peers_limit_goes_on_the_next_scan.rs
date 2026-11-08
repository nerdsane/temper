//! covers = ["S-LOG-06", "C-09"]
//! route = "dst"
//! fact = "a timer is delivered at least once while set, even on an unloaded actor"
//!
//! A scan finds more actors due on one peer than wakes may wait on it. A wake that never left this node
//! has not failed, so it owes nothing to the scan's backoff, which doubles up to ten minutes: if it did,
//! the entries past the limit would keep each other's company on later scans, behind the same first few.
//! So each scan sends the next few, and every timer runs after about as many scans as that takes.
use crate::Ending;
use crate::sample::Sample;
use crate::workload::ending;
use std::collections::BTreeSet;
use temper_sim::{Event, Failure, NodeView, Options, Scenario, Sim, Step, World};

const OWNER: u64 = 2;
const SCANNER: u64 = 1;
const ACTORS: u64 = 12;
const PEER_WAITING_LIMIT: usize = 4;
const IDLE_MS: u64 = 5_000;
const DUE_IN_MS: u64 = 5 * 60_000;
const MINUTE_MS: u64 = 60_000;
/// Twelve wakes, two at a time, once a minute, and as long again for a scan to find each one's load done.
const WATCHED_MS: u64 = 12 * MINUTE_MS;

fn actor(i: u64) -> String {
    format!("due{i}")
}

#[derive(Default)]
struct Watch {
    set: BTreeSet<String>,
    fired: BTreeSet<String>,
    wake_frames: usize,
}
impl Scenario for Watch {
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Answered { actor, body, .. } if body.starts_with(b"timer") => {
                self.set.insert(actor.clone());
            }
            Event::WakeSent { .. } => self.wake_frames += 1,
            _ => {}
        }
        Ok(())
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        for i in 0..ACTORS {
            let name = actor(i);
            if node.rows(&name, b"fired/t")?.is_some_and(|rows| !rows.is_empty()) {
                self.fired.insert(name);
            }
        }
        Ok(())
    }
}

fn scripted(seed: u64, checks: &mut Watch) -> Result<Sim<Sample>, Failure> {
    let options = Options {
        faults: vec![],
        idle_ms: IDLE_MS,
        peer_waiting_limit: Some(PEER_WAITING_LIMIT),
        ..Options::default()
    };
    let mut sim = Sim::<Sample>::start(seed, options, checks)?;
    let due = sim.world().wall_ms() + DUE_IN_MS;
    for i in 0..ACTORS {
        sim.send(OWNER, &actor(i), format!("timer t {DUE_IN_MS} 8 0").as_bytes(), checks)?;
        sim.drive(checks, |_| true, |_| false)?;
        // The scanner comes to know the way to each.
        sim.send(SCANNER, &actor(i), b"read", checks)?;
        sim.drive(checks, |_| true, |_| false)?;
    }
    let now = sim.world().wall_ms();
    let minute = due / MINUTE_MS * MINUTE_MS;
    sim.pass(minute.saturating_sub(1).saturating_sub(now), &[1, 2, 3], checks)?;
    sim.apply(Step::Advance(1), checks)?;
    sim.apply(Step::Scan(SCANNER), checks)?;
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
    let last = if checks.set.len() as u64 != ACTORS {
        Err(format!("{} timers were set: nothing tested", checks.set.len()))
    } else if checks.wake_frames == 0 {
        Err("no wake left the scanner: nothing tested".to_owned())
    } else if checks.fired.len() as u64 != ACTORS {
        Err(format!(
            "{} of {ACTORS} timers ran, {WATCHED_MS} ms after the scan, with {} wakes' frames sent",
            checks.fired.len(),
            checks.wake_frames
        ))
    } else {
        Ok(())
    };
    ending(&sim, None, last)
}
