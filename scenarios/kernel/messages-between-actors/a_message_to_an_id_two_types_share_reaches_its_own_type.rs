//! covers = ["S-COMMIT-04", "S-WORK-05"]
//! route = "dst"
//!
//! A message names its receiver by its type and id, and here an order and a depot share the id `twin`. A record is
//! committed in the actor its id names, and a node's door names that actor `<Set>-<id>`, so the order's message to
//! its twin depot goes to `Depot-twin`, which holds that depot, and never into the order's own log. The order is asked
//! by its id alone, as a script may name an actor and no node does (DST-FINDINGS 110): whatever its sender is named,
//! a message goes where the door would send it. So the depot decides it once and applies it, the order journals that
//! on its path for applied, no other log decides it, and no log holds records of two types.
use super::parcels::{
    NODES, Parcels, SOON_MS, TWIN, Watching, actions_of, at_the_door, decisions_of, moved, moved_at_the_door, name,
    no_faults, outcomes_of, scripted, stopped,
};
use crate::Ending;
use std::collections::BTreeSet;
use temper_kernel::commit::MessageEnded;
use temper_sim::{Failure, Sim};

fn script(sim: &mut Sim<Parcels>, checks: &mut Watching, seed: u64) -> Result<(), Failure> {
    let depot = at_the_door("Depot", TWIN);
    moved_at_the_door(sim, checks, seed, (3, TWIN), "Stock")?;
    // The order's actor is named by its id alone, `twin`, which is not the depot's actor.
    moved(sim, checks, seed, (2, TWIN), "Open")?;
    let position = moved(sim, checks, seed, (2, TWIN), "ShipToTwin")?;
    sim.pass(SOON_MS, &NODES, checks)?;

    let decided = decisions_of(checks.seen(&depot));
    let applied_there = matches!(
        decided[..],
        [one] if one.refused.is_none() && one.written.iter().any(|written| written.record == name("Depot"))
    );
    if !applied_there {
        let elsewhere: Vec<(String, Vec<String>)> = checks
            .longest
            .iter()
            .filter(|(actor, log)| **actor != depot && !decisions_of(log).is_empty())
            .map(|(actor, log)| (actor.clone(), actions_of(log)))
            .collect();
        return Err(stopped(
            sim,
            seed,
            format!(
                "{TWIN}'s message to Depot {TWIN} should be decided once and applied in {depot}, which holds {:?}, and the logs that decided a message are {elsewhere:?}",
                actions_of(checks.seen(&depot))
            ),
        ));
    }
    for (actor, log) in &checks.longest {
        if *actor != depot && !decisions_of(log).is_empty() {
            return Err(stopped(
                sim,
                seed,
                format!(
                    "only {depot} was sent a message, and {actor} decided one: {:?}",
                    actions_of(log)
                ),
            ));
        }
        let types: BTreeSet<&str> = log
            .iter()
            .flat_map(|commit| &commit.written)
            .map(|written| written.record.as_str())
            .collect();
        if types.len() > 1 {
            return Err(stopped(
                sim,
                seed,
                format!("{actor}'s log holds records of {types:?}, and an actor holds one record's"),
            ));
        }
    }

    let log = checks.seen(TWIN);
    let ended: Vec<_> = outcomes_of(log, position, 0)
        .iter()
        .map(|commit| {
            (
                commit.action.clone(),
                commit.message_outcome.as_ref().map(|one| one.ended.clone()),
            )
        })
        .collect();
    if !matches!(&ended[..], [(path, Some(MessageEnded::Applied))] if *path == name("Received")) {
        return Err(stopped(
            sim,
            seed,
            format!(
                "{depot} applied {TWIN}'s message, and {TWIN}'s log says {ended:?}: {:?}",
                actions_of(log)
            ),
        ));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    scripted(seed, no_faults(), Watching::default(), script)
}
