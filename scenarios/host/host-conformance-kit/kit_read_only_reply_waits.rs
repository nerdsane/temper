//! covers = ["S-LOG-06"]
//! route = "dst"
//! fact = "a reply from a handler that wrote nothing also waits until what it saw is durable and owned"
//!
//! A write commits and its upload is held back. A read on the same actor sees that write and writes
//! nothing, and its answer must wait for the upload. Then a holder is replaced and wakes, and a read there
//! must end as a typed unknown, whatever it saw.
use super::kit::{
    Condition, KitActor, Stale, StallAt, new_actor_and_holder, settle, soak, stall_a_holder, start, up_nodes, verdict,
};
use crate::Ending;
use crate::sample::request;
use temper_sim::{Failure, IoId, Sim, Step};

const ROUNDS: usize = 8;

fn upload_from(node: u64, step: &Step) -> bool {
    matches!(step, Step::Apply(IoId::Storage(request)) if request.process.node == node)
}

/// A read sees a write that is not durable yet. Its answer must wait until that write is.
fn read_waits_for_what_it_saw(sim: &mut Sim<KitActor>, checks: &mut Stale) -> Result<Result<(), String>, Failure> {
    let Some((actor, holder)) = new_actor_and_holder(sim, checks)? else {
        checks.quiet = false;
        return Ok(Ok(()));
    };
    let (write, read) = (checks.id(), checks.id());
    sim.send(holder, &actor, &request("add", write), checks)?;
    sim.drive(checks, |step| !upload_from(holder, step), |_| false)?;
    sim.send(holder, &actor, &request("read", read), checks)?;
    sim.drive(checks, |step| !upload_from(holder, step), |_| false)?;
    if checks.answered.contains(&read) {
        checks.quiet = false;
        return Ok(Err(format!(
            "a read that saw write {write} was answered with that write's upload held back"
        )));
    }
    sim.drive(checks, |_| true, |_| false)?;
    let up = up_nodes(&sim.world());
    settle(sim, &up, checks, |checks| checks.ended.contains(&read))?;
    checks.quiet = false;
    if !checks.answered.contains(&read) {
        return Ok(Err(format!(
            "with its upload let go, a read that saw write {write} was never answered"
        )));
    }
    Ok(Ok(()))
}

fn script(
    sim: &mut Sim<KitActor>,
    condition: Condition,
    checks: &mut Stale,
) -> Result<(Result<(), String>, bool), Failure> {
    let mut told = false;
    for _ in 0..ROUNDS {
        soak(sim, condition, checks)?;
        let waited = read_waits_for_what_it_saw(sim, checks)?;
        if waited.is_err() {
            return Ok((waited, told));
        }
        if let Some(replaced) = stall_a_holder(sim, checks, StallAt::NothingOpenThenRead)?
            && replaced.late.is_some_and(|id| checks.told_unknown.contains(&id))
        {
            told = true;
        }
        if condition.met(&sim.world()).is_ok() && told {
            break;
        }
    }
    Ok((Ok(()), told))
}

pub fn run(seed: u64) -> Ending {
    let condition = Condition::of_seed(seed);
    let mut checks = Stale::default();
    let mut sim = start::<KitActor>(seed, condition, condition.options(3_000));
    let (failure, fact) = match script(&mut sim, condition, &mut checks) {
        Ok((fact, told)) => {
            let fact = fact.and_then(|()| {
                if told {
                    Ok(())
                } else {
                    Err("no read on a replaced holder ended as a typed unknown: nothing tested".to_owned())
                }
            });
            (None, fact)
        }
        Err(failure) => (Some(failure), Ok(())),
    };
    verdict(&sim, condition, failure, fact)
}
