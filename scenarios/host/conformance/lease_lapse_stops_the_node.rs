//! covers = ["S-LOG-06", "C-09"]
//! route = "dst"
//! fact = "lease state and its revocation"
//!
//! Node 1 stalls past its lease and wakes. At its first look at its timers it stops, says so to whoever
//! runs it, and answers nothing after that.
use super::scripted::{ACTOR, held_by_node_1, node_1_stalls};
use crate::Ending;
use crate::sample::{Sample, request};
use crate::workload::ending;
use temper_sim::{Event, Failure, Scenario, Sim, Step, World};

#[derive(Default)]
struct Watch {
    stopped: Option<String>,
    answered_after: bool,
    told_of_after: bool,
}
impl Scenario for Watch {
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Stopped { node: 1, reason } => self.stopped = Some(reason.clone()),
            Event::Answered { body, .. } if body.starts_with(b"add 2") => self.answered_after = true,
            Event::NotAnswered { body, .. } if body.starts_with(b"add 2") => self.told_of_after = true,
            _ => {}
        }
        Ok(())
    }
}

fn scripted(seed: u64, checks: &mut Watch) -> Result<Sim<Sample>, Failure> {
    let mut sim = held_by_node_1(seed, checks)?;
    node_1_stalls(&mut sim, checks)?;
    sim.apply(Step::Resume(1), checks)?;
    sim.apply(Step::Timer(1), checks)?;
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
    let last = if checks.stopped.is_none() {
        Err("a node whose lease ran out never said it stopped".to_owned())
    } else if checks.answered_after {
        Err("a node that stopped answered a write".to_owned())
    } else if !checks.told_of_after {
        Err("the caller of a stopped node heard nothing".to_owned())
    } else {
        Ok(())
    };
    ending(&sim, None, last)
}
