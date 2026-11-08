//! covers = ["S-LOG-06"]
//! route = "dst"
//! fact = "every reply passes the ownership check, a handler that wrote nothing included, over a stored write no one answered that a holder replaced while unloaded loads"
//!
//! Three holders, in this order. The first takes a write and stalls with its upload on its way. The second
//! is asked a repeat, a read, and claims, and stalls before it has listed anything, so it holds nothing
//! yet. The third claims, lists without that write, and is about to store its first snapshot. The write
//! lands, no one having answered it. The second wakes, loads the write and runs the read over it, which
//! writes nothing. Its answer must not leave: the third's first snapshot drops that write for good.
use super::kit::{
    Held, KitActor, LEASE_PASSED_MS, RoundResult, Stale, a_held_actor, claim_short_of_the_listing, in_rounds, only,
    only_short_of_its_uploads, restore_again, settle, stall, up_nodes, upload_from,
};
use crate::Ending;
use crate::sample::request;
use temper_sim::conformance::FileTrip;
use temper_sim::{Sim, Step, node_of};

fn round(sim: &mut Sim<KitActor>, checks: &mut Stale) -> RoundResult {
    let Some(held) = a_held_actor(sim, checks, 2)? else {
        return Ok(Ok(false));
    };
    let Held {
        actor, node, others, ..
    } = held.clone();
    let (replaced, later) = (others[0], others[1]);
    let (stored, repeat, after) = (checks.id(), checks.id(), checks.id());
    sim.send(node, &actor, &request("add", stored), checks)?;
    sim.drive(checks, |step| !upload_from(node, step), |_| false)?;
    if sim.uploads_on_their_way(node).is_empty() {
        return Ok(Ok(false));
    }
    stall(sim, checks, &held)?;
    if !claim_short_of_the_listing(sim, checks, replaced, &held, &request("read", repeat))? {
        return Ok(Ok(false));
    }
    sim.apply(Step::Pause(replaced), checks)?;
    sim.pass(LEASE_PASSED_MS, &[later], checks)?;
    sim.send(later, &actor, &request("add", after), checks)?;
    sim.drive_holding(checks, only_short_of_its_uploads(later))?;
    // The write lands behind the later holder's listing, from a node still stalled.
    sim.drive_holding(checks, |step, trip| {
        node_of(step) != Some(node) || trip != Some(FileTrip::Upload)
    })?;
    if !sim.uploads_on_their_way(node).is_empty() {
        return Ok(Ok(false));
    }
    sim.apply(Step::Resume(replaced), checks)?;
    sim.drive_holding(checks, only(replaced))?;
    let held_rows = checks.restored_rows.get(&actor);
    if checks.holder(&actor) != Some(replaced) || !held_rows.is_some_and(|rows| rows.contains(&stored)) {
        return Ok(Ok(false));
    }
    if !checks.ended.contains(&repeat) {
        return Ok(Err(format!(
            "a holder replaced while unloaded ran read {repeat}, and its caller never heard how it ended"
        )));
    }
    sim.apply(Step::Resume(node), checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    let up = up_nodes(&sim.world());
    settle(sim, &up, checks, |checks| checks.ended.contains(&after))?;
    let Some(next_saw) = checks.shown_to_caller(after) else {
        return Ok(Ok(false));
    };
    if next_saw.contains(&stored) {
        return Ok(Ok(false));
    }
    let Some(restored) = restore_again(sim, checks, &actor, later)? else {
        return Ok(Ok(false));
    };
    if restored.contains(&stored) {
        return Ok(Err(format!(
            "write {stored} is back in a restore that holds {restored:?}, after a later holder's first snapshot dropped it"
        )));
    }
    Ok(Ok(true))
}

pub fn run(seed: u64) -> Ending {
    in_rounds(
        seed,
        3_000,
        "no holder replaced while unloaded loaded a stored write",
        round,
    )
}
