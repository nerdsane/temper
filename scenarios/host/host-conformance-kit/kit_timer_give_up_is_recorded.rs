//! covers = ["S-LOG-06"]
//! route = "dst"
//! fact = "a give-up is recorded"
//!
//! A timer fails every run until its retries are spent. A record naming it must be there for its
//! holder to read, and still there after the holder dies and a later one restores. A runtime that
//! deletes the timer and records nothing fails here.
use super::kit::{Condition, Load, is_up, run_through, run_until, start, verdict};
use crate::Ending;
use crate::sample::{Sample, request};
use temper_sim::{Event, Failure, NodeView, Request, Scenario, Schedule, Sim, Step, World};

const ACTOR: &str = "giving-up";
const TIMER: &str = "t";
/// One retry, and a first failure count no run reaches.
const SET: &[u8] = b"timer t 1000 1 99";

struct GiveUp {
    load: Load,
    /// What this scenario asked and has not heard the end of. A fault can send it to another actor.
    waiting: Option<Vec<u8>>,
    set: bool,
    /// The actor's timer was there, and then was not.
    timer_seen: bool,
    timer_gone: bool,
    /// The epoch that first held a record, and where.
    recorded: Option<(u64, u64)>,
    survived_restore: bool,
    next_read: u64,
}
impl Scenario for GiveUp {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        if self.waiting.is_some() {
            return self.load.next(rng);
        }
        let body = if !self.set {
            SET.to_vec()
        } else if self.recorded.is_some() {
            self.next_read += 1;
            request("read", self.next_read)
        } else {
            return self.load.next(rng);
        };
        self.waiting = Some(body.clone());
        Some(Request {
            actor: ACTOR.to_owned(),
            body,
        })
    }
    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        match event {
            Event::Answered { actor, body, .. } if self.waiting.as_ref() == Some(body) => {
                self.waiting = None;
                self.set |= actor == ACTOR && body == SET;
            }
            Event::NotAnswered { body, .. } if self.waiting.as_ref() == Some(body) => self.waiting = None,
            Event::Restored { node, actor, epoch, .. } if actor == ACTOR => {
                let Some((_, first)) = self.recorded.filter(|(_, first)| first < epoch) else {
                    return Ok(());
                };
                let Some(view) = world.nodes().into_iter().find(|n| n.id() == *node) else {
                    return Ok(());
                };
                if !view.timer_give_ups(ACTOR)?.iter().any(|up| up.timer == TIMER) {
                    return Err(format!(
                        "the record of a give-up, held at epoch {first}, is gone from the restore at epoch {epoch}"
                    ));
                }
                self.survived_restore = true;
            }
            _ => {}
        }
        Ok(())
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        if !node.actors().iter().any(|actor| actor == ACTOR) || node.run_open(ACTOR) {
            return Ok(());
        }
        if node.earliest_timer_ms(ACTOR).is_some() {
            self.timer_seen = true;
        } else if self.timer_seen {
            self.timer_gone = true;
        }
        Ok(())
    }
    fn across_nodes(&mut self, world: &World<'_>) -> Result<(), String> {
        self.load.look(world);
        for node in world.nodes() {
            if self.recorded.is_none() && node.timer_give_ups(ACTOR)?.iter().any(|up| up.timer == TIMER) {
                let epoch = world.owner_epoch(ACTOR).unwrap_or(0);
                self.recorded = Some((node.id(), epoch));
            }
        }
        Ok(())
    }
    fn done(&self, _: &World<'_>) -> bool {
        self.recorded.is_some()
    }
}

fn script(sim: &mut Sim<Sample>, condition: Condition, checks: &mut GiveUp) -> Result<(), Failure> {
    run_through(sim, condition, checks)?;
    let Some((holder, _)) = checks.recorded else {
        return Ok(());
    };
    if is_up(&sim.world(), holder) {
        sim.apply(Step::Crash(holder), checks)?;
    }
    run_until(sim, checks, |checks, _| checks.survived_restore).map(|_| ())
}

pub fn run(seed: u64) -> Ending {
    let condition = Condition::of_seed(seed);
    let mut checks = GiveUp {
        load: Load::new(condition),
        waiting: None,
        set: false,
        timer_seen: false,
        timer_gone: false,
        recorded: None,
        survived_restore: false,
        next_read: 0,
    };
    let mut sim = start::<Sample>(seed, condition, condition.options(40_000));
    let failure = script(&mut sim, condition, &mut checks).err();
    let fact = if checks.recorded.is_none() && checks.timer_gone {
        Err("a timer out of retries is gone, and no record of it can be read".to_owned())
    } else if checks.recorded.is_none() {
        Err("the timer never gave up: nothing tested".to_owned())
    } else if !checks.survived_restore {
        Err("no restore came after the record of a give-up: nothing tested".to_owned())
    } else {
        Ok(())
    };
    verdict(&sim, condition, failure, fact)
}
