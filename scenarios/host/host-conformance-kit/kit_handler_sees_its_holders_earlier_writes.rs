//! covers = ["S-LOG-06"]
//! route = "dst"
//! fact = "each handler seeing its holder's earlier writes before they are durable"
//!
//! A holder's uploads are held back, so nothing it now commits is durable. A write commits, a read runs,
//! and a second write runs, each on what the one before left. Once the uploads go, their answers must
//! show what they saw: a read and a write that were served from durable state alone would have missed the
//! first write, and a move would have been checked against a state other than the one at its position.
use super::kit::{Held, KitActor, RoundResult, Stale, a_held_actor, in_rounds, settle, up_nodes, upload_from};
use crate::Ending;
use crate::sample::request;
use temper_sim::Sim;

fn round(sim: &mut Sim<KitActor>, checks: &mut Stale) -> RoundResult {
    let Some(Held { actor, node, .. }) = a_held_actor(sim, checks, 0)? else {
        return Ok(Ok(false));
    };
    let (first, read, second) = (checks.id(), checks.id(), checks.id());
    for body in [request("add", first), request("read", read), request("add", second)] {
        sim.send(node, &actor, &body, checks)?;
        sim.drive(checks, |step| !upload_from(node, step), |_| false)?;
    }
    if !checks.ended_on.contains_key(&second) {
        return Ok(Err(format!(
            "a holder with its uploads held back never ran write {second}, after write {first} and read {read}"
        )));
    }
    let up = up_nodes(&sim.world());
    sim.drive(checks, |_| true, |_| false)?;
    settle(sim, &up, checks, |checks| {
        checks.ended.contains(&read) && checks.ended.contains(&second)
    })?;
    for (id, what) in [(read, "read"), (second, "write")] {
        let Some(saw) = checks.shown_to_caller(id) else {
            return Ok(Err(format!("with its uploads let go, {what} {id} was never answered")));
        };
        if !saw.contains(&first) {
            return Ok(Err(format!(
                "{what} {id} ran after write {first} on the same holder and saw {saw:?}, without it"
            )));
        }
    }
    Ok(Ok(true))
}

pub fn run(seed: u64) -> Ending {
    in_rounds(seed, 3_000, "no handler ran after a write that was not durable", round)
}
