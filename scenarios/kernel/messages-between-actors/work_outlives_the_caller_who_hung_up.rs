//! covers = ["S-WORK-15"]
//! route = "dst"
//!
//! In v1 a caller that stopped waiting left a committed move with no timer and no runs (L2-051, L2-052). Here the
//! caller is on another node from the holder, and its node dies right after the commit is in the holder's log, so no
//! answer ever reaches anyone. On half the seeds the holder dies too, once the commit is on the bucket and before
//! anything more of it happens, so no handler of the request can be what carries the work on: a new holder must, from
//! the log. Either way every timer, intent and message of the commit must then be carried out, once, with nobody
//! asking.
//!
//! Outside calls run through the same log, and wait for their machine (S-WORK-07).
use super::parcels::{
    NODES, Parcels, READY_DEPOT, REMINDER_MS, SOON_MS, WATCHED_MS, Watching, actions_of, every_follow_on_ended_once,
    log_when_asked, logs_when_asked, move_of, moved, no_faults, outcomes_are_true, rows_on, scripted, stopped,
};
use crate::Ending;
use temper_sim::{Failure, Sim, Step};

const ORDER: &str = "o-hung";
const CALLER: u64 = 1;
const HOLDER: u64 = 2;
const DEPOT_HOLDER: u64 = 3;
const THE_MOVE: &str = "the-move-that-hung-up";

fn script(sim: &mut Sim<Parcels>, checks: &mut Watching, seed: u64) -> Result<(), Failure> {
    moved(sim, checks, seed, (DEPOT_HOLDER, READY_DEPOT), "Stock")?;
    moved(sim, checks, seed, (HOLDER, ORDER), "Open")?;
    let holder_dies = seed.is_multiple_of(2);

    let files = sim.world().stored_files(ORDER).len();
    let held = rows_on(&sim.world(), HOLDER, ORDER).unwrap_or(0);
    sim.send(CALLER, ORDER, &move_of("Ship", ORDER, THE_MOVE), checks)?;
    let committed = sim.drive(
        checks,
        |_| true,
        |world| rows_on(world, HOLDER, ORDER).is_some_and(|rows| rows > held),
    )?;
    if !committed {
        return Err(stopped(
            sim,
            seed,
            format!("{ORDER}'s move never reached its log: nothing tested"),
        ));
    }
    sim.apply(Step::Crash(CALLER), checks)?;
    if holder_dies {
        let stored = sim.drive(checks, |_| true, |world| world.stored_files(ORDER).len() > files)?;
        if !stored {
            return Err(stopped(
                sim,
                seed,
                format!("{ORDER}'s move never reached the bucket: nothing tested"),
            ));
        }
        sim.apply(Step::Crash(HOLDER), checks)?;
        sim.apply(Step::Boot(HOLDER), checks)?;
    }
    let patience = if holder_dies { WATCHED_MS } else { SOON_MS + REMINDER_MS };
    sim.pass(patience, &NODES, checks)?;

    // The log has it all by now, and nothing has asked to see it.
    every_follow_on_ended_once(ORDER, checks.seen(ORDER)).map_err(|why| stopped(sim, seed, why))?;

    sim.apply(Step::Boot(CALLER), checks)?;
    sim.pass(SOON_MS, &NODES, checks)?;
    let log = log_when_asked(sim, checks, seed, ORDER)?;
    if !log.iter().any(|commit| commit.action.as_str() == "Ship") {
        return Err(stopped(
            sim,
            seed,
            format!(
                "{ORDER}'s log has lost a move the bucket held, and it holds {:?}",
                actions_of(&log)
            ),
        ));
    }
    every_follow_on_ended_once(ORDER, &log).map_err(|why| stopped(sim, seed, why))?;
    let logs = logs_when_asked(sim, checks, seed, &[ORDER, READY_DEPOT])?;
    outcomes_are_true(&logs).map_err(|why| stopped(sim, seed, why))
}

pub fn run(seed: u64) -> Ending {
    scripted(seed, no_faults(), Watching::default(), script)
}
