//! covers = ["S-LOG-06"]
//! route = "dst"
//! fact = "a cached snapshot staying among its own epoch's files"
//!
//! The next holder has answered, so its first snapshot is stored. The replaced holder wakes and goes on
//! writing until it has stored a later snapshot of its own. The next holder dies. A restore must read the
//! next holder's history: nothing the replaced holder wrote, and everything the next holder answered.
use super::kit::{
    Held, KitActor, RoundResult, Stale, a_held_actor, check_from, in_rounds, restore_again, settle, stall,
};
use crate::Ending;
use crate::sample::request;
use temper_sim::{Sim, Step, node_of};

/// Past the files a holder stores between snapshots.
const LATE_WRITES: usize = 12;

fn round(sim: &mut Sim<KitActor>, checks: &mut Stale) -> RoundResult {
    let Some(held) = a_held_actor(sim, checks, 1)? else {
        return Ok(Ok(false));
    };
    let Held {
        actor,
        node,
        epoch,
        others,
    } = held.clone();
    stall(sim, checks, &held)?;
    let answered = checks.id();
    sim.send(others[0], &actor, &request("add", answered), checks)?;
    settle(sim, &others, checks, |checks| checks.answered.contains(&answered))?;
    let next = checks.holder(&actor).filter(|_| checks.answered.contains(&answered));
    let Some(next) = next.filter(|next| *next != node) else {
        return Ok(Ok(false));
    };
    sim.apply(Step::Resume(node), checks)?;
    let mut late = vec![];
    for _ in 0..LATE_WRITES {
        let id = checks.id();
        late.push(id);
        sim.send(node, &actor, &request("add", id), checks)?;
        sim.drive(
            checks,
            |step| node_of(step) == Some(node) && !check_from(node, step),
            |_| false,
        )?;
    }
    let stored_a_later_snapshot = sim
        .stored_files(&actor)
        .iter()
        .any(|file| file.epoch == epoch && file.snapshot && file.txid > 1);
    if !stored_a_later_snapshot {
        return Ok(Ok(false));
    }
    sim.apply(Step::Crash(node), checks)?;
    let Some(restored) = restore_again(sim, checks, &actor, next)? else {
        return Ok(Ok(false));
    };
    if let Some(write) = late.iter().find(|write| restored.contains(write)) {
        return Ok(Err(format!(
            "a restore of {actor} holds write {write}, which a replaced holder wrote into a later snapshot of its own"
        )));
    }
    if !restored.contains(&answered) {
        return Ok(Err(format!(
            "a restore of {actor} after a replaced holder's later snapshot holds {restored:?}, without write {answered}, which the next holder answered"
        )));
    }
    Ok(Ok(true))
}

pub fn run(seed: u64) -> Ending {
    in_rounds(
        seed,
        3_000,
        "no replaced holder stored a later snapshot of its own",
        round,
    )
}
