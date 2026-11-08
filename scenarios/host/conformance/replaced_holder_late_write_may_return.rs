//! covers = ["S-LOG-06", "C-09"]
//! route = "dst"
//! fact = "A replaced holder's late writes can be restored: if the next owner dies before its first snapshot, and, with no failure at all, if a file lands after the claim but before the new owner's listing"
//!
//! The machine must cope with both, so both must stay true and be seen.
//!
//! Next owner dies: node 1 stalls and node 2 claims the actor. Node 1 wakes and commits a write, whose
//! caller hears that it may have run. Node 2 dies having stored nothing, and node 3 restores what the
//! bucket has.
//!
//! No failure: node 1 commits a write, its file on its way, and stalls. Node 2 claims the actor. The file
//! lands, and only then does node 2 list what the bucket has. Nothing has died. Node 2 restores the write,
//! and when node 1 wakes, its caller hears that it may have run.
use super::scripted::{ACTOR, LateWrites, held_by_node_1, lease_runs_out, node_1_stalls, not_on, only_on, upload_from};
use crate::Ending;
use crate::sample::{Sample, request};
use crate::workload::{ending, folded};
use temper_sim::{Failure, Sim, Step};

const LATE: u64 = 3;

fn next_owner_dies(seed: u64, checks: &mut LateWrites) -> Result<Sim<Sample>, Failure> {
    let mut sim = held_by_node_1(seed, checks)?;
    node_1_stalls(&mut sim, checks)?;
    sim.send(2, ACTOR, &request("add", 2), checks)?;
    let (off_node_1, stored) = (not_on(1), upload_from(2));
    sim.drive(
        checks,
        |step| off_node_1(step) && !stored(step),
        |world| world.owner_epoch(ACTOR).is_some_and(|epoch| epoch > 1),
    )?;
    sim.apply(Step::Resume(1), checks)?;
    sim.send(1, ACTOR, &request("add", LATE), checks)?;
    sim.drive(checks, only_on(1), |_| false)?;
    sim.apply(Step::Crash(2), checks)?;
    lease_runs_out(&mut sim, &[3], checks)?;
    sim.send(3, ACTOR, &request("read", 4), checks)?;
    sim.drive(checks, not_on(1), |_| false)?;
    Ok(sim)
}

fn file_lands_before_the_listing(seed: u64, checks: &mut LateWrites) -> Result<Sim<Sample>, Failure> {
    let mut sim = held_by_node_1(seed, checks)?;
    let (from_1, from_2, off_node_1) = (upload_from(1), upload_from(2), not_on(1));
    sim.send(1, ACTOR, &request("add", LATE), checks)?;
    sim.drive(checks, |step| !from_1(step), |_| false)?;
    node_1_stalls(&mut sim, checks)?;
    sim.send(2, ACTOR, &request("read", 4), checks)?;
    sim.drive(
        checks,
        |step| off_node_1(step) && !from_2(step),
        |world| world.owner_epoch(ACTOR).is_some_and(|epoch| epoch > 1),
    )?;
    checks.late.insert(LATE);
    sim.drive(checks, &from_1, |_| false)?;
    sim.drive(checks, not_on(1), |_| false)?;
    sim.apply(Step::Resume(1), checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    Ok(sim)
}

fn verdict(path: &str, checks: &LateWrites) -> Result<(), String> {
    if checks.late.is_empty() || checks.checked == 0 {
        Err(format!(
            "{path}: no restore came after a replaced holder's commit: nothing tested"
        ))
    } else if checks.answered.contains(&LATE) {
        Err(format!("{path}: a replaced holder's reply reached its caller"))
    } else if !checks.in_doubt.contains(&LATE) {
        Err(format!(
            "{path}: the late write's caller never heard that it may have run"
        ))
    } else if checks.shown.is_empty() {
        Err(format!(
            "{path}: the late write did not come back, and the machine is built to cope with it"
        ))
    } else {
        Ok(())
    }
}

pub fn run(seed: u64) -> Ending {
    let mut hashes = vec![];
    let paths: [(&str, Script); 2] = [
        ("the next owner dies", next_owner_dies),
        ("no failure", file_lands_before_the_listing),
    ];
    for (path, script) in paths {
        let mut checks = LateWrites::default();
        let sim = match script(seed, &mut checks) {
            Ok(sim) => sim,
            Err(failure) => {
                hashes.push(failure.trace);
                return Ending::failed(folded(&hashes), format!("{path}: {}", failure.message));
            }
        };
        let mut end = ending(&sim, None, verdict(path, &checks));
        hashes.push(end.trace.clone());
        end.trace = folded(&hashes);
        if end.failed.is_some() {
            return end;
        }
    }
    Ending::passed(folded(&hashes))
}

type Script = fn(u64, &mut LateWrites) -> Result<Sim<Sample>, Failure>;
