//! covers = ["S-LOG-06"]
//! route = "dst"
//! fact = "all or nothing, in the actor's local transaction, so that a write restored while the fence drops its send still has its message sent, from its commit, by the holder that restored it"
//!
//! A replaced holder's late write keeps a message in its commit, with a timer that sends it until its
//! receiver says it has it, and also hands it to the host's send. The fence drops what that holder sends.
//! The write comes back in a restore, with no failure and with the next holder failing first. The holder
//! that restored it must send the message from the commit. Each message has a new target, so that no
//! earlier holder of its target stands in its way.
use super::kit::{
    KitActor, LateWrite, Next, RoundResult, Stale, a_late_write, arrive, in_both_cases, in_rounds, settle, up_nodes,
};
use crate::Ending;
use temper_sim::Sim;

fn target(id: u64) -> String {
    format!("target-kept-{id}")
}
fn arrived(checks: &Stale, id: u64, from: &str) -> bool {
    let bodies = checks.arrived.get(&target(id));
    bodies.is_some_and(|bodies| bodies.contains(&arrive(id, from)))
}

fn case(sim: &mut Sim<KitActor>, checks: &mut Stale, next: Next) -> RoundResult {
    let kept = |id: u64, me: &str| format!("kept {id} {} {me}", target(id)).into_bytes();
    let Some(LateWrite { actor, late, .. }) = a_late_write(sim, checks, next, kept)? else {
        return Ok(Ok(false));
    };
    if !checks
        .restored_rows
        .get(&actor)
        .is_some_and(|rows| rows.contains(&late))
    {
        return Ok(Ok(false));
    }
    let up = up_nodes(&sim.world());
    settle(sim, &up, checks, |checks| arrived(checks, late, &actor))?;
    if !arrived(checks, late, &actor) {
        return Ok(Err(format!(
            "{next:?}: write {late} of {actor} was restored while the fence dropped its send, and its message was never sent"
        )));
    }
    Ok(Ok(true))
}

pub fn run(seed: u64) -> Ending {
    in_rounds(
        seed,
        3_000,
        "no late write was restored in both cases",
        |sim, checks| in_both_cases(sim, checks, case),
    )
}
