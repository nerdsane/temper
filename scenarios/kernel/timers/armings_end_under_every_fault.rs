//! covers = ["S-WORK-03"]
//! route = "dst"
//!
//! Each ticket is armed, and a seed's workload then arms, replaces and cancels its timers under the faults on the
//! list and a version roll, a full disk apart (`faults_here`). Once the workload is done no request comes. When the
//! faults end and time has passed, no log leaves an arming live: each fired or was cancelled, or a give-up ended it.
//! Each log is the real one, since a view can hold a tail lost with its node, and an arming in that tail was never
//! armed. A request asks to see it, and what it finds is all from before the asking, since one that woke a ticket
//! would fire what was still due.
use super::real_log::log_from_before_asking;
use super::tickets::{
    IDLE_MS, Tickets, WATCHED_MS, Watching, Work, faults_here, live_armings, moved, scripted, settle, stopped, watch,
};
use crate::Ending;
use temper_sim::{Failure, FaultKind, Options, Sim};

const TICKETS: [&str; 4] = ["w1", "w2", "w3", "w4"];
const ACTIONS: [&str; 6] = ["Rehold", "Release", "Remind", "Remind", "Quiet", "Note"];
const MOVES: u64 = 60;
const STEPS: usize = 4_000;
/// A roll begins on nearly every seed at this rate, against the ordinary moves' 10,000.
const ROLL_RATE: u32 = 40;

fn script(sim: &mut Sim<Tickets>, checks: &mut Watching, seed: u64) -> Result<(), Failure> {
    for ticket in TICKETS {
        moved(sim, checks, seed, (1, ticket), "Hold")?;
    }
    sim.run(checks)?;
    if !sim.fired().contains_key(&FaultKind::RollingUpgrade) {
        return Err(stopped(sim, seed, "no version roll began: nothing tested".to_owned()));
    }
    settle(sim, checks, seed)?;
    watch(sim, checks, WATCHED_MS)?;
    for ticket in TICKETS {
        let log = log_from_before_asking(sim, checks, seed, ticket)?;
        let live = live_armings(&log);
        if !live.is_empty() {
            return Err(stopped(
                sim,
                seed,
                format!(
                    "{ticket} has {live:?} still live {} ms in, long after the faults and the requests ended",
                    sim.world().elapsed_ms()
                ),
            ));
        }
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        idle_ms: IDLE_MS,
        faults: faults_here(),
        steps: STEPS,
        scan_every: 20,
        rates: vec![(FaultKind::RollingUpgrade, ROLL_RATE)],
        ..Options::default()
    };
    let checks = Watching::with_work(Work {
        tickets: &TICKETS,
        actions: &ACTIONS,
        left: MOVES,
    });
    scripted(seed, options, checks, script)
}
