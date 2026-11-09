//! covers = ["S-LOG-06"]
//! route = "dst"
//! fact = "a lost node's actors with pending work, idle ones included, are taken over with nothing else asking"
//!
//! Node 1 holds an actor with a timer due, kept loaded by reads, and another whose timer is due long
//! after it has unloaded. Node 1 dies for good. From then on nothing asks for anything, and another
//! node must run both timers.
use super::kit::{Condition, is_up, run_until, settle, start, up_nodes, verdict};
use crate::Ending;
use crate::sample::{Sample, request};
use crate::workload::Writes;
use std::collections::{BTreeMap, BTreeSet};
use temper_sim::{Event, Failure, NodeView, Options, Request, Scenario, Schedule, Sim, Step, World};

const LOST_NODE: u64 = 1;
const LOADED: &str = "pending-loaded";
const IDLE: &str = "pending-idle";
const ACTORS: [&str; 2] = [LOADED, IDLE];
/// Due long after any condition has bitten.
const SET: &[u8] = b"timer t 900000 8 0";
const IDLE_MS: u64 = 5_000;

struct TakenOver {
    /// Other work, so that faults find commits to land on, and reads that keep one actor loaded.
    load: Option<Writes>,
    next_read: u64,
    answered: BTreeSet<String>,
    ended: BTreeSet<String>,
    fired_on: BTreeMap<String, u64>,
}
impl Scenario for TakenOver {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        let load = self.load.as_mut()?;
        if rng.choose(3) == 0 {
            self.next_read += 1;
            return Some(Request {
                actor: LOADED.to_owned(),
                body: request("read", self.next_read),
            });
        }
        load.next(rng)
    }
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Answered { actor, body, .. } if body == SET => {
                self.answered.insert(actor.clone());
                self.ended.insert(actor.clone());
            }
            Event::NotAnswered { actor, body, .. } if body == SET => {
                self.ended.insert(actor.clone());
            }
            _ => {}
        }
        Ok(())
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        for actor in ACTORS {
            if node.rows(actor, b"fired/t")?.is_some_and(|rows| !rows.is_empty()) {
                self.fired_on.entry(actor.to_owned()).or_insert(node.id());
            }
        }
        Ok(())
    }
}

fn script(sim: &mut Sim<Sample>, condition: Condition, checks: &mut TakenOver) -> Result<(), Failure> {
    let up = up_nodes(&sim.world());
    for actor in ACTORS {
        sim.send(LOST_NODE, actor, SET, checks)?;
        settle(sim, &up, checks, |checks| checks.ended.contains(actor))?;
    }
    checks.load = Some(Writes::new());
    run_until(sim, checks, |_, world| {
        let idle = world.nodes().iter().all(|n| !n.actors().iter().any(|a| a == IDLE));
        idle && condition.met(world).is_ok()
    })?;
    checks.load = None;
    if is_up(&sim.world(), LOST_NODE) {
        sim.apply(Step::Crash(LOST_NODE), checks)?;
    }
    run_until(sim, checks, |checks, _| checks.fired_on.len() == ACTORS.len()).map(|_| ())
}

pub fn run(seed: u64) -> Ending {
    let condition = Condition::of_seed(seed);
    let options = Options {
        stay_dead: vec![LOST_NODE],
        idle_ms: IDLE_MS,
        ..condition.options(40_000)
    };
    let mut checks = TakenOver {
        load: None,
        next_read: 0,
        answered: BTreeSet::new(),
        ended: BTreeSet::new(),
        fired_on: BTreeMap::new(),
    };
    let mut sim = start::<Sample>(seed, condition, options);
    let failure = script(&mut sim, condition, &mut checks).err();
    let never: Vec<&str> = ACTORS
        .into_iter()
        .filter(|actor| !checks.fired_on.contains_key(*actor))
        .collect();
    let on_the_dead_node = checks.fired_on.iter().find(|(_, node)| **node == LOST_NODE);
    let fact = if checks.answered.is_empty() {
        Err("no timer's setting was answered: nothing tested".to_owned())
    } else if !never.is_empty() {
        Err(format!(
            "node {LOST_NODE} died and in {} ms nothing took over {never:?}",
            sim.world().elapsed_ms()
        ))
    } else if let Some((actor, _)) = on_the_dead_node {
        Err(format!("{actor}'s timer ran on the node that died"))
    } else {
        Ok(())
    };
    verdict(&sim, condition, failure, fact)
}
