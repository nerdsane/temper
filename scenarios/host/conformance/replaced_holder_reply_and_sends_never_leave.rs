//! covers = ["C-09"]
//! route = "dst"
//! fact = "After a takeover an old handler may still run, but its replies and unconfirmed sends never leave"
//!
//! Node 1 stalls with a handler open, and another node takes the actor over. The old handler wakes and
//! finishes. Its caller must hear that it may have run, and its message must never reach its target.
use super::scripted::{ACTOR, held_by_node_1, node_1_stalls, not_on};
use crate::Ending;
use crate::sample::{Sample, request};
use crate::workload::ending;
use temper_sim::{Event, Failure, Scenario, Sim, Step, World};

const TARGET: &str = "target";

#[derive(Default)]
struct Watch {
    answered: bool,
    told_unknown: bool,
    replacement_answered: bool,
}
impl Scenario for Watch {
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Started { actor, .. } if actor == TARGET => {
                return Err("a message from a replaced holder's handler reached its target".to_owned());
            }
            Event::Answered { body, .. } if body.starts_with(b"relay") => self.answered = true,
            Event::Answered { body, .. } if body.starts_with(b"add 3") => self.replacement_answered = true,
            Event::NotAnswered { body, may_have_run, .. } if body.starts_with(b"relay") => {
                self.told_unknown = *may_have_run;
            }
            _ => {}
        }
        Ok(())
    }
}

fn scripted(seed: u64, checks: &mut Watch) -> Result<Sim<Sample>, Failure> {
    let mut sim = held_by_node_1(seed, checks)?;
    sim.send(1, ACTOR, format!("relay 2 {TARGET}").as_bytes(), checks)?;
    let open = |world: &World<'_>| world.nodes().iter().any(|n| n.run_open(ACTOR));
    sim.drive(checks, |_| true, open)?;
    node_1_stalls(&mut sim, checks)?;
    sim.send(2, ACTOR, &request("add", 3), checks)?;
    sim.drive(checks, not_on(1), |_| false)?;
    sim.apply(Step::Resume(1), checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    Ok(sim)
}

pub fn run(seed: u64) -> Ending {
    let mut checks = Watch::default();
    let sim = match scripted(seed, &mut checks) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let last = if checks.answered {
        Err("a replaced holder's reply reached its caller".to_owned())
    } else if !checks.replacement_answered {
        Err("the new holder never answered: nothing tested".to_owned())
    } else if !checks.told_unknown {
        Err("the old handler's caller never heard that it may have run".to_owned())
    } else {
        Ok(())
    };
    ending(&sim, None, last)
}
