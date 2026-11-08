//! covers = ["S-LOG-06", "C-09"]
//! route = "dst"
//! fact = "placement"
//!
//! An actor has one place: the node that first claims it. A message from any other node crosses the
//! network, runs on that node, and starts nothing elsewhere.
use super::scripted::{ACTOR, held_by_node_1};
use crate::Ending;
use crate::sample::{Sample, request};
use crate::workload::ending;
use std::collections::BTreeSet;
use temper_sim::{Event, Failure, Scenario, Sim, World};

#[derive(Default)]
struct Watch {
    ran_on: BTreeSet<u64>,
    answered: u64,
    crossed: bool,
}
impl Scenario for Watch {
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Started { node, .. } => {
                self.ran_on.insert(*node);
            }
            Event::Answered { .. } => self.answered += 1,
            Event::Transmitted { to: 1, .. } => self.crossed = true,
            _ => {}
        }
        Ok(())
    }
}

fn scripted(seed: u64, checks: &mut Watch) -> Result<Sim<Sample>, Failure> {
    let mut sim = held_by_node_1(seed, checks)?;
    sim.send(2, ACTOR, &request("add", 2), checks)?;
    sim.send(3, ACTOR, &request("add", 3), checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    Ok(sim)
}

pub fn run(seed: u64) -> Ending {
    let mut checks = Watch::default();
    let sim = match scripted(seed, &mut checks) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let last = if checks.answered != 3 || !checks.crossed {
        Err(format!(
            "{} of 3 writes answered, crossed the network {}: nothing tested",
            checks.answered, checks.crossed
        ))
    } else if checks.ran_on.len() != 1 {
        Err(format!("one actor ran on nodes {:?}", checks.ran_on))
    } else {
        Ok(())
    };
    ending(&sim, None, last)
}
