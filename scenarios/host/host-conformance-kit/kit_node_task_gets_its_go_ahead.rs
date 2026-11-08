//! covers = ["S-LOG-06"]
//! route = "dst"
//! fact = "a node-local task's go-ahead, and its ask of any actor"
//!
//! A task asks an actor through the transaction, from the node holding it and from another, and gets its
//! go-ahead only once what it journaled is durable: the holder dies at that moment, and the next holder
//! must show it. A replaced holder's task gets no go-ahead from its own stale run.
use super::kit::{
    Condition, KitActor, Stale, StallAt, ask_as_a_task, is_up, new_actor_and_holder, run_until, soak, stall_a_holder,
    start, up_nodes, verdict,
};
use crate::Ending;
use temper_sim::{Failure, Sim, Step, TaskAnswer};

/// Far above any write of a run's, so that a task's row is its own.
const FROM_THE_HOLDER: u64 = 1 << 50;
const FROM_ANOTHER_NODE: u64 = FROM_THE_HOLDER + 1;
const FROM_A_REPLACED_HOLDER: u64 = FROM_THE_HOLDER + 2;

/// A task asks, from this node or the holder, and the holder dies the moment it hears.
fn go_ahead_survives(
    sim: &mut Sim<KitActor>,
    checks: &mut Stale,
    from_holder: bool,
    task: u64,
) -> Result<Result<(), String>, Failure> {
    let Some((actor, holder)) = new_actor_and_holder(sim, checks)? else {
        checks.quiet = false;
        return Ok(Err("no node took a new actor: nothing tested".to_owned()));
    };
    let other = up_nodes(&sim.world()).into_iter().find(|node| *node != holder);
    let asker = if from_holder { Some(holder) } else { other };
    let Some(asker) = asker else {
        checks.quiet = false;
        return Ok(Err("no other node was up: nothing tested".to_owned()));
    };
    let answer = ask_as_a_task(sim, checks, asker, &actor, task)?;
    checks.quiet = false;
    if !matches!(answer, Some(TaskAnswer::GoAhead(_))) {
        return Ok(Err(format!(
            "a task on node {asker} asked the actor node {holder} holds and got {answer:?}, not a go-ahead"
        )));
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
        None => Err("no restore came after the go-ahead: nothing tested".to_owned()),
        Some(held) if !held.contains(&task) => Err(format!(
            "a task got its go-ahead, and the restore after holds only {held:?}"
        )),
        Some(_) => Ok(()),
    })
}

fn script(sim: &mut Sim<KitActor>, condition: Condition, checks: &mut Stale) -> Result<Result<(), String>, Failure> {
    soak(sim, condition, checks)?;
    for (from_holder, task) in [(true, FROM_THE_HOLDER), (false, FROM_ANOTHER_NODE)] {
        let survived = go_ahead_survives(sim, checks, from_holder, task)?;
        if survived.is_err() {
            return Ok(survived);
        }
    }
    if let Some(replaced) = stall_a_holder(sim, checks, StallAt::NothingOpen)?
        && is_up(&sim.world(), replaced.node)
    {
        ask_as_a_task(sim, checks, replaced.node, &replaced.actor, FROM_A_REPLACED_HOLDER)?;
    }
    Ok(Ok(()))
}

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
