//! covers = ["S-WORK-09"]
//! route = "dst"
//!
//! In v1 a storage failure counted as a refusal (L2-076). Here every run of a message on its receiver fails inside the
//! real commit, as a failed disk would, so nothing commits. That is no outcome: the sender's log must say nothing yet,
//! and the receiver's must hold no refusal. Once the receiver is mended, the same message is sent again and applied, on
//! the path for applied, so a failure that passes costs nothing but the wait.
use super::parcels::{
    BROKEN_DEPOT, NODES, Parcels, SOON_MS, WATCHED_MS, Watching, actions_of, decisions_of, moved, no_faults,
    outcomes_of, scripted, stopped,
};
use crate::Ending;
use temper_kernel::commit::MessageEnded;
use temper_sim::{Failure, Sim};

const ORDER: &str = "o-waits";

fn script(sim: &mut Sim<Parcels>, checks: &mut Watching, seed: u64) -> Result<(), Failure> {
    moved(sim, checks, seed, (3, BROKEN_DEPOT), "Doom")?;
    moved(sim, checks, seed, (2, ORDER), "Open")?;
    let runs_before = checks.runs.get(BROKEN_DEPOT).copied().unwrap_or(0);
    let position = moved(sim, checks, seed, (2, ORDER), "ShipToBroken")?;
    sim.pass(SOON_MS, &NODES, checks)?;

    let runs = checks.runs.get(BROKEN_DEPOT).copied().unwrap_or(0);
    if runs <= runs_before {
        return Err(stopped(
            sim,
            seed,
            format!(
                "{ORDER} sent {BROKEN_DEPOT} a message at {position}, and after {SOON_MS} ms no handler has run it: nothing tried"
            ),
        ));
    }
    let outcomes = outcomes_of(checks.seen(ORDER), position, 0).len();
    let decided = decisions_of(checks.seen(BROKEN_DEPOT)).len();
    if outcomes != 0 || decided != 0 {
        return Err(stopped(
            sim,
            seed,
            format!(
                "every run on {BROKEN_DEPOT} failed and committed nothing, and {ORDER} journaled {outcomes} outcomes and it holds {decided} decisions"
            ),
        ));
    }

    moved(sim, checks, seed, (3, BROKEN_DEPOT), "Mend")?;
    sim.pass(WATCHED_MS, &NODES, checks)?;

    let log = checks.seen(ORDER);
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
                "{BROKEN_DEPOT} was mended within the bound, and {WATCHED_MS} ms on {ORDER} says {ended:?} of its message: {:?}",
                actions_of(log)
            ),
        ));
    }
    let depot = checks.seen(BROKEN_DEPOT);
    let decisions = decisions_of(depot);
    if !matches!(decisions[..], [one] if one.refused.is_none()) {
        return Err(stopped(
            sim,
            seed,
            format!(
                "{BROKEN_DEPOT} should have applied its one message once: {:?}",
                actions_of(depot)
            ),
        ));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    scripted(seed, no_faults(), Watching::default(), script)
}
