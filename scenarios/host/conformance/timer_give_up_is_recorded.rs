//! covers = ["S-LOG-06", "C-09"]
//! route = "dst"
//! fact = "a timer's give-up is recorded"
//!
//! A timer fails every run until its retries run out. Once it has given up, a machine reading its own
//! rows must be able to find that it did. The machine wrote nothing of its own here, so a row that names
//! the timer, by its key or its value and under any prefix, is the record. The request that sets the timer goes
//! again if it is not answered: a node's read of the owner record can outlast its deadline with no fault at all,
//! and a caller that asked for no wait then hears that no handler ran.
use crate::Ending;
use crate::sample::Sample;
use crate::workload::{ending, run_seed};
use temper_sim::{Event, NodeView, Options, Request, Scenario, Schedule, World};

const ACTOR: &str = "g";
/// A name no other row could hold by chance.
const TIMER: &str = "timer-that-gives-up";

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
            body: format!("timer {TIMER} 1000 1 99").into_bytes(),
        })
    }
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        self.answered |= matches!(event, Event::Answered { .. });
        if matches!(event, Event::NotAnswered { .. }) {
            self.asked = false;
        }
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
                let names_it = |bytes: &[u8]| String::from_utf8_lossy(bytes).contains(TIMER);
                self.recorded = rows.iter().any(|(key, value)| names_it(key) || names_it(value));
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
