//! covers = ["C-09"]
//! route = "dst"
//! fact = "a timer is delivered at least once while set, even on an unloaded actor"
//!
//! Each actor sets a timer and goes idle until it unloads. Nothing else asks for it, and faults go on.
//! Every timer whose setting was answered must run.
use crate::Ending;
use crate::sample::Sample;
use crate::workload::{ending, run_seed};
use std::collections::BTreeSet;
use temper_sim::{Event, FaultKind, NodeView, Options, Request, Scenario, Schedule, World};

const ACTORS: [&str; 3] = ["t1", "t2", "t3"];
const DUE_IN_MS: u64 = 90_000;
const IDLE_MS: u64 = 5_000;

#[derive(Default)]
struct Delivered {
    asked: usize,
    set: BTreeSet<String>,
    left_idle: BTreeSet<String>,
    fired: BTreeSet<String>,
}
impl Scenario for Delivered {
    fn next_request(&mut self, _: &mut Schedule) -> Option<Request> {
        let actor = ACTORS.get(self.asked)?;
        self.asked += 1;
        Some(Request {
            actor: (*actor).to_owned(),
            body: format!("timer t {DUE_IN_MS} 8 0").into_bytes(),
        })
    }
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Answered { actor, .. } => {
                self.set.insert(actor.clone());
            }
            Event::Left { actor, .. } => {
                self.left_idle.insert(actor.clone());
            }
            _ => {}
        }
        Ok(())
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        for actor in node.actors() {
            if node.rows(&actor, b"fired/t")?.is_some_and(|rows| !rows.is_empty()) {
                self.fired.insert(actor);
            }
        }
        Ok(())
    }
    fn done(&self, _: &World<'_>) -> bool {
        self.asked == ACTORS.len() && !self.set.is_empty() && self.set.is_subset(&self.fired)
    }
}

pub fn run(seed: u64) -> Ending {
    let faults = vec![
        FaultKind::CrashRestart,
        FaultKind::StalledHolder,
        FaultKind::StoreReplyLost,
        FaultKind::MessageLost,
        FaultKind::ClockSkew,
    ];
    let options = Options {
        faults,
        steps: 60_000,
        idle_ms: IDLE_MS,
        ..Options::default()
    };
    let mut checks = Delivered::default();
    let (sim, failure) = run_seed::<Sample>(seed, options, &mut checks);
    let last = if checks.set.is_empty() {
        Err("no timer's setting was answered: nothing tested".to_owned())
    } else if !checks.set.is_subset(&checks.fired) {
        let missing: Vec<_> = checks.set.difference(&checks.fired).collect();
        Err(format!(
            "timers set and answered that never ran: {missing:?}, in {} ms",
            sim.world().elapsed_ms()
        ))
    } else if checks.left_idle.is_empty() {
        Err("no actor unloaded before its timer: nothing tested".to_owned())
    } else {
        Ok(())
    };
    ending(&sim, failure, last)
}
