//! covers = ["S-LOG-06"]
//! route = "dst"
//! fact = "an earlier epoch's files being deleted only behind a later holder's stored first snapshot"
//!
//! A write is answered and the holder stalls. The next holder wins the epoch, lists, restores and runs a
//! handler, and dies with its first snapshot still on its way. Nothing yet stands in for the earlier
//! epoch's files, so whoever comes next must find them and hold the answered write.
use super::kit::{
    Held, KitActor, LEASE_PASSED_MS, RoundResult, Stale, a_held_actor, in_rounds, only_short_of_its_uploads, settle,
    stall,
};
use crate::Ending;
use crate::sample::request;
use temper_sim::{Sim, Step};

fn round(sim: &mut Sim<KitActor>, checks: &mut Stale) -> RoundResult {
    let Some(held) = a_held_actor(sim, checks, 2)? else {
        return Ok(Ok(false));
    };
    let Held {
        actor,
        node,
        epoch,
        others,
    } = held.clone();
    let up: Vec<u64> = others.iter().copied().chain([node]).collect();
    let answered = checks.id();
    sim.send(node, &actor, &request("add", answered), checks)?;
    settle(sim, &up, checks, |checks| checks.answered.contains(&answered))?;
    if !checks.answered.contains(&answered) {
        return Ok(Ok(false));
    }
    stall(sim, checks, &held)?;
    let (winner, after) = (others[0], others[1]);
    let (on_winner, on_after) = (checks.id(), checks.id());
    sim.send(winner, &actor, &request("add", on_winner), checks)?;
    sim.drive_holding(checks, only_short_of_its_uploads(winner))?;
    let uploads = sim.uploads_on_their_way(winner);
    let stored_first_snapshot = sim
        .stored_files(&actor)
        .iter()
        .any(|file| file.epoch > epoch && file.txid == 1);
    if uploads.is_empty() || stored_first_snapshot || checks.holder(&actor) != Some(winner) {
        return Ok(Ok(false));
    }
    sim.apply(Step::Crash(winner), checks)?;
    for upload in uploads {
        sim.apply(Step::Drop(upload), checks)?;
    }
    sim.pass(LEASE_PASSED_MS, &[after], checks)?;
    sim.send(after, &actor, &request("add", on_after), checks)?;
    settle(sim, &[after], checks, |checks| checks.answered.contains(&on_after))?;
    if !checks.answered.contains(&on_after) {
        return Ok(Ok(false));
    }
    let saw = checks.shown_to_caller(on_after).unwrap_or_default();
    if !saw.contains(&answered) {
        return Ok(Err(format!(
            "write {answered} of {actor} was answered, and after the next holder died short of its first snapshot, the one after it holds {saw:?}"
        )));
    }
    Ok(Ok(true))
}

pub fn run(seed: u64) -> Ending {
    in_rounds(seed, 3_000, "no holder died short of its first snapshot", round)
}
