//! covers = ["S-LOG-06"]
//! route = "dst"
//! fact = "a reply from a handler that wrote nothing waits until what it read is durable, over a write a takeover then loses"
//!
//! A write commits with its upload held back, and a read on the same holder sees it. The holder stalls
//! with the upload still on its way, and the next holder takes the actor without that write. Whatever
//! comes of the holder when it wakes, the read's caller must not have been told of a write that is gone.
use super::kit::{Held, KitActor, RoundResult, Stale, a_held_actor, in_rounds, settle, stall, up_nodes, upload_from};
use crate::Ending;
use crate::sample::request;
use temper_sim::{Sim, Step};

fn round(sim: &mut Sim<KitActor>, checks: &mut Stale) -> RoundResult {
    let Some(held) = a_held_actor(sim, checks, 1)? else {
        return Ok(Ok(false));
    };
    let Held {
        actor, node, others, ..
    } = held.clone();
    let (lost, read, after) = (checks.id(), checks.id(), checks.id());
    for body in [request("add", lost), request("read", read)] {
        sim.send(node, &actor, &body, checks)?;
        sim.drive(checks, |step| !upload_from(node, step), |_| false)?;
    }
    if !checks.ended_on.contains_key(&read) && !checks.answered.contains(&read) {
        return Ok(Ok(false));
    }
    stall(sim, checks, &held)?;
    sim.send(others[0], &actor, &request("add", after), checks)?;
    settle(sim, &others, checks, |checks| checks.answered.contains(&after))?;
    let Some(next_saw) = checks.shown_to_caller(after) else {
        return Ok(Ok(false));
    };
    if next_saw.contains(&lost) {
        return Ok(Ok(false));
    }
    sim.apply(Step::Resume(node), checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    let up = up_nodes(&sim.world());
    settle(sim, &up, checks, |checks| checks.ended.contains(&read))?;
    if !checks.ended.contains(&read) {
        return Ok(Err(format!(
            "read {read} on a holder that was replaced never heard how it ended"
        )));
    }
    if checks.shown_to_caller(read).is_some_and(|saw| saw.contains(&lost)) {
        return Ok(Err(format!(
            "read {read}'s caller was told of write {lost}, and a takeover lost it: the next holder saw {next_saw:?}"
        )));
    }
    Ok(Ok(true))
}

pub fn run(seed: u64) -> Ending {
    in_rounds(seed, 3_000, "no takeover lost a write a read had seen", round)
}
