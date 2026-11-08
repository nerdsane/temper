//! covers = ["C-09"]
//! route = "dst"
//! fact = "one handler at a time per actor"
//!
//! On every transition, no two nodes have a run open on one actor.
use crate::Ending;
use crate::sample::Sample;
use crate::workload::{Writes, ending, run_seed};
use std::collections::BTreeMap;
use temper_sim::{Event, Options, Request, Scenario, Schedule, World};

struct OneAtATime {
    writes: Writes,
    started: u64,
}
impl Scenario for OneAtATime {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.writes.next(rng)
    }
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        if matches!(event, Event::Started { .. }) {
            self.started += 1;
        }
        Ok(())
    }
    fn across_nodes(&mut self, world: &World<'_>) -> Result<(), String> {
        let mut open = BTreeMap::<String, (u64, bool)>::new();
        for node in world.nodes() {
            for actor in node.actors() {
                if !node.run_open(&actor) {
                    continue;
                }
                if let Some((other, paused)) = open.insert(actor.clone(), (node.id(), node.paused())) {
                    return Err(format!(
                        "{actor} has a run open on nodes {other} (stalled: {paused}) and {} (stalled: {})",
                        node.id(),
                        node.paused()
                    ));
                }
            }
        }
        Ok(())
    }
}

pub fn run(seed: u64) -> Ending {
    let mut checks = OneAtATime {
        writes: Writes::new(),
        started: 0,
    };
    let (sim, failure) = run_seed::<Sample>(seed, Options::default(), &mut checks);
    let last = if checks.started == 0 {
        Err("no handler started".to_owned())
    } else {
        Ok(())
    };
    ending(&sim, failure, last)
}
