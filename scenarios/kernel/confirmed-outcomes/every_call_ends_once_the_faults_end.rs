//! covers = ["S-COMMIT-02"]
//! route = "dst"
//!
//! No caller waits for ever. A sender goes on only on a refusal, and a frame's copy answers nothing of its own, so a
//! sender's new try at a node that read an earlier one has to be read as a new frame, and each boot's frames as that
//! boot's, or its sender waits on an answer that will never come. So a workload runs under the seed's faults, duplicated
//! frames among them, each answer held to [`Truth`]'s rules. Once the faults have ended every call it made has been
//! heard of, by an answer or by an error, and a read asked of each order from each node is answered.
use super::truth::{Hears, ORDERS, Run, Truth, read};
use crate::Ending;
use crate::workload::folded;
use std::collections::BTreeSet;
use temper_sim::{Event, NodeView, Options, Request, Scenario, Schedule, World};

/// A few runs, so that one seed's quiet does not leave a try unmet.
const RUNS: u64 = 3;
const STEPS: usize = 2_500;

/// [`Truth`], and the calls no one has been told the end of.
#[derive(Debug)]
struct Waiting {
    truth: Truth,
    calls_out: BTreeSet<Vec<u8>>,
}
impl Hears for Waiting {
    fn calls(&mut self) -> &mut Vec<Event> {
        self.truth.calls()
    }
}
impl Scenario for Waiting {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        let request = self.truth.next_request(rng)?;
        self.calls_out.insert(request.body.clone());
        Some(request)
    }
    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        if let Event::Answered { body, .. } | Event::NotAnswered { body, .. } = event {
            self.calls_out.remove(body);
        }
        self.truth.heard(event, world)
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        self.truth.in_node(node)
    }
}

fn one_run(seed: u64) -> Ending {
    let options = Options {
        steps: STEPS,
        ..Options::default()
    };
    let checks = Waiting {
        truth: Truth::working(),
        calls_out: BTreeSet::new(),
    };
    let mut run = match Run::start(seed, options, checks) {
        Ok(run) => run,
        Err(failure) => return Ending::failed(failure.trace, format!("it did not boot: {}", failure.message)),
    };
    let went = run
        .sim
        .run(&mut run.checks)
        .and_then(|()| run.sim.quiet(&mut run.checks));
    if let Err(failure) = went {
        let message = format!("transition {}: {}", failure.transition, failure.message);
        return Ending::failed(run.sim.trace_hash(), message);
    }
    let left = run.checks.calls_out.len();
    if left > 0 {
        let message = format!("the faults have ended and {left} calls have heard nothing");
        return Ending::failed(run.sim.trace_hash(), message);
    }
    for order in ORDERS {
        for from in run.up() {
            if let Err(failure) = run.ask(from, order, &read(order)) {
                let message = format!("transition {}: {}", failure.transition, failure.message);
                return Ending::failed(run.sim.trace_hash(), message);
            }
        }
    }
    Ending::passed(run.sim.trace_hash())
}

pub fn run(seed: u64) -> Ending {
    let mut hashes = vec![];
    for one in seed..seed.saturating_add(RUNS) {
        let ending = one_run(one);
        hashes.push(ending.trace);
        if let Some(message) = ending.failed {
            return Ending::failed(folded(&hashes), format!("seed {one}: {message}"));
        }
    }
    Ending::passed(folded(&hashes))
}
