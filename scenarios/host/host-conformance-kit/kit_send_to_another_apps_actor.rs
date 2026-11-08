//! covers = ["S-LOG-06"]
//! route = "dst"
//! fact = "a send to another app's actor"
//!
//! An actor of one app sends through the transaction to an actor of another. The message leaves only
//! with a commit: a run its caller heard never ran has sent nothing. One that did leave must reach
//! the other app's actor and commit there. Sends may be lost, so not every one has to arrive.
use super::kit::{Condition, run_through, start, verdict};
use crate::Ending;
use crate::sample::{Sample, ids, request_id};
use std::collections::BTreeSet;
use temper_sim::{Event, NodeView, Request, Scenario, Schedule, World};

const SENDER: &str = "app-one/outbox";
const RECEIVER: &str = "app-two/inbox";
/// Far above any caller's number, since a message a handler sends is known by the ID the machine gave
/// it, among the numbers the simulator gives its callers.
const FIRST_WRITE: u64 = 1 << 40;

#[derive(Default)]
struct Watch {
    next: u64,
    /// The writes that may have sent nothing because they never ran.
    never_ran: BTreeSet<u64>,
    answered: BTreeSet<u64>,
    /// What reached the other app's actor.
    arrived: BTreeSet<u64>,
    committed_there: BTreeSet<u64>,
}
impl Scenario for Watch {
    fn next_request(&mut self, _: &mut Schedule) -> Option<Request> {
        self.next += 1;
        Some(Request {
            actor: SENDER.to_owned(),
            body: format!("relay {} {RECEIVER}", FIRST_WRITE + self.next).into_bytes(),
        })
    }
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Started { actor, body, .. } if actor == RECEIVER => {
                let Some(id) = request_id(body) else {
                    return Ok(());
                };
                if self.never_ran.contains(&id) {
                    return Err(format!(
                        "write {id}'s caller heard it never ran, and its message arrived"
                    ));
                }
                self.arrived.insert(id);
            }
            Event::Answered { actor, body, .. } if actor == SENDER => self.answered.extend(request_id(body)),
            Event::NotAnswered {
                actor,
                body,
                may_have_run,
                ..
            } if actor == SENDER && !*may_have_run => {
                let Some(id) = request_id(body) else {
                    return Ok(());
                };
                if self.arrived.contains(&id) {
                    return Err(format!(
                        "write {id}'s message arrived, and its caller heard it never ran"
                    ));
                }
                self.never_ran.insert(id);
            }
            _ => {}
        }
        Ok(())
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        if let Some(rows) = node.rows(RECEIVER, b"row/")? {
            self.committed_there.extend(ids(&rows));
        }
        Ok(())
    }
    fn done(&self, _: &World<'_>) -> bool {
        self.committed_there.iter().any(|id| self.answered.contains(id))
    }
}

pub fn run(seed: u64) -> Ending {
    let condition = Condition::of_seed(seed);
    let mut checks = Watch::default();
    let mut sim = start::<Sample>(seed, condition, condition.options(8_000));
    let failure = run_through(&mut sim, condition, &mut checks).err();
    let fact = if checks.answered.is_empty() {
        Err("no write that sends was answered: nothing tested".to_owned())
    } else if !checks.committed_there.iter().any(|id| checks.answered.contains(id)) {
        Err(format!(
            "{} sends were answered, and none committed on the other app's actor",
            checks.answered.len()
        ))
    } else {
        Ok(())
    };
    verdict(&sim, condition, failure, fact)
}
