//! covers = ["S-LOG-06", "C-09"]
//! route = "dst"
//! fact = "A replaced holder's late writes can be restored if the next owner dies before its first snapshot"
//!
//! The machine must cope with this, so it must stay true and be seen. Node 1 stalls and node 2 claims
//! the actor. Node 1 wakes and commits a write, whose caller hears that it may have run. Node 2 dies
//! having stored nothing, and node 3 restores what the bucket has.
use super::scripted::{ACTOR, LateWrites, held_by_node_1, lease_runs_out, node_1_stalls, not_on, only_on, upload_from};
use crate::Ending;
use crate::sample::{Sample, request};
use crate::workload::ending;
use temper_sim::{Failure, Sim, Step};

fn scripted(seed: u64, checks: &mut LateWrites) -> Result<Sim<Sample>, Failure> {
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
    sim.send(1, ACTOR, &request("add", 3), checks)?;
    sim.drive(checks, only_on(1), |_| false)?;
    sim.apply(Step::Crash(2), checks)?;
    lease_runs_out(&mut sim, &[3], checks)?;
    sim.send(3, ACTOR, &request("read", 4), checks)?;
    sim.drive(checks, not_on(1), |_| false)?;
    Ok(sim)
}

pub fn run(seed: u64) -> Ending {
    let mut checks = LateWrites::default();
    let sim = match scripted(seed, &mut checks) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let last = if checks.late.is_empty() || checks.checked == 0 {
        Err("no restore came after a replaced holder's commit: nothing tested".to_owned())
    } else if checks.answered.contains(&3) {
        Err("a replaced holder's reply reached its caller".to_owned())
    } else if !checks.in_doubt.contains(&3) {
        Err("the late write's caller never heard that it may have run".to_owned())
    } else if checks.shown.is_empty() {
        Err("the late write did not come back, and the machine is built to cope with it".to_owned())
    } else {
        Ok(())
    };
    ending(&sim, None, last)
}
