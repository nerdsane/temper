//! Known failing on the pinned runtime, so it declares no covers line until the lead rules on it.
//! fact = "a lost-ownership signal"
//!
//! Node 1 holds an actor and has nothing to do. Node 2's clock creeps past its lease and it claims the
//! actor. Node 1 stays up and serving. Whoever runs node 1 hears only what the release runtime tells it:
//! a handed-off actor, a stop, or a held reply failing. Time passes, and it must hear something.
use super::scripted::{ACTOR, held_by_node_1, node_2_creeps_past_node_1};
use crate::Ending;
use crate::sample::{Sample, request};
use crate::workload::ending;
use temper_sim::{Event, Failure, Scenario, Sim, Step, World};

/// Long enough for several renewals, and for a look at the owner record if a node makes one.
const WATCHED_MS: u64 = 60_000;

#[derive(Default)]
struct Watch {
    replacement_answered: bool,
    signal: bool,
}
impl Scenario for Watch {
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Answered { body, .. } if body.starts_with(b"add 2") => self.replacement_answered = true,
            Event::HandedOff { node: 1, .. } | Event::Stopped { node: 1, .. } => self.signal = true,
            _ => {}
        }
        Ok(())
    }
}

fn scripted(seed: u64, checks: &mut Watch) -> Result<Sim<Sample>, Failure> {
    let mut sim = held_by_node_1(seed, checks)?;
    node_2_creeps_past_node_1(&mut sim, |_| true, checks)?;
    sim.send(2, ACTOR, &request("add", 2), checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    sim.apply(Step::ClockAhead(2, 0), checks)?;
    sim.pass(WATCHED_MS, &[1, 2, 3], checks)?;
    Ok(sim)
}

pub fn run(seed: u64) -> Ending {
    let mut checks = Watch::default();
    let sim = match scripted(seed, &mut checks) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let last = if !checks.replacement_answered {
        Err("the new holder never answered: nothing tested".to_owned())
    } else if !checks.signal {
        Err("a holder replaced while idle heard nothing it could act on".to_owned())
    } else {
        Ok(())
    };
    ending(&sim, None, last)
}
