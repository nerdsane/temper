//! covers = ["S-LOG-06"]
//! route = "dst"
//! fact = "unload or pin"
//!
//! A pinned actor stays loaded long past its idle time. An unloaded one is gone at once, and the next
//! request brings it back with all it had.
use super::kit::{Condition, KitActor, Stale, new_actor_and_holder, settle, soak, start, up_nodes, verdict};
use crate::Ending;
use crate::sample::request;
use temper_sim::{Failure, Options, Sim, World};

const IDLE_MS: u64 = 5_000;
const LONG_PAST_IDLE_MS: u64 = 30_000;
const UNLOAD_TICKS: usize = 8;
const UNLOAD_TICK_MS: u64 = 100;

fn holds(world: &World<'_>, node: u64, actor: &str) -> bool {
    let view = world.nodes().into_iter().find(|n| n.id() == node);
    view.is_some_and(|view| view.actors().iter().any(|a| a == actor))
}

fn script(sim: &mut Sim<KitActor>, condition: Condition, checks: &mut Stale) -> Result<Result<(), String>, Failure> {
    soak(sim, condition, checks)?;
    let Some((pinned, holder)) = new_actor_and_holder(sim, checks)? else {
        return Ok(Err("no node took a new actor: nothing tested".to_owned()));
    };
    let up = up_nodes(&sim.world());
    sim.pin(holder, &pinned, checks)?;
    sim.pass(LONG_PAST_IDLE_MS, &up, checks)?;
    if !holds(&sim.world(), holder, &pinned) {
        return Ok(Err(format!(
            "node {holder} pinned {pinned} and let it go when it went idle"
        )));
    }
    sim.unload(holder, &pinned, checks)?;
    for _ in 0..UNLOAD_TICKS {
        if !holds(&sim.world(), holder, &pinned) {
            break;
        }
        sim.pass(UNLOAD_TICK_MS, &up, checks)?;
    }
    if holds(&sim.world(), holder, &pinned) {
        return Ok(Err(format!(
            "node {holder} was told to unload {pinned} and still holds it"
        )));
    }
    let after = checks.id();
    checks.restored_rows.remove(&pinned);
    sim.send(holder, &pinned, &request("add", after), checks)?;
    settle(sim, &up, checks, |checks| checks.answered.contains(&after))?;
    if !checks.answered.contains(&after) {
        return Ok(Err(format!("{pinned} never served again after it was unloaded")));
    }
    Ok(Ok(()))
}

pub fn run(seed: u64) -> Ending {
    let condition = Condition::of_seed(seed);
    let options = Options {
        idle_ms: IDLE_MS,
        ..condition.options(6_000)
    };
    let mut checks = Stale::default();
    let mut sim = start::<KitActor>(seed, condition, options);
    let (failure, fact) = match script(&mut sim, condition, &mut checks) {
        Ok(fact) => (None, fact),
        Err(failure) => (Some(failure), Ok(())),
    };
    verdict(&sim, condition, failure, fact)
}
