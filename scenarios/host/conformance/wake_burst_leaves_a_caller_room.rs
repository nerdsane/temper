//! covers = ["S-LOG-06", "C-09"]
//! route = "dst"
//! fact = "a timer is delivered at least once while set, even on an unloaded actor"
//!
//! A scan finds many actors due on one peer at once, with few sends allowed to wait on that peer and the
//! wakes' frames still out. A caller's message to that peer gets through, since wakes can wait for a
//! later scan and a caller cannot. Every timer still runs, on later scans.
use crate::Ending;
use crate::sample::Sample;
use crate::workload::ending;
use std::collections::BTreeSet;
use temper_sim::{Event, Failure, NodeView, Options, Scenario, Sim, Step, World};

const OWNER: u64 = 2;
const SCANNER: u64 = 1;
const CALLER: &str = "caller";
const ACTORS: u64 = 12;
const PEER_WAITING_LIMIT: usize = 4;
const IDLE_MS: u64 = 5_000;
const DUE_IN_MS: u64 = 5 * 60_000;
const MINUTE_MS: u64 = 60_000;
/// Long past the scan, through later scans and their backoff.
const WATCHED_MS: u64 = 30 * MINUTE_MS;

fn actor(i: u64) -> String {
    format!("due{i}")
}

#[derive(Default)]
struct Watch {
    set: BTreeSet<String>,
    fired: BTreeSet<String>,
    wake_frames: usize,
    caller_answers: usize,
    caller_refused: Vec<String>,
    caller_asked: bool,
}
impl Scenario for Watch {
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Answered { actor, body, .. } if body.starts_with(b"timer") => {
                self.set.insert(actor.clone());
            }
            Event::Answered { actor, .. } if actor == CALLER && self.caller_asked => self.caller_answers += 1,
            Event::NotAnswered { actor, .. } if actor == CALLER && self.caller_asked => {
                self.caller_refused.push(format!("{event:?}"));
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

/// Returns how many wakes' frames were out when the caller asked.
fn scripted(seed: u64, checks: &mut Watch) -> Result<(Sim<Sample>, usize), Failure> {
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
    sim.send(OWNER, CALLER, b"read", checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    sim.send(SCANNER, CALLER, b"read", checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    let now = sim.world().wall_ms();
    let minute = due / MINUTE_MS * MINUTE_MS;
    sim.pass(minute.saturating_sub(1).saturating_sub(now), &[1, 2, 3], checks)?;
    sim.apply(Step::Advance(1), checks)?;
    sim.apply(Step::Scan(SCANNER), checks)?;
    let held = |step: &Step| !matches!(step, Step::NetCarry(_));
    sim.drive(checks, held, |_| false)?;
    let out = sim.wake_frames().len();
    checks.caller_asked = true;
    sim.send(SCANNER, CALLER, b"read", checks)?;
    sim.drive(checks, held, |_| false)?;
    sim.drive(checks, |_| true, |_| false)?;
    sim.pass(WATCHED_MS, &[1, 2, 3], checks)?;
    Ok((sim, out))
}

pub fn run(seed: u64) -> Ending {
    let mut checks = Watch::default();
    let (sim, out) = match scripted(seed, &mut checks) {
        Ok(ran) => ran,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let last = if checks.set.len() as u64 != ACTORS {
        Err(format!("{} timers were set: nothing tested", checks.set.len()))
    } else if out == 0 {
        Err(format!(
            "no wake's frame was out when the caller asked, of {} in all: nothing tested",
            checks.wake_frames
        ))
    } else if !checks.caller_refused.is_empty() {
        Err(format!(
            "with {out} wakes' frames out and a limit of {PEER_WAITING_LIMIT}, the caller heard {:?}",
            checks.caller_refused
        ))
    } else if checks.caller_answers == 0 {
        Err("the caller was never answered".to_owned())
    } else if checks.fired.len() as u64 != ACTORS {
        Err(format!(
            "{} of {ACTORS} timers ran, in {} ms",
            checks.fired.len(),
            sim.world().elapsed_ms()
        ))
    } else {
        Ok(())
    };
    ending(&sim, None, last)
}
