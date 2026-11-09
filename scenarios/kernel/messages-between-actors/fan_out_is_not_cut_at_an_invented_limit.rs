//! covers = ["S-WORK-09"]
//! route = "dst"
//!
//! v1 dropped spawns past 8 with a warning (L2-077). One move here sends 12 messages. Every one must end in a journaled
//! outcome in its sender, and be decided once in its own receiver, whichever way a limit might go: a kernel bound on
//! fan-out, when it comes (S-WORK-16), is a refusal journaled with its cause like any other, and never a drop.
use super::parcels::{
    NODES, Parcels, SOON_MS, SPREAD, Watching, actions_of, decisions_of, every_follow_on_ended_once, moved, no_faults,
    outcomes_of, scripted, spread_depot, stopped,
};
use crate::Ending;
use temper_sim::{Failure, Sim};

const ORDER: &str = "o-spreads";

fn script(sim: &mut Sim<Parcels>, checks: &mut Watching, seed: u64) -> Result<(), Failure> {
    moved(sim, checks, seed, (2, ORDER), "Open")?;
    let position = moved(sim, checks, seed, (2, ORDER), "Spread")?;
    sim.pass(SOON_MS, &NODES, checks)?;

    let log = checks.seen(ORDER);
    every_follow_on_ended_once(ORDER, log).map_err(|why| stopped(sim, seed, why))?;
    for at in 0..SPREAD {
        let step = u64::try_from(at).unwrap_or(u64::MAX);
        if outcomes_of(log, position, step).len() != 1 {
            return Err(stopped(
                sim,
                seed,
                format!("message {at} has no outcome: {:?}", actions_of(log)),
            ));
        }
        let depot = spread_depot(at);
        let decided = decisions_of(checks.seen(&depot)).len();
        if decided != 1 {
            return Err(stopped(
                sim,
                seed,
                format!("{depot} was sent one message, and its log decides {decided}"),
            ));
        }
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    scripted(seed, no_faults(), Watching::default(), script)
}
