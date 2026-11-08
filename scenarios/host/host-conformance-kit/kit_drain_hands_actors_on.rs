//! covers = ["S-LOG-06"]
//! route = "dst"
//! fact = "drain"
//!
//! A holder is drained. It lets go of its actors and takes no new ones. Another node serves the actor it
//! held, with everything that was answered there, and a new actor asked for on the drained node lands
//! elsewhere.
use super::kit::{Condition, KitActor, Stale, new_actor_and_holder, settle, soak, start, up_nodes, verdict};
use crate::Ending;
use crate::sample::request;
use temper_sim::{Failure, Sim, World};

const NEW_ACTOR: &str = "held-after-the-drain";

fn holds(world: &World<'_>, node: u64, actor: &str) -> bool {
    let view = world.nodes().into_iter().find(|n| n.id() == node);
    view.is_some_and(|view| view.actors().iter().any(|a| a == actor))
}

fn script(sim: &mut Sim<KitActor>, condition: Condition, checks: &mut Stale) -> Result<Result<(), String>, Failure> {
    soak(sim, condition, checks)?;
    let Some((actor, holder)) = new_actor_and_holder(sim, checks)? else {
        return Ok(Err("no node took a new actor: nothing tested".to_owned()));
    };
    let up = up_nodes(&sim.world());
    let Some(other) = up.iter().copied().find(|node| *node != holder) else {
        return Ok(Err("no other node was up: nothing tested".to_owned()));
    };
    let others: Vec<u64> = up.iter().copied().filter(|node| *node != holder).collect();
    sim.drain(holder, checks)?;
    for _ in 0..DRAIN_TICKS {
        if !holds(&sim.world(), holder, &actor) {
            break;
        }
        sim.pass(DRAIN_TICK_MS, &up, checks)?;
    }
    if holds(&sim.world(), holder, &actor) {
        return Ok(Err(format!("node {holder} was drained and still holds {actor}")));
    }
    let after = checks.id();
    sim.send(other, &actor, &request("add", after), checks)?;
    settle(sim, &others, checks, |checks| checks.answered.contains(&after))?;
    if !checks.answered.contains(&after) {
        return Ok(Err(format!(
            "{actor} was never served again after node {holder} drained"
        )));
    }
    if checks.ended_on.get(&after) == Some(&holder) {
        return Ok(Err(format!("drained node {holder} ran a write of {actor}")));
    }
    let new_write = checks.id();
    sim.send(other, NEW_ACTOR, &request("add", new_write), checks)?;
    settle(sim, &others, checks, |checks| checks.answered.contains(&new_write))?;
    if checks.holder(NEW_ACTOR) == Some(holder) {
        return Ok(Err(format!("drained node {holder} took a new actor")));
    }
    Ok(Ok(()))
}

const DRAIN_TICKS: usize = 120;
const DRAIN_TICK_MS: u64 = 500;

pub fn run(seed: u64) -> Ending {
    let condition = Condition::of_seed(seed);
    let mut checks = Stale::default();
    let mut sim = start::<KitActor>(seed, condition.options(6_000));
    let (failure, fact) = match script(&mut sim, condition, &mut checks) {
        Ok(fact) => (None, fact),
        Err(failure) => (Some(failure), Ok(())),
    };
    verdict(&sim, condition, failure, fact)
}
