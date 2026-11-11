//! covers = ["S-WORK-09"]
//! route = "dst"
//!
//! In v1 a storage failure counted as a refusal (L2-076). Here every run of a message on its receiver fails inside the
//! real commit, as a failed disk would, so nothing commits. That is no outcome: the sender's log must say nothing yet,
//! and the receiver's must hold no refusal. Once the receiver is mended, the same message is sent again and applied, on
//! the path for applied, so a failure that passes costs nothing but the wait. Each record is asked as a node's door asks
//! it, by its type and id, and each log is read under the name the door gives its actor.
use super::parcels::{
    BROKEN_DEPOT, NODES, Parcels, SOON_MS, WATCHED_MS, Watching, actions_of, at_the_door, decisions_of,
    moved_at_the_door, no_faults, outcomes_of, scripted, stopped,
};
use crate::Ending;
use temper_kernel::commit::MessageEnded;
use temper_sim::{Failure, Sim};

const ORDER: &str = "o-waits";

fn script(sim: &mut Sim<Parcels>, checks: &mut Watching, seed: u64) -> Result<(), Failure> {
    let order = at_the_door("Order", ORDER);
    let depot = at_the_door("Depot", BROKEN_DEPOT);
    moved_at_the_door(sim, checks, seed, (3, BROKEN_DEPOT), "Doom")?;
    moved_at_the_door(sim, checks, seed, (2, ORDER), "Open")?;
    let runs_before = checks.runs.get(&depot).copied().unwrap_or(0);
    let position = moved_at_the_door(sim, checks, seed, (2, ORDER), "ShipToBroken")?;
    sim.pass(SOON_MS, &NODES, checks)?;

    let runs = checks.runs.get(&depot).copied().unwrap_or(0);
    if runs <= runs_before {
        return Err(stopped(
            sim,
            seed,
            format!(
                "{order} sent {depot} a message at {position}, and after {SOON_MS} ms no handler has run it: nothing tried"
            ),
        ));
    }
    let outcomes = outcomes_of(checks.seen(&order), position, 0).len();
    let decided = decisions_of(checks.seen(&depot)).len();
    if outcomes != 0 || decided != 0 {
        return Err(stopped(
            sim,
            seed,
            format!(
                "every run on {depot} failed and committed nothing, and {order} journaled {outcomes} outcomes and it holds {decided} decisions"
            ),
        ));
    }

    moved_at_the_door(sim, checks, seed, (3, BROKEN_DEPOT), "Mend")?;
    sim.pass(WATCHED_MS, &NODES, checks)?;

    let log = checks.seen(&order);
    let ended = outcomes_of(log, position, 0);
    let ended: Vec<_> = ended
        .iter()
        .map(|one| one.message_outcome.as_ref().map(|one| &one.ended))
        .collect();
    if !matches!(ended[..], [Some(MessageEnded::Applied)]) {
        return Err(stopped(
            sim,
            seed,
            format!(
                "{depot} was mended within the bound, and {WATCHED_MS} ms on {order} says {ended:?} of its message: {:?}",
                actions_of(log)
            ),
        ));
    }
    let depot_log = checks.seen(&depot);
    let decisions = decisions_of(depot_log);
    if !matches!(decisions[..], [one] if one.refused.is_none()) {
        return Err(stopped(
            sim,
            seed,
            format!(
                "{depot} should have applied its one message once: {:?}",
                actions_of(depot_log)
            ),
        ));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    scripted(seed, no_faults(), Watching::default(), script)
}
