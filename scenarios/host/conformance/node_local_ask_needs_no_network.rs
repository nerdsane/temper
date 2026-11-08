//! covers = ["S-LOG-06", "C-09"]
//! route = "dst"
//! fact = "a way for a node-local task to ask an actor it holds through the transaction"
//!
//! Node 1 holds an actor. A task on node 1 asks it for a write, with node 1 cut off from every other
//! node, and is answered with no frame leaving. Another node's ask does cross the network, which says
//! the watch would have seen one.
use super::scripted::{ACTOR, held_by_node_1};
use crate::Ending;
use crate::sample::Sample;
use crate::sample::request;
use crate::workload::ending;
use temper_sim::{Event, Failure, Scenario, Sim, Step, World};

#[derive(Default)]
struct Watch {
    frames: u64,
    local_answered: bool,
    remote_answered: bool,
}
impl Scenario for Watch {
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Transmitted { .. } => self.frames += 1,
            Event::Answered { body, .. } if body.starts_with(b"add 2") => self.local_answered = true,
            Event::Answered { body, .. } if body.starts_with(b"add 3") => self.remote_answered = true,
            _ => {}
        }
        Ok(())
    }
}

fn scripted(seed: u64, checks: &mut Watch) -> Result<(Sim<Sample>, u64), Failure> {
    let mut sim = held_by_node_1(seed, checks)?;
    let before = checks.frames;
    sim.apply(Step::NetSplit(vec![1]), checks)?;
    sim.send(1, ACTOR, &request("add", 2), checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    let frames_of_the_local_ask = checks.frames - before;
    sim.apply(Step::NetSplit(vec![]), checks)?;
    sim.send(2, ACTOR, &request("add", 3), checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    Ok((sim, frames_of_the_local_ask))
}

pub fn run(seed: u64) -> Ending {
    let mut checks = Watch::default();
    let (sim, local_frames) = match scripted(seed, &mut checks) {
        Ok(done) => done,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let last = if !checks.local_answered {
        Err("a task on the holder's node asked it for a write and was never answered".to_owned())
    } else if local_frames != 0 {
        Err(format!(
            "a task on the holder's node sent {local_frames} frames to ask it"
        ))
    } else if !checks.remote_answered || checks.frames == 0 {
        Err(format!(
            "another node's ask: answered {}, frames {}: nothing tested",
            checks.remote_answered, checks.frames
        ))
    } else {
        Ok(())
    };
    ending(&sim, None, last)
}
