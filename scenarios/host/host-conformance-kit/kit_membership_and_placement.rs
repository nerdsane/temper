//! covers = ["S-LOG-06"]
//! route = "dst"
//! fact = "membership and placement"
//!
//! Each node counts every node up as a member and places an actor where it is held. A node that does not
//! hold the actor, asked for it, gets the holder's answer and leaves the owner record as it stood. A node
//! dies for good. Once its lease has run out the others no longer count it, and an actor it held answers
//! from its next holder, where it is then placed.
use super::kit::{
    Condition, KitActor, LEASE_PASSED_MS, Stale, is_up, settle, soak, start, up_nodes, verdict, write_from_elsewhere,
};
use crate::Ending;
use crate::sample::request;
use temper_sim::{Failure, Options, Sim, Step, WIDEST_SKEW_MS};

const LOST_NODE: u64 = 1;
/// `Stale` follows an actor by this start to its name, and its numbers are above any the load uses.
const ACTOR: &str = "held-placed";
const NODES: [u64; 3] = [1, 2, 3];
/// How long the lost node's record can run from its last renewal: a clock that creeps ahead is up to four
/// thirds of a lease ahead when it renews, on top of the lease, and a skew can be on either clock.
const RECORD_PASSED_MS: u64 = 2 * LEASE_PASSED_MS + 2 * WIDEST_SKEW_MS;

fn script(sim: &mut Sim<KitActor>, condition: Condition, checks: &mut Stale) -> Result<Result<(), String>, Failure> {
    for node in NODES {
        let members = sim.membership(node);
        if members != NODES {
            return Ok(Err(format!(
                "node {node} counts {members:?} as members, with all of {NODES:?} up"
            )));
        }
    }
    let up = up_nodes(&sim.world());
    let first = checks.id();
    sim.send(LOST_NODE, ACTOR, &request("add", first), checks)?;
    settle(sim, &up, checks, |checks| checks.answered.contains(&first))?;
    let Some(holder) = checks.holder(ACTOR).filter(|_| checks.answered.contains(&first)) else {
        return Ok(Err(
            "the actor's first write was never answered: nothing tested".to_owned()
        ));
    };
    for node in NODES {
        let placed = sim.placement(node, ACTOR);
        if placed != Some(holder) {
            return Ok(Err(format!(
                "node {node} places the actor on {placed:?}, and it is on {holder}"
            )));
        }
    }
    let epoch = sim.world().owner_epoch(ACTOR);
    for asker in NODES.into_iter().filter(|node| *node != holder) {
        let asked = checks.id();
        sim.send(asker, ACTOR, &request("add", asked), checks)?;
        settle(sim, &up, checks, |checks| checks.ended.contains(&asked))?;
        let now = sim.world().owner_epoch(ACTOR);
        if now != epoch {
            return Ok(Err(format!(
                "node {asker} was asked for an actor node {holder} holds, and the owner epoch went from {epoch:?} to {now:?}"
            )));
        }
        let ran_on = checks.ended_on.get(&asked).copied();
        if !checks.answered.contains(&asked) || ran_on != Some(holder) {
            return Ok(Err(format!(
                "node {asker} was asked for an actor node {holder} holds: it ran on {ran_on:?}, answered: {}",
                checks.answered.contains(&asked)
            )));
        }
    }
    soak(sim, condition, checks)?;
    checks.quiet = true;
    if is_up(&sim.world(), LOST_NODE) {
        sim.apply(Step::Crash(LOST_NODE), checks)?;
    }
    let others: Vec<u64> = NODES.into_iter().filter(|node| *node != LOST_NODE).collect();
    sim.pass(RECORD_PASSED_MS, &others, checks)?;
    for node in others.iter().copied().filter(|node| is_up(&sim.world(), *node)) {
        let members = sim.membership(node);
        if members.contains(&LOST_NODE) {
            return Ok(Err(format!(
                "node {node} still counts {LOST_NODE} as a member past its lease: {members:?}"
            )));
        }
    }
    if write_from_elsewhere(sim, checks, ACTOR, LOST_NODE)?.is_none() {
        return Ok(Err(format!(
            "node {LOST_NODE} was lost, and no other node answered for its actor"
        )));
    }
    let holder = checks.holder(ACTOR);
    for node in up_nodes(&sim.world()) {
        let placed = sim.placement(node, ACTOR);
        if placed != holder {
            return Ok(Err(format!(
                "the actor moved to {holder:?}, and node {node} places it on {placed:?}"
            )));
        }
    }
    Ok(Ok(()))
}

pub fn run(seed: u64) -> Ending {
    let condition = Condition::of_seed(seed);
    let options = Options {
        stay_dead: vec![LOST_NODE],
        ..condition.options(8_000)
    };
    let mut checks = Stale::default();
    let mut sim = start::<KitActor>(seed, condition, options);
    let (failure, fact) = match script(&mut sim, condition, &mut checks) {
        Ok(fact) => (None, fact),
        Err(failure) => (Some(failure), Ok(())),
    };
    verdict(&sim, condition, failure, fact)
}
