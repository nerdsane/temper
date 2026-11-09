//! covers = ["S-LOG-06"]
//! route = "dst"
//! fact = "all or nothing, in the actor's local transaction, a due timer's run included"
//!
//! The seam runs one request or one due timer in one transaction. A timer's first runs write a row, set a
//! timer, send a message and fail. On every transition, inside each node, none of that shows, and none of
//! those messages arrives, under the seed's condition. The run after them succeeds, so they did run.
use super::kit::{Condition, Load, run_through, start, verdict};
use super::timer_runs::{FAILED_RUN_ROWS, FAILED_RUN_TIMER_ROWS, RUN_ROWS, TimerRuns, arm, failed_run_target};
use crate::Ending;
use crate::sample::request_id;
use temper_sim::{Event, NodeView, Request, Scenario, Schedule, World};

const ACTOR: &str = "failing-timer";
const TARGET: &str = "failing-timer-target";
const ARM_ID: u64 = 1 << 40;
const DUE_MS: u64 = 500;
const FAILING_RUNS: u32 = 2;

struct Watch {
    load: Load,
    waiting: bool,
    armed: bool,
    ran: bool,
}
impl Scenario for Watch {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        if self.armed || self.waiting {
            return self.load.next(rng);
        }
        self.waiting = true;
        Some(Request {
            actor: ACTOR.to_owned(),
            body: arm(ARM_ID, DUE_MS, FAILING_RUNS, TARGET),
        })
    }
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Started { actor, .. } if *actor == failed_run_target(TARGET) => {
                return Err("a message sent by a timer's failed run reached its actor".to_owned());
            }
            // A fault can send a request to an actor it is restoring, so the answer says which heard it.
            Event::Answered { actor, body, .. } if request_id(body) == Some(ARM_ID) => {
                self.waiting = false;
                self.armed |= actor == ACTOR;
            }
            Event::NotAnswered { body, .. } if request_id(body) == Some(ARM_ID) => {
                self.waiting = false;
            }
            _ => {}
        }
        Ok(())
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        let id = node.id();
        if node.rows(ACTOR, FAILED_RUN_ROWS)?.is_some_and(|rows| !rows.is_empty()) {
            return Err(format!("{ACTOR} on node {id} holds what a timer's failed run wrote"));
        }
        if node
            .rows(ACTOR, FAILED_RUN_TIMER_ROWS)?
            .is_some_and(|rows| !rows.is_empty())
        {
            return Err(format!("{ACTOR} on node {id} ran a timer a failed run set"));
        }
        self.ran |= node.rows(ACTOR, RUN_ROWS)?.is_some_and(|rows| !rows.is_empty());
        Ok(())
    }
    fn done(&self, _: &World<'_>) -> bool {
        self.armed && self.ran
    }
}

pub fn run(seed: u64) -> Ending {
    let condition = Condition::of_seed(seed);
    let mut checks = Watch {
        load: Load::new(condition),
        waiting: false,
        armed: false,
        ran: false,
    };
    let mut sim = start::<TimerRuns>(seed, condition, condition.options(120_000));
    let failure = run_through(&mut sim, condition, &mut checks).err();
    let fact = if !checks.armed {
        Err("the timer's setting was never answered: nothing tested".to_owned())
    } else if !checks.ran {
        Err("the timer's failed runs never led to one that succeeded: nothing tested".to_owned())
    } else {
        Ok(())
    };
    verdict(&sim, condition, failure, fact)
}
