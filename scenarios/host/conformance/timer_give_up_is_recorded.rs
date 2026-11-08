//! Known failing on the pinned runtime, so it declares no covers line until the lead rules on it.
//! fact = "a timer's give-up is recorded"
//!
//! A timer fails every run until its retries run out. Once it has given up, a machine reading its own
//! rows must be able to find that it did.
use crate::Ending;
use crate::sample::Sample;
use crate::workload::{ending, run_seed};
use temper_sim::{Event, NodeView, Options, Request, Scenario, Schedule, World};

const ACTOR: &str = "g";

#[derive(Default)]
struct GiveUp {
    asked: bool,
    answered: bool,
    seen_set: bool,
    gave_up: bool,
    recorded: bool,
}
impl Scenario for GiveUp {
    fn next_request(&mut self, _: &mut Schedule) -> Option<Request> {
        if std::mem::replace(&mut self.asked, true) {
            return None;
        }
        Some(Request {
            actor: ACTOR.to_owned(),
            body: b"timer t 1000 1 99".to_vec(),
        })
    }
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        self.answered |= matches!(event, Event::Answered { .. });
        Ok(())
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        if !node.actors().iter().any(|a| a == ACTOR) || node.run_open(ACTOR) {
            return Ok(());
        }
        if node.earliest_timer_ms(ACTOR).is_some() {
            self.seen_set = true;
        } else if self.seen_set {
            self.gave_up = true;
            if let Some(rows) = node.rows(ACTOR, b"")? {
                self.recorded = rows.iter().any(|(key, _)| String::from_utf8_lossy(key).contains('t'));
            }
        }
        Ok(())
    }
    fn done(&self, _: &World<'_>) -> bool {
        self.gave_up
    }
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        faults: vec![],
        steps: 40_000,
        ..Options::default()
    };
    let mut checks = GiveUp::default();
    let (sim, failure) = run_seed::<Sample>(seed, options, &mut checks);
    let last = if !checks.gave_up {
        Err("the timer never gave up: nothing tested".to_owned())
    } else if !checks.recorded {
        Err("a timer gave up and its actor holds no record of it".to_owned())
    } else {
        Ok(())
    };
    ending(&sim, failure, last)
}
