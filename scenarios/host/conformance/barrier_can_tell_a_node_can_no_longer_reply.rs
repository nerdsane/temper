//! Known failing on the pinned runtime, so it declares no covers line until the lead rules on it.
//! fact = "For one app, a way to tell that every node has adopted a change or can no longer reply for that app's actors"
//!
//! The pinned runtime offers no such signal of its own. The nearest thing a barrier could read is a
//! node's lease, so this asks whether a node whose lease has run out on every other clock has stopped
//! replying. Node 1 stalls past its lease with no one claiming its actor, and wakes.
//!
//! Which comes first decides it. If node 1 looks at its timers first, it stops, and a request gets no
//! answer from it. That part must hold, or this says nothing about the rest. If a message comes first,
//! node 1 runs it and answers, because its ownership check still passes. The release loop looks at its
//! timers every 50 ms while busy, so that window is narrow, but it is there.
use super::scripted::{ACTOR, held_by_node_1, node_1_stalls};
use crate::Ending;
use crate::sample::{Sample, request};
use crate::workload::{ending, folded};
use temper_sim::{Event, Failure, Scenario, Sim, Step, World};

#[derive(Default)]
struct Watch {
    first_answered: bool,
    answered_after_the_lease: bool,
    stopped: bool,
}
impl Scenario for Watch {
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Answered { body, .. } => {
                self.first_answered |= body.starts_with(b"add 1");
                self.answered_after_the_lease |= body.starts_with(b"add 2");
            }
            Event::Stopped { node: 1, .. } => self.stopped = true,
            _ => {}
        }
        Ok(())
    }
}

/// Node 1 wakes and looks at its timers before anything else.
fn timers_first(seed: u64, checks: &mut Watch) -> Result<Sim<Sample>, Failure> {
    let mut sim = held_by_node_1(seed, checks)?;
    node_1_stalls(&mut sim, checks)?;
    sim.apply(Step::Resume(1), checks)?;
    sim.apply(Step::Timer(1), checks)?;
    sim.send(1, ACTOR, &request("add", 2), checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    Ok(sim)
}

/// Node 1 wakes and runs a message before it looks at its timers.
fn message_first(seed: u64, checks: &mut Watch) -> Result<Sim<Sample>, Failure> {
    let mut sim = held_by_node_1(seed, checks)?;
    node_1_stalls(&mut sim, checks)?;
    sim.apply(Step::Resume(1), checks)?;
    sim.send(1, ACTOR, &request("add", 2), checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    Ok(sim)
}

pub fn run(seed: u64) -> Ending {
    let mut checks = Watch::default();
    let sim = match timers_first(seed, &mut checks) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let first = sim.trace_hash();
    if !checks.first_answered || !checks.stopped || checks.answered_after_the_lease {
        return Ending::failed(
            first,
            format!(
                "with its timers first: answered before {}, stopped {}, answered after its lease {}",
                checks.first_answered, checks.stopped, checks.answered_after_the_lease
            ),
        );
    }
    drop(sim);
    let mut checks = Watch::default();
    let sim = match message_first(seed, &mut checks) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let last = if !checks.first_answered {
        Err("the first write was never answered: nothing tested".to_owned())
    } else if checks.answered_after_the_lease {
        Err("node 1 ran a message before its timers and answered after its lease had run out on every other clock, so a lease alone cannot tell a barrier it stopped".to_owned())
    } else {
        Ok(())
    };
    let mut end = ending(&sim, None, last);
    end.trace = folded(&[first, end.trace]);
    end
}
