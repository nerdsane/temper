//! covers = ["S-POLICY-01"]
//! route = "dst"
//!
//! Default deny holds whatever the cause (L2-045, where a timer fired and skipped the check). A person may arm a
//! note's `reminder`, and no statement permits the action it fires. It comes due with nothing asking, and it leaves
//! its refusal in the log and writes nothing, so the note moves as it did. The seed's faults and workload then run
//! on, under the same rule on every view of every log.
use super::notes::{Notes, PAST_ANY_LEASE_MS, REMINDER_MS, Watching, must_apply, says, script_then_faults, stopped};
use crate::Ending;
use temper_ir::kinds::principal::CallerKind::Person;
use temper_sim::{Failure, NodeView, Sim};

const NOTE: &str = "note-fired";

fn script(sim: &mut Sim<Notes>, checks: &mut Watching, seed: u64) -> Result<(), Failure> {
    must_apply(sim, checks, seed, ("NoteOpen", NOTE, Person))?;
    must_apply(sim, checks, seed, ("NoteArm", NOTE, Person))?;
    let up: Vec<u64> = sim.world().nodes().iter().map(NodeView::id).collect();
    let due = u64::try_from(REMINDER_MS).unwrap_or(u64::MAX);
    sim.pass(due.saturating_add(PAST_ANY_LEASE_MS), &up, checks)?;
    if !checks.refused_fires.contains(NOTE) {
        return Err(stopped(
            sim,
            seed,
            format!("{NOTE}'s reminder came due, and no view of its log holds its refused fire"),
        ));
    }
    must_apply(sim, checks, seed, ("NoteTouch", NOTE, Person))
}

pub fn run(seed: u64) -> Ending {
    script_then_faults::<Notes>(seed, says, script)
}
