//! covers = ["S-LOG-06"]
//! route = "dst"
//! fact = "all or nothing"
//!
//! A request writes two rows, or fails after writing them, setting a timer and sending a message. On
//! every transition, inside each node, a committed state holds both rows of a write or neither, and
//! nothing of a failed run, under the seed's condition.
use super::kit::{Condition, run_through, start, verdict};
use crate::Ending;
use crate::sample::{DOOMED_ACTOR, DOOMED_TIMER, Sample, ids, request_id};
use crate::workload::Writes;
use std::collections::BTreeSet;
use temper_sim::{Event, NodeView, Request, Scenario, Schedule, World};

struct AllOrNothing {
    writes: Writes,
    failed: BTreeSet<u64>,
    failures_heard: u64,
    answered: u64,
}
impl Scenario for AllOrNothing {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.writes.next(rng)
    }
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Started { actor, .. } if actor == DOOMED_ACTOR => {
                return Err("a message sent by a failed run reached its actor".to_owned());
            }
            Event::Answered { body, .. } if body.starts_with(b"add") => self.answered += 1,
            Event::NotAnswered { body, may_have_run, .. } if body.starts_with(b"fail") => {
                self.failed.extend(request_id(body));
                self.failures_heard += u64::from(!*may_have_run);
            }
            _ => {}
        }
        Ok(())
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        for actor in node.actors() {
            let (Some(rows), Some(pairs)) = (node.rows(&actor, b"row/")?, node.rows(&actor, b"pair/")?) else {
                continue;
            };
            let (rows, pairs) = (ids(&rows), ids(&pairs));
            if rows != pairs {
                return Err(format!(
                    "{actor} on node {} holds rows {rows:?} and pairs {pairs:?}",
                    node.id()
                ));
            }
            if let Some(id) = rows.iter().find(|id| self.failed.contains(id)) {
                return Err(format!("{actor} on node {} holds the failed write {id}", node.id()));
            }
            let fired = node.rows(&actor, format!("fired/{DOOMED_TIMER}").as_bytes())?;
            if fired.is_some_and(|rows| !rows.is_empty()) {
                return Err(format!("{actor} on node {} ran a timer set by a failed run", node.id()));
            }
        }
        Ok(())
    }
    fn done(&self, _: &World<'_>) -> bool {
        self.failures_heard > 0 && self.answered > 0
    }
}

pub fn run(seed: u64) -> Ending {
    let condition = Condition::of_seed(seed);
    let mut checks = AllOrNothing {
        writes: Writes::of(&["add", "add", "fail"]),
        failed: BTreeSet::new(),
        failures_heard: 0,
        answered: 0,
    };
    let mut sim = start::<Sample>(seed, condition, condition.options(8_000));
    let failure = run_through(&mut sim, condition, &mut checks).err();
    let fact = if checks.failures_heard == 0 || checks.answered == 0 {
        Err(format!(
            "{} failures heard and {} writes answered: nothing tested",
            checks.failures_heard, checks.answered
        ))
    } else {
        Ok(())
    };
    verdict(&sim, condition, failure, fact)
}
