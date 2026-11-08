//! covers = ["S-LOG-06"]
//! route = "dst"
//! fact = "a timer is delivered at least once while set, even on an unloaded actor"
//!
//! Each actor sets a timer due long after it goes idle and unloads. Nothing else asks for it. Every
//! timer whose setting was answered must run, under the seed's condition.
use super::kit::{Condition, Load, run_through, start, verdict};
use crate::Ending;
use crate::sample::Sample;
use std::collections::BTreeMap;
use temper_sim::{Event, NodeView, Options, Request, Scenario, Schedule, World};

const ACTORS: [&str; 3] = ["t1", "t2", "t3"];
/// A fault can send a request to an actor it is restoring, so the request says which it was for.
fn set(actor: &str) -> Vec<u8> {
    format!("timer {actor} 90000 8 0").into_bytes()
}
fn set_for(body: &[u8]) -> Option<&'static str> {
    ACTORS.into_iter().find(|actor| set(actor) == body)
}
const IDLE_MS: u64 = 5_000;

#[derive(Default)]
struct Timer {
    waiting: bool,
    set: bool,
    unloaded: bool,
    fired: bool,
}

struct Delivered {
    load: Load,
    actors: BTreeMap<String, Timer>,
}
impl Delivered {
    fn of(&mut self, actor: &str) -> &mut Timer {
        self.actors.entry(actor.to_owned()).or_default()
    }
}
impl Scenario for Delivered {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        let actor = ACTORS[rng.choose(ACTORS.len())];
        let timer = self.of(actor);
        if timer.waiting || timer.set {
            return self.load.next(rng);
        }
        timer.waiting = true;
        Some(Request {
            actor: actor.to_owned(),
            body: set(actor),
        })
    }
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Answered { actor, body, .. } => {
                if let Some(asked) = set_for(body) {
                    let timer = self.of(asked);
                    timer.waiting = false;
                    timer.set |= actor == asked;
                }
            }
            Event::NotAnswered { body, .. } => {
                if let Some(asked) = set_for(body) {
                    self.of(asked).waiting = false;
                }
            }
            _ => {}
        }
        Ok(())
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        for actor in ACTORS {
            let fired = node.rows(actor, b"fired/t")?.is_some_and(|rows| !rows.is_empty());
            self.of(actor).fired |= fired;
        }
        Ok(())
    }
    fn across_nodes(&mut self, world: &World<'_>) -> Result<(), String> {
        self.load.look(world);
        for (actor, timer) in &mut self.actors {
            if timer.set && !timer.fired && world.nodes().iter().all(|n| !n.actors().contains(actor)) {
                timer.unloaded = true;
            }
        }
        Ok(())
    }
    fn done(&self, _: &World<'_>) -> bool {
        self.actors.len() == ACTORS.len() && self.actors.values().all(|timer| timer.set && timer.fired)
    }
}

pub fn run(seed: u64) -> Ending {
    let condition = Condition::of_seed(seed);
    let options = Options {
        idle_ms: IDLE_MS,
        ..condition.options(60_000)
    };
    let mut checks = Delivered {
        load: Load::new(condition),
        actors: BTreeMap::new(),
    };
    let mut sim = start::<Sample>(seed, condition, options);
    let failure = run_through(&mut sim, condition, &mut checks).err();
    let of = |wanted: fn(&Timer) -> bool| -> Vec<&String> {
        let actors = checks.actors.iter();
        actors
            .filter(|(_, timer)| wanted(timer))
            .map(|(actor, _)| actor)
            .collect()
    };
    let (set, never) = (of(|timer| timer.set), of(|timer| timer.set && !timer.fired));
    let fact = if set.len() < ACTORS.len() {
        Err(format!("only {set:?} had a timer's setting answered: nothing tested"))
    } else if !never.is_empty() {
        Err(format!(
            "timers set and answered that never ran: {never:?}, in {} ms",
            sim.world().elapsed_ms()
        ))
    } else if !checks.actors.values().any(|timer| timer.unloaded) {
        Err("no actor unloaded before its timer: nothing tested".to_owned())
    } else {
        Ok(())
    };
    verdict(&sim, condition, failure, fact)
}
