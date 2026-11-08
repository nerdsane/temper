//! Known failing on the pinned runtime, so it declares no covers line until the lead rules on it.
//! fact = "a timer is delivered at least once while set, even on an unloaded actor"
//!
//! The plainest case of the fact, with no fault at all. Each node sets a timer on an actor of its own and
//! the actor goes idle until it unloads. The owner records still name those nodes, all of them up. One
//! node's scan finds all three entries, and the wakes go back to that node, as in the release runtime.
//! Every timer must run.
use crate::Ending;
use crate::sample::Sample;
use crate::workload::ending;
use std::collections::BTreeSet;
use temper_sim::{Event, Failure, NodeView, Options, Scenario, Sim, World};

const ACTORS: [(u64, &str); 3] = [(1, "t1"), (2, "t2"), (3, "t3")];
const IDLE_MS: u64 = 5_000;
/// Long past the deadline, through many scans and their backoff.
const WATCHED_MS: u64 = 45 * 60_000;

#[derive(Default)]
struct Watch {
    set: BTreeSet<String>,
    unloaded: BTreeSet<String>,
    fired: BTreeSet<String>,
}
impl Scenario for Watch {
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Answered { actor, .. } => {
                self.set.insert(actor.clone());
            }
            Event::Unloaded { actor, .. } => {
                self.unloaded.insert(actor.clone());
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
}

fn scripted(seed: u64, checks: &mut Watch) -> Result<Sim<Sample>, Failure> {
    let options = Options {
        faults: vec![],
        idle_ms: IDLE_MS,
        ..Options::default()
    };
    let mut sim = Sim::<Sample>::start(seed, options, checks)?;
    for (node, actor) in ACTORS {
        sim.send(node, actor, b"timer t 30000 8 0", checks)?;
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
    let never: Vec<&str> = ACTORS
        .iter()
        .map(|(_, actor)| *actor)
        .filter(|actor| !checks.fired.contains(*actor))
        .collect();
    let last = if checks.set.len() != ACTORS.len() {
        Err(format!(
            "only {:?} had a timer's setting answered: nothing tested",
            checks.set
        ))
    } else if checks.unloaded.is_empty() {
        Err("no actor unloaded before its timer: nothing tested".to_owned())
    } else if !never.is_empty() {
        Err(format!(
            "timers set and answered that never ran: {never:?}, in {} ms, with no fault at all",
            sim.world().elapsed_ms()
        ))
    } else {
        Ok(())
    };
    ending(&sim, None, last)
}
