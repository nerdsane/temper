//! Known failing on the pinned runtime, so it declares no covers line until the lead rules on it.
//! fact = "For one app, a way to tell that every node has adopted a change or can no longer reply for that app's actors"
//!
//! The pinned runtime offers no such signal of its own. The nearest thing a barrier could read is a
//! node's lease, so this asks whether a node whose lease has run out on every other clock has stopped
//! replying. Node 1 stalls past its lease with no one claiming its actor, wakes, and takes a write.
use super::scripted::{ACTOR, held_by_node_1, node_1_stalls};
use crate::Ending;
use crate::sample::{Sample, request};
use crate::workload::ending;
use temper_sim::{Event, Failure, Scenario, Sim, Step, World};

#[derive(Default)]
struct Watch {
    first_answered: bool,
    answered_after_the_lease: bool,
}
impl Scenario for Watch {
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        if let Event::Answered { body, .. } = event {
            self.first_answered |= body.starts_with(b"add 1");
            self.answered_after_the_lease |= body.starts_with(b"add 2");
        }
        Ok(())
    }
}

fn scripted(seed: u64, checks: &mut Watch) -> Result<Sim<Sample>, Failure> {
    let mut sim = held_by_node_1(seed, checks)?;
    node_1_stalls(&mut sim, checks)?;
    sim.apply(Step::Resume(1), checks)?;
    sim.send(1, ACTOR, &request("add", 2), checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    Ok(sim)
}

pub fn run(seed: u64) -> Ending {
    let mut checks = Watch::default();
    let sim = match scripted(seed, &mut checks) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let last = if !checks.first_answered {
        Err("the first write was never answered: nothing tested".to_owned())
    } else if checks.answered_after_the_lease {
        Err("node 1 answered after its lease had run out on every other clock, so a lease cannot tell a barrier it stopped".to_owned())
    } else {
        Ok(())
    };
    ending(&sim, None, last)
}
