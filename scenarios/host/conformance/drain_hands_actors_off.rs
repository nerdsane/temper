//! covers = ["S-LOG-06", "C-09"]
//! route = "dst"
//! fact = "drain"
//!
//! Node 1 holds an actor with an answered write and is told to shut down. It hands the actor off and
//! says so. Another node then takes the actor with the write there, and no lease has to run out first.
use super::scripted::{ACTOR, held_by_node_1};
use crate::Ending;
use crate::sample::{Sample, request};
use crate::workload::ending;
use temper_sim::{Event, Failure, Scenario, Sim, Step, World};

#[derive(Default)]
struct Watch {
    handed_off: bool,
    read_back: Option<Vec<u8>>,
}
impl Scenario for Watch {
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::HandedOff { node: 1, actor } if actor == ACTOR => self.handed_off = true,
            Event::Answered { body, reply, .. } if body.starts_with(b"read") => self.read_back = Some(reply.clone()),
            _ => {}
        }
        Ok(())
    }
}

fn scripted(seed: u64, checks: &mut Watch) -> Result<Sim<Sample>, Failure> {
    let mut sim = held_by_node_1(seed, checks)?;
    sim.apply(Step::Shutdown(1), checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    sim.send(2, ACTOR, &request("read", 2), checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    Ok(sim)
}

pub fn run(seed: u64) -> Ending {
    let mut checks = Watch::default();
    let sim = match scripted(seed, &mut checks) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let last = if !checks.handed_off {
        Err("node 1 was drained and never said it handed its actor off".to_owned())
    } else if checks.read_back.as_deref() != Some(b"1") {
        Err(format!(
            "after a drain another node read {:?}, with write 1 answered before it",
            checks.read_back.map(|r| String::from_utf8_lossy(&r).into_owned())
        ))
    } else {
        Ok(())
    };
    ending(&sim, None, last)
}
