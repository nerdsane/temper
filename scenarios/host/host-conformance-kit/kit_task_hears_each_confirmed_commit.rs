//! covers = ["S-LOG-06"]
//! route = "dst"
//! fact = "a node-local task's hearing of each confirmed commit"
//!
//! A task on the holder asks to hear an actor's commits. Each write that is answered, it must have heard,
//! in order. A replaced holder's late write is confirmed by nobody, and the task must not hear it.
use super::kit::{
    Condition, KitActor, Stale, StallAt, new_actor_and_holder, settle, soak, stall_a_holder, start, up_nodes, verdict,
};
use crate::Ending;
use crate::sample::request;
use temper_sim::{Failure, Sim};

const WRITES: usize = 8;
const LISTENER: u64 = 1;
const LISTENER_ON_THE_REPLACED: u64 = 2;

fn script(sim: &mut Sim<KitActor>, condition: Condition, checks: &mut Stale) -> Result<Result<(), String>, Failure> {
    soak(sim, condition, checks)?;
    let Some((actor, holder)) = new_actor_and_holder(sim, checks)? else {
        return Ok(Err("no node took a new actor: nothing tested".to_owned()));
    };
    let up = up_nodes(&sim.world());
    sim.hear_commits(holder, &actor, LISTENER, checks)?;
    for _ in 0..WRITES {
        let id = checks.id();
        sim.send(holder, &actor, &request("add", id), checks)?;
        settle(sim, &up, checks, |checks| checks.answered.contains(&id))?;
        if !checks.answered.contains(&id) {
            return Ok(Err(
                "a write on a quiet holder was never answered: nothing tested".to_owned()
            ));
        }
    }
    checks.quiet = false;
    let heard = checks.commits_heard.get(&LISTENER).map_or(0, Vec::len);
    if heard < WRITES {
        return Ok(Err(format!(
            "{WRITES} commits were confirmed, and the task heard {heard}"
        )));
    }
    soak(sim, condition, checks)?;
    checks.listening_as = Some(LISTENER_ON_THE_REPLACED);
    let replaced = stall_a_holder(sim, checks, StallAt::NothingOpen)?;
    checks.listening_as = None;
    let Some(late) = replaced.and_then(|replaced| replaced.late) else {
        return Ok(Ok(()));
    };
    let heard = checks.commits_heard.get(&LISTENER_ON_THE_REPLACED).map_or(0, Vec::len);
    if checks.stale.contains(&late) && heard > 0 {
        return Ok(Err(format!(
            "a replaced holder's late write {late} was confirmed by nobody, and its task heard {heard} commits"
        )));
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
