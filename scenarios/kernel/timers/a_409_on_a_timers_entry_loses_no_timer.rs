//! covers = ["S-WORK-03"]
//! route = "dst"
//!
//! A timer outlives a 409 on its entry. A conditional write that meets another in progress hears S3's 409, which says
//! nothing of its condition and means nothing was written. A timer whose entry heard one is armed all the same, so
//! with no entry in the bucket it would have nothing to wake it once its actor is gone from memory. Each node's next
//! entry hears a 409, a ticket is armed, and every node dies before anything is due. Then the nodes run under the
//! seed's faults with no request at all, and the timer must fire. The fire is read from the log, from before anyone
//! asked.
use super::real_log::log_from_before_asking;
use super::tickets::{
    IDLE_MS, NODES, Tickets, WATCHED_MS, Watching, faults_here, fired_once, moved, scripted, settle, stopped, watch,
};
use crate::Ending;
use temper_sim::{Failure, Options, Sim, Step};

const TICKET: &str = "c1";
/// How long every node stays down: from before anything is due.
const DOWN_MS: u64 = 1_000;

fn script(sim: &mut Sim<Tickets>, checks: &mut Watching, seed: u64) -> Result<(), Failure> {
    for node in NODES {
        sim.apply(Step::ContendEntries(node, 1), checks)?;
    }
    moved(sim, checks, seed, (1, TICKET), "Hold")?;
    if sim.world().entries_contended() == 0 {
        return Err(stopped(sim, seed, "no entry heard a 409: nothing tested".to_owned()));
    }
    for node in NODES {
        sim.apply(Step::Crash(node), checks)?;
    }
    sim.apply(Step::Advance(DOWN_MS), checks)?;
    for node in NODES {
        sim.apply(Step::Boot(node), checks)?;
    }
    sim.run(checks)?;
    settle(sim, checks, seed)?;
    watch(sim, checks, WATCHED_MS)?;
    let log = log_from_before_asking(sim, checks, seed, TICKET)?;
    fired_once(sim, seed, TICKET, &log)
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        idle_ms: IDLE_MS,
        faults: faults_here(),
        ..Options::default()
    };
    scripted(seed, options, Watching::default(), script)
}
