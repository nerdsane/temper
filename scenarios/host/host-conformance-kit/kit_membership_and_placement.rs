//! covers = ["S-LOG-06"]
//! route = "dst"
//! fact = "membership and placement"
//!
//! Each node counts every node up as a member and places an actor where it is held. A node dies for good.
//! Once its lease has run out the others no longer count it, and an actor it held is placed on its next
//! holder once one has taken it.
use super::kit::{Asks, Condition, KitActor, LEASE_PASSED_MS, is_up, run_through, settle, start, up_nodes, verdict};
use crate::Ending;
use crate::sample::request;
use crate::workload::Writes;
use temper_sim::{Failure, Options, Sim, Step, WIDEST_SKEW_MS};

const LOST_NODE: u64 = 1;
const ACTOR: &str = "placed";
const NODES: [u64; 3] = [1, 2, 3];
/// How long the lost node's record can run from its last renewal: a clock that creeps ahead is up to four
/// thirds of a lease ahead when it renews, on top of the lease, and a skew can be on either clock.
const RECORD_PASSED_MS: u64 = 2 * LEASE_PASSED_MS + 2 * WIDEST_SKEW_MS;

fn script(sim: &mut Sim<KitActor>, condition: Condition, checks: &mut Asks) -> Result<Result<(), String>, Failure> {
    for node in NODES {
        let members = sim.membership(node);
        if members != NODES {
            return Ok(Err(format!(
                "node {node} counts {members:?} as members, with all of {NODES:?} up"
            )));
        }
    }
    let up = up_nodes(&sim.world());
    sim.send(LOST_NODE, ACTOR, &request("add", 1), checks)?;
    settle(sim, &up, checks, |checks| checks.answered.contains_key(&1))?;
    let holder = checks.holders.get(ACTOR).copied();
    for node in NODES {
        let placed = sim.placement(node, ACTOR);
        if placed != holder {
            return Ok(Err(format!(
                "node {node} places the actor on {placed:?}, and it is on {holder:?}"
            )));
        }
    }
    checks.load = Some(Writes::new());
    run_through(sim, condition, checks)?;
    checks.load = None;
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
    let Some(asker) = others.iter().copied().find(|node| is_up(&sim.world(), *node)) else {
        return Ok(Ok(()));
    };
    sim.send(asker, ACTOR, &request("add", 2), checks)?;
    settle(sim, &others, checks, |checks| checks.answered.contains_key(&2))?;
    let (holder, placed) = (checks.holders.get(ACTOR).copied(), sim.placement(asker, ACTOR));
    if checks.answered.contains_key(&2) && placed != holder {
        return Ok(Err(format!(
            "the actor moved to {holder:?}, and node {asker} places it on {placed:?}"
        )));
    }
    Ok(Ok(()))
}

pub fn run(seed: u64) -> Ending {
    let condition = Condition::of_seed(seed);
    let options = Options {
        stay_dead: vec![LOST_NODE],
        ..condition.options(8_000)
    };
    let mut checks = Asks::default();
    let mut sim = start::<KitActor>(seed, condition, options);
    let (failure, fact) = match script(&mut sim, condition, &mut checks) {
        Ok(fact) => (None, fact),
        Err(failure) => (Some(failure), Ok(())),
    };
    verdict(&sim, condition, failure, fact)
}
