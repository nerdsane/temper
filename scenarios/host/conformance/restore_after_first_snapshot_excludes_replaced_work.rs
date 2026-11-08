//! covers = ["S-LOG-06", "C-09"]
//! route = "dst"
//! fact = "No restore after a later owner's first snapshot holds what the replaced owner wrote after that snapshot"
//!
//! Node 1 stalls, and node 2 claims the actor, stores its first snapshot and answers. Node 1 wakes and
//! commits a write. Node 2 dies, and node 3 restores. Write 3 must not be there, and write 2 must. The
//! actor's epoch must read as its holder's.
use super::scripted::{ACTOR, LateWrites, held_by_node_1, lease_runs_out, node_1_stalls, not_on, only_on};
use crate::Ending;
use crate::sample::{Sample, request};
use crate::workload::ending;
use temper_sim::{Event, Failure, NodeView, Scenario, Sim, Step, World};

#[derive(Default)]
struct Watch {
    late: LateWrites,
    held_at_the_end: Vec<u64>,
    epoch_read: Option<String>,
    owner_when_read: Option<u64>,
}
impl Scenario for Watch {
    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        if let Event::Answered { body, reply, .. } = event
            && body.starts_with(b"epoch")
        {
            self.epoch_read = Some(String::from_utf8_lossy(reply).into_owned());
            self.owner_when_read = world.owner_epoch(ACTOR);
        }
        self.late.heard(event, world)
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        if node.id() == 3
            && let Some(rows) = node.rows(ACTOR, b"row/")?
        {
            self.held_at_the_end = crate::sample::ids(&rows);
        }
        Ok(())
    }
}

fn scripted(seed: u64, checks: &mut Watch) -> Result<Sim<Sample>, Failure> {
    let mut sim = held_by_node_1(seed, checks)?;
    node_1_stalls(&mut sim, checks)?;
    sim.send(2, ACTOR, &request("add", 2), checks)?;
    sim.drive(checks, not_on(1), |_| false)?;
    sim.apply(Step::Resume(1), checks)?;
    sim.send(1, ACTOR, &request("add", 3), checks)?;
    sim.drive(checks, only_on(1), |_| false)?;
    sim.apply(Step::Crash(2), checks)?;
    lease_runs_out(&mut sim, &[3], checks)?;
    sim.send(3, ACTOR, &request("read", 4), checks)?;
    sim.drive(checks, not_on(1), |_| false)?;
    sim.send(3, ACTOR, &request("epoch", 5), checks)?;
    sim.drive(checks, not_on(1), |_| false)?;
    Ok(sim)
}

pub fn run(seed: u64) -> Ending {
    let mut checks = Watch::default();
    let sim = match scripted(seed, &mut checks) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let late = &checks.late;
    let last = if !late.late.contains(&3) || late.checked == 0 {
        Err("no restore came after a replaced holder's commit: nothing tested".to_owned())
    } else if !late.shown.is_empty() {
        Err(format!(
            "a restore shows {:?}, written after the next owner's first snapshot",
            late.shown
        ))
    } else if !late.answered.contains(&2) || !checks.held_at_the_end.contains(&2) {
        Err(format!(
            "write 2 was answered and node 3 holds only {:?}",
            checks.held_at_the_end
        ))
    } else if checks.epoch_read.as_deref() != checks.owner_when_read.map(|e| e.to_string()).as_deref() {
        Err(format!(
            "the machine read epoch {:?} with the owner record at {:?}",
            checks.epoch_read, checks.owner_when_read
        ))
    } else {
        Ok(())
    };
    ending(&sim, None, last)
}
