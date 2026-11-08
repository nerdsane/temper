//! covers = ["S-WORK-03"]
//! route = "dst"
//!
//! A seed's workload arms, replaces and cancels timers on a few tickets, under every fault on the list and
//! a version roll. Once the workload is done no request comes. When the faults end and time has passed, no log
//! leaves an arming live: each fired or was cancelled, or a give-up ended it.
use super::tickets::{IDLE_MS, NODES, Tickets, WATCHED_MS, Watching, Work, live_armings, log_when_asked, scripted, stopped};
use crate::Ending;
use temper_sim::{FaultKind, Failure, Options, Sim};

const TICKETS: [&str; 4] = ["w1", "w2", "w3", "w4"];
const ACTIONS: [&str; 7] = ["Hold", "Hold", "Rehold", "Release", "Remind", "Quiet", "Note"];
const MOVES: u64 = 60;
const STEPS: usize = 4_000;
/// A roll begins on nearly every seed at this rate, against the ordinary moves' 10,000.
const ROLL_RATE: u32 = 40;

fn script(sim: &mut Sim<Tickets>, checks: &mut Watching, seed: u64) -> Result<(), Failure> {
    sim.run(checks)?;
    if !sim.fired().contains_key(&FaultKind::RollingUpgrade) {
        return Err(stopped(sim, seed, "no version roll began: nothing tested".to_owned()));
    }
    sim.quiet(checks)?;
    sim.pass(WATCHED_MS, &NODES, checks)?;
    let mut armed = 0;
    for ticket in TICKETS {
        let log = log_when_asked(sim, checks, seed, ticket)?;
        armed += log.iter().filter(|commit| commit.action.as_str() == "Hold").count();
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
    if armed == 0 {
        return Err(stopped(sim, seed, "no ticket was ever armed: nothing tested".to_owned()));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        idle_ms: IDLE_MS,
        steps: STEPS,
        scan_every: 20,
        rates: vec![(FaultKind::RollingUpgrade, ROLL_RATE)],
        ..Options::default()
    };
    let checks = Watching {
        work: Some(Work {
            tickets: &TICKETS,
            actions: &ACTIONS,
            left: MOVES,
        }),
        ..Watching::default()
    };
    scripted(seed, options, checks, script)
}
