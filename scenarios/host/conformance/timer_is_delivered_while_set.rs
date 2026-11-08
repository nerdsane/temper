//! Known failing on the pinned runtime on several nodes, so it declares no covers line until the lead
//! rules on it. `timer_is_delivered_on_one_node` is this scenario where the fact holds.
//! fact = "a timer is delivered at least once while set, even on an unloaded actor"
//!
//! Each actor sets a timer, sets another and cancels that, and goes idle until it unloads. Nothing else
//! asks for it, and faults go on. Every timer still set must run, and the cancelled one must not.
use crate::Ending;
use crate::sample::Sample;
use crate::workload::{ending, run_seed};
use std::collections::BTreeMap;
use temper_sim::{Event, FaultKind, NodeView, Options, Request, Scenario, Schedule, World};

const ACTORS: [&str; 3] = ["t1", "t2", "t3"];
const DUE_IN_MS: u64 = 90_000;
const CANCELLED_DUE_IN_MS: u64 = 60_000;
/// A cancel answered this soon after its setting landed before that timer was due, whatever the skew.
const CANCEL_IN_TIME_MS: u64 = 20_000;
const IDLE_MS: u64 = 5_000;

#[derive(Default)]
struct Timers {
    /// A request is out, and this actor's next waits to hear how it ended.
    waiting: bool,
    set: bool,
    other_set_at: Option<u64>,
    cancelled: bool,
    /// An attempt at the other timer ended with no answer, so it may still land after the cancel.
    other_in_doubt: bool,
    must_not_fire: bool,
    unloaded: bool,
    fired: bool,
}

#[derive(Default)]
struct Delivered {
    actors: BTreeMap<String, Timers>,
}
impl Delivered {
    fn of(&mut self, actor: &str) -> &mut Timers {
        self.actors.entry(actor.to_owned()).or_default()
    }
}
impl Scenario for Delivered {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        let actor = ACTORS[rng.choose(ACTORS.len())];
        let timers = self.of(actor);
        if timers.waiting {
            return None;
        }
        let body = if !timers.set {
            format!("timer t {DUE_IN_MS} 8 0")
        } else if timers.other_set_at.is_none() {
            format!("timer c {CANCELLED_DUE_IN_MS} 8 0")
        } else if !timers.cancelled {
            "cancel c".to_owned()
        } else {
            return None;
        };
        timers.waiting = true;
        Some(Request {
            actor: actor.to_owned(),
            body: body.into_bytes(),
        })
    }
    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        match event {
            Event::Answered { actor, body, .. } => {
                let now = world.elapsed_ms();
                let timers = self.of(actor);
                timers.waiting = false;
                if body.starts_with(b"timer t") {
                    timers.set = true;
                } else if body.starts_with(b"timer c") {
                    timers.other_set_at = Some(now);
                } else if body.starts_with(b"cancel") {
                    timers.cancelled = true;
                    let soon = timers.other_set_at.is_some_and(|at| now - at < CANCEL_IN_TIME_MS);
                    timers.must_not_fire = soon && !timers.other_in_doubt;
                }
            }
            Event::NotAnswered { actor, body, .. } => {
                let timers = self.of(actor);
                timers.waiting = false;
                timers.other_in_doubt |= body.starts_with(b"timer c");
            }
            _ => {}
        }
        Ok(())
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        for actor in node.actors() {
            let fired_t = node.rows(&actor, b"fired/t")?.is_some_and(|rows| !rows.is_empty());
            let fired_c = node.rows(&actor, b"fired/c")?.is_some_and(|rows| !rows.is_empty());
            let timers = self.of(&actor);
            timers.fired |= fired_t;
            if fired_c && timers.must_not_fire {
                return Err(format!("{actor} ran a timer it had cancelled, on node {}", node.id()));
            }
        }
        Ok(())
    }
    fn across_nodes(&mut self, world: &World<'_>) -> Result<(), String> {
        for (actor, timers) in &mut self.actors {
            if timers.set && !timers.fired && world.nodes().iter().all(|n| !n.actors().contains(actor)) {
                timers.unloaded = true;
            }
        }
        Ok(())
    }
    fn done(&self, _: &World<'_>) -> bool {
        self.actors.len() == ACTORS.len() && self.actors.values().all(|t| t.cancelled && t.fired)
    }
}

pub fn run(seed: u64) -> Ending {
    on_nodes(seed, vec![1, 2, 3])
}

pub fn on_nodes(seed: u64, nodes: Vec<u64>) -> Ending {
    let faults = vec![
        FaultKind::CrashRestart,
        FaultKind::StalledHolder,
        FaultKind::StoreReplyLost,
        FaultKind::MessageLost,
        FaultKind::ClockSkew,
    ];
    let options = Options {
        nodes,
        faults,
        steps: 60_000,
        idle_ms: IDLE_MS,
        ..Options::default()
    };
    let mut checks = Delivered::default();
    let (sim, failure) = run_seed::<Sample>(seed, options, &mut checks);
    let set: Vec<&String> = checks.actors.iter().filter(|(_, t)| t.set).map(|(a, _)| a).collect();
    let never: Vec<&String> = checks
        .actors
        .iter()
        .filter(|(_, t)| t.set && !t.fired)
        .map(|(a, _)| a)
        .collect();
    let last = if set.len() < ACTORS.len() {
        Err(format!("only {set:?} had a timer's setting answered: nothing tested"))
    } else if !never.is_empty() {
        Err(format!(
            "timers set and answered that never ran: {never:?}, in {} ms",
            sim.world().elapsed_ms()
        ))
    } else if !checks.actors.values().any(|t| t.unloaded) {
        Err("no actor unloaded before its timer: nothing tested".to_owned())
    } else {
        Ok(())
    };
    ending(&sim, failure, last)
}
