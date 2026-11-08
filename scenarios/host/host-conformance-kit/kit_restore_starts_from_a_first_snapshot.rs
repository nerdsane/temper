//! covers = ["S-LOG-06"]
//! route = "dst"
//! fact = "every answered write is in every later restore: a restore reads only an epoch that starts with its first snapshot"
//!
//! A write is answered. A second holder claims, restores, and stalls with its first snapshot on its way. A
//! third claims and its listing begins. The second wakes and stores its files, and the listing has passed
//! the place of the first snapshot but shows the file after it. So the newest epoch the listing shows has
//! no start. A restore that read it would lose the answered write.
use super::kit::{
    Held, KitActor, LEASE_PASSED_MS, RoundResult, Stale, a_held_actor, check_from, in_rounds, list_leaving_out, only,
    only_short_of_its_files, only_short_of_its_uploads, settle, stall, up_nodes,
};
use crate::Ending;
use crate::sample::request;
use temper_sim::{Sim, Step, node_of};

fn first_snapshots(landed: &[String]) -> Vec<String> {
    landed
        .iter()
        .filter(|key| key.ends_with("/1.snapshot"))
        .cloned()
        .collect()
}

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
    let answered = checks.id();
    let up = up_nodes(&sim.world());
    sim.send(node, &actor, &request("add", answered), checks)?;
    settle(sim, &up, checks, |checks| checks.answered.contains(&answered))?;
    if !checks.answered.contains(&answered) {
        return Ok(Ok(false));
    }
    let (second, third) = (others[0], others[1]);
    stall(sim, checks, &held)?;
    let (on_second, on_third) = (checks.id(), checks.id());
    sim.send(second, &actor, &request("add", on_second), checks)?;
    sim.drive_holding(checks, only_short_of_its_uploads(second))?;
    if sim.uploads_on_their_way(second).is_empty() || !checks.ended_on.contains_key(&on_second) {
        return Ok(Ok(false));
    }
    sim.apply(Step::Pause(second), checks)?;
    sim.pass(LEASE_PASSED_MS, &[third], checks)?;
    sim.send(third, &actor, &request("add", on_third), checks)?;
    sim.drive_holding(checks, only_short_of_its_files(third))?;
    let claimed = sim.world().owner_epoch(&actor).is_some_and(|owner| owner > epoch + 1);
    if !claimed || sim.listing_on_its_way(third).is_none() {
        return Ok(Ok(false));
    }
    sim.apply(Step::Resume(second), checks)?;
    sim.drive(
        checks,
        |step| node_of(step) == Some(second) && !check_from(second, step),
        |_| false,
    )?;
    let stored = sim.stored_files(&actor);
    if !stored.iter().any(|file| file.epoch == epoch + 1 && file.txid > 1) {
        return Ok(Ok(false));
    }
    checks.restored_rows.remove(&actor);
    if !list_leaving_out(sim, checks, third, first_snapshots)? {
        return Ok(Ok(false));
    }
    sim.drive_holding(checks, only(third))?;
    let Some(restored) = checks.restored_rows.get(&actor) else {
        return Ok(Ok(false));
    };
    if !restored.contains(&answered) {
        return Ok(Err(format!(
            "write {answered} of {actor} was answered, and a restore whose listing showed a newest epoch with no start holds only {restored:?}"
        )));
    }
    Ok(Ok(true))
}

pub fn run(seed: u64) -> Ending {
    in_rounds(seed, 3_000, "no listing showed an epoch without its start", round)
}
