//! covers = ["S-LOG-06"]
//! route = "dst"
//! fact = "one handler at a time per actor on a node"
//!
//! Writes pile up on one actor. On every transition, no node starts a handler for it while one it started
//! is still open. A crash ends what a node had open, and a replaced holder's handler may still run on its
//! own node, so the rule is per node.
use super::kit::{Condition, run_through, start, verdict};
use crate::Ending;
use crate::sample::Sample;
use crate::workload::Writes;
use std::collections::BTreeSet;
use temper_sim::{Event, NodeView, Request, Scenario, Schedule, World};

const ACTOR: &str = "one-at-a-time";
const HANDLERS_WANTED: u64 = 32;

struct Handlers {
    writes: Writes,
    started: u64,
    /// The nodes with a handler of the actor open.
    open: BTreeSet<u64>,
}
impl Scenario for Handlers {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.writes.next(rng)
    }
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Started { node, actor, .. } if actor == ACTOR => {
                if !self.open.insert(*node) {
                    return Err(format!(
                        "node {node} started a handler for {actor} beside one still open"
                    ));
                }
                self.started += 1;
            }
            Event::Finished { node, actor, .. } if actor == ACTOR => {
                self.open.remove(node);
            }
            _ => {}
        }
        Ok(())
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        if !node.run_open(ACTOR) {
            self.open.remove(&node.id());
        }
        Ok(())
    }
    fn across_nodes(&mut self, world: &World<'_>) -> Result<(), String> {
        let up = world.nodes();
        self.open.retain(|node| up.iter().any(|view| view.id() == *node));
        Ok(())
    }
    fn done(&self, _: &World<'_>) -> bool {
        self.started >= HANDLERS_WANTED
    }
}

pub fn run(seed: u64) -> Ending {
    let condition = Condition::of_seed(seed);
    let mut checks = Handlers {
        writes: Writes::on_actor(ACTOR),
        started: 0,
        open: BTreeSet::new(),
    };
    let mut sim = start::<Sample>(seed, condition, condition.options(8_000));
    let failure = run_through(&mut sim, condition, &mut checks).err();
    let fact = if checks.started < HANDLERS_WANTED {
        Err(format!("only {} handlers started: nothing tested", checks.started))
    } else {
        Ok(())
    };
    verdict(&sim, condition, failure, fact)
}
