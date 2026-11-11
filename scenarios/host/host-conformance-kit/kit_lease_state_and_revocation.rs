//! covers = ["S-LOG-06"]
//! route = "dst"
//! fact = "lease state and its revocation"
//!
//! Each node up can say it holds its lease. A holder's lease is revoked, and it says so. From then on it
//! can answer nothing for the actor it held: a write it takes ends typed, and another node, asked once,
//! takes the actor over inside a lease of the revocation, not waiting for the lease to run out.
use super::kit::{Condition, KitActor, Stale, new_actor_holder_and_another, settle, soak, start, up_nodes, verdict};
use crate::Ending;
use crate::sample::request;
use temper_sim::conformance::LeaseState;
use temper_sim::{Failure, Sim};

fn script(sim: &mut Sim<KitActor>, condition: Condition, checks: &mut Stale) -> Result<Result<(), String>, Failure> {
    soak(sim, condition, checks)?;
    let Some((actor, holder, other)) = new_actor_holder_and_another(sim, checks)? else {
        return Ok(Err(
            "no node took a new actor with another node up: nothing tested".to_owned()
        ));
    };
    let up = up_nodes(&sim.world());
    for node in sim.world().nodes() {
        if node.lease_state() != LeaseState::Held {
            return Ok(Err(format!(
                "node {} says its lease is {:?}",
                node.id(),
                node.lease_state()
            )));
        }
    }
    let epoch = sim.world().owner_epoch(&actor);
    let revoked_at_ms = sim.world().elapsed_ms();
    sim.revoke_lease(holder, checks)?;
    let state = sim
        .world()
        .nodes()
        .iter()
        .find(|n| n.id() == holder)
        .map(|n| n.lease_state());
    if state != Some(LeaseState::Revoked) {
        return Ok(Err(format!("node {holder}'s lease was revoked, and it says {state:?}")));
    }
    let on_revoked = checks.id();
    sim.send(holder, &actor, &request("add", on_revoked), checks)?;
    settle(sim, &up, checks, |checks| checks.ended.contains(&on_revoked))?;
    if checks.answered.contains(&on_revoked) && checks.ended_on.get(&on_revoked) == Some(&holder) {
        return Ok(Err(format!(
            "node {holder} answered a write after its lease was revoked"
        )));
    }
    let asked = checks.id();
    sim.send(other, &actor, &request("add", asked), checks)?;
    settle(sim, &up, checks, |checks| checks.ended.contains(&asked))?;
    let took_ms = sim.world().elapsed_ms() - revoked_at_ms;
    let now = sim.world().owner_epoch(&actor);
    if now <= epoch || took_ms >= sim.lease_ms() {
        return Ok(Err(format!(
            "node {holder}'s lease of {} ms was revoked, and {took_ms} ms on, with node {other} asked, the owner epoch went from {epoch:?} to {now:?}",
            sim.lease_ms()
        )));
    }
    let elsewhere = checks.id();
    sim.send(other, &actor, &request("add", elsewhere), checks)?;
    settle(sim, &up, checks, |checks| checks.answered.contains(&elsewhere))?;
    if !checks.answered.contains(&elsewhere) {
        return Ok(Err("a revoked holder's actor was never taken over".to_owned()));
    }
    Ok(Ok(()))
}

pub fn run(seed: u64) -> Ending {
    let condition = Condition::of_seed(seed);
    let mut checks = Stale::default();
    let mut sim = start::<KitActor>(seed, condition, condition.options(6_000));
    let (failure, fact) = match script(&mut sim, condition, &mut checks) {
        Ok(fact) => (None, fact),
        Err(failure) => (Some(failure), Ok(())),
    };
    verdict(&sim, condition, failure, fact)
}
