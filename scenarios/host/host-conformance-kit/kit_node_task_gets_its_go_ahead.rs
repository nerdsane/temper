//! covers = ["S-LOG-06"]
//! route = "dst"
//! fact = "a node-local task's go-ahead, and its ask of any actor"
//!
//! Code on a node asks an actor through the transaction, from the node holding it and from another, as
//! work outside any handler does to journal. Its answer is its go-ahead, so what it journaled must be
//! durable by then: the go-ahead waits while the holder's upload is held back, the holder dies the moment
//! it comes, and the next holder must show it. A replaced holder's task gets no go-ahead from its own
//! stale run, which the shared checks fail on the transition it does.
use super::kit::{
    ATTEMPTS, Condition, KitActor, RoundResult, Stale, StallAt, ask_from_a_node, is_up, new_actor_and_holder,
    run_until, settle, soak, stall_a_holder, start, up_nodes, upload_from, verdict, wait_between_tries,
};
use crate::Ending;
use crate::sample::request;
use temper_sim::{Failure, Sim, Step};

/// Far above any write of a run's, so that a task's row is its own.
const FROM_THE_HOLDER: u64 = 1 << 50;
const FROM_ANOTHER_NODE: u64 = FROM_THE_HOLDER + ATTEMPTS as u64;
const FROM_A_REPLACED_HOLDER: u64 = FROM_ANOTHER_NODE + ATTEMPTS as u64;

/// A task asks, from this node or the holder, and the holder dies the moment it hears. Says whether it
/// came to that: a fault may have the task told its ask went nowhere, and it asks again.
fn go_ahead_survives(sim: &mut Sim<KitActor>, checks: &mut Stale, from_holder: bool, task: u64) -> RoundResult {
    let Some((actor, holder)) = new_actor_and_holder(sim, checks)? else {
        checks.quiet = false;
        return Ok(Ok(false));
    };
    let other = up_nodes(&sim.world()).into_iter().find(|node| *node != holder);
    let asker = if from_holder { Some(holder) } else { other };
    let Some(asker) = asker else {
        checks.quiet = false;
        return Ok(Ok(false));
    };
    sim.send(asker, &actor, &request("add", task), checks)?;
    sim.drive(checks, |step| !upload_from(holder, step), |_| false)?;
    if checks.answered.contains(&task) {
        checks.quiet = false;
        // A fault can hand the actor on, and its next holder's uploads are not the ones held back.
        if checks.ended_on.get(&task) != Some(&holder) {
            return Ok(Ok(false));
        }
        return Ok(Err(format!(
            "code on node {asker} got its go-ahead from node {holder} before what it journaled was in the bucket"
        )));
    }
    let up = up_nodes(&sim.world());
    settle(sim, &up, checks, |checks| checks.ended.contains(&task))?;
    checks.quiet = false;
    if !checks.answered.contains(&task) {
        return Ok(Ok(false));
    }
    if is_up(&sim.world(), holder) {
        sim.apply(Step::Crash(holder), checks)?;
    }
    checks.restored_rows.remove(&actor);
    checks.ask(Some(actor.clone()));
    let restored = run_until(sim, checks, |checks, _| checks.restored_rows.contains_key(&actor));
    checks.ask(None);
    restored?;
    Ok(match checks.restored_rows.get(&actor) {
        None => Ok(false),
        Some(held) if !held.contains(&task) => Err(format!(
            "a task got its go-ahead, and the restore after holds only {held:?}"
        )),
        Some(_) => Ok(true),
    })
}

fn script(sim: &mut Sim<KitActor>, condition: Condition, checks: &mut Stale) -> Result<Result<(), String>, Failure> {
    soak(sim, condition, checks)?;
    for (from_holder, first_task) in [(true, FROM_THE_HOLDER), (false, FROM_ANOTHER_NODE)] {
        let mut tested = false;
        for task in first_task..first_task + ATTEMPTS as u64 {
            match go_ahead_survives(sim, checks, from_holder, task)? {
                Ok(got_there) => tested = got_there,
                Err(found) => return Ok(Err(found)),
            }
            if tested {
                break;
            }
            wait_between_tries(sim, checks)?;
        }
        if !tested {
            return Ok(Err(format!(
                "no task got a go-ahead with its holder dying after, from_holder {from_holder}: nothing tested"
            )));
        }
    }
    if let Some(replaced) = stall_a_holder(sim, checks, StallAt::NothingOpen)?
        && is_up(&sim.world(), replaced.node)
    {
        ask_from_a_node(sim, checks, replaced.node, &replaced.actor, FROM_A_REPLACED_HOLDER)?;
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
