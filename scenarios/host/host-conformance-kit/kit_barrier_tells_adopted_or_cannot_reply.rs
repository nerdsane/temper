//! covers = ["S-LOG-06"]
//! route = "dst"
//! fact = "for one app, a way to tell that every node has adopted a change or can no longer reply"
//!
//! Nodes 2 and 3 adopt a change. While node 1 holds an actor of the app and has neither adopted it nor
//! lost its lease, the barrier must not settle. Node 1 stalls past its lease and no one claims its
//! actor. The barrier must settle, saying node 1 can no longer reply. Node 1 wakes and takes a write,
//! and its answer must not leave, until it adopts the change itself.
use super::kit::{
    ATTEMPTS, Condition, LEASE_PASSED_MS, is_up, quiesce, run_until, send_from, settle, soak, start, up_nodes, verdict,
    wait_between_tries,
};
use crate::Ending;
use crate::sample::{Sample, request, request_id};
use crate::workload::Writes;
use std::collections::BTreeSet;
use temper_sim::{Event, Failure, Request, Scenario, Schedule, Sim, Step, World};

const APP: &str = "barrier-app";
const ACTOR: &str = "barrier-app/x";
const CHANGE: u64 = 1;
const STALLED: u64 = 1;
const OTHERS: [u64; 2] = [2, 3];
const FIRST: u64 = 1;
const AFTER_THE_BARRIER: u64 = 2;
const AFTER_ADOPTING: u64 = 3;
const BARRIER_WAITS: u32 = 4;

#[derive(Default)]
struct Watch {
    /// Work for another app, so that faults find commits to land on.
    other_app: Option<Writes>,
    /// Writes the node the barrier gave up on finished.
    ended_on_stalled: BTreeSet<u64>,
    answered: BTreeSet<u64>,
    ended: BTreeSet<u64>,
    /// While set, an answer to a run node 1 finished breaks the barrier's word.
    barrier_holds: bool,
}
impl Scenario for Watch {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.other_app.as_mut()?.next(rng)
    }
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Finished {
                node,
                actor,
                body: Some(body),
                ..
            } if *node == STALLED && actor == ACTOR => self.ended_on_stalled.extend(request_id(body)),
            Event::Answered { actor, body, .. } if actor == ACTOR => {
                let Some(id) = request_id(body) else {
                    return Ok(());
                };
                if self.barrier_holds && self.ended_on_stalled.contains(&id) {
                    return Err(format!(
                        "node {STALLED} answered write {id} after the barrier said it could no longer reply"
                    ));
                }
                self.answered.insert(id);
                self.ended.insert(id);
            }
            Event::NotAnswered { actor, body, .. } if actor == ACTOR => self.ended.extend(request_id(body)),
            _ => {}
        }
        Ok(())
    }
}

/// Write `id` from this node, and wait until its caller has heard how it ended.
fn write(sim: &mut Sim<Sample>, from: u64, id: u64, checks: &mut Watch) -> Result<(), Failure> {
    checks.ended.remove(&id);
    if send_from(sim, from, ACTOR, &request("add", id), checks)? {
        let up = up_nodes(&sim.world());
        settle(sim, &up, checks, |checks| checks.ended.contains(&id))?;
    }
    Ok(())
}

/// Write `id` from this node, letting the seed's schedule run between tries, until it is answered.
fn write_until_answered(sim: &mut Sim<Sample>, from: u64, id: u64, checks: &mut Watch) -> Result<bool, Failure> {
    for _ in 0..ATTEMPTS {
        run_until(sim, checks, |_, world| is_up(world, from))?;
        quiesce(sim, checks)?;
        write(sim, from, id, checks)?;
        if checks.answered.contains(&id) {
            return Ok(true);
        }
        wait_between_tries(sim, checks)?;
    }
    Ok(false)
}

fn script(sim: &mut Sim<Sample>, condition: Condition, checks: &mut Watch) -> Result<Result<(), String>, Failure> {
    checks.other_app = Some(Writes::new());
    soak(sim, condition, checks)?;
    checks.other_app = None;
    if !write_until_answered(sim, STALLED, FIRST, checks)? {
        return Ok(Err("the first write was never answered: nothing tested".to_owned()));
    }
    let others: Vec<u64> = OTHERS.into_iter().filter(|node| is_up(&sim.world(), *node)).collect();
    for node in others.iter().copied() {
        sim.adopt_change(node, APP, CHANGE, checks)?;
    }
    if sim.barrier(APP, CHANGE).settled {
        return Ok(Err(format!(
            "the barrier settled with node {STALLED} up, holding the actor, and not having adopted"
        )));
    }
    sim.apply(Step::Pause(STALLED), checks)?;
    for _ in 0..BARRIER_WAITS {
        sim.pass(LEASE_PASSED_MS, &others, checks)?;
        if sim.barrier(APP, CHANGE).settled {
            break;
        }
    }
    let barrier = sim.barrier(APP, CHANGE);
    if !barrier.settled {
        return Ok(Err(format!(
            "node {STALLED} stalled past its lease and the other nodes adopted, and the barrier never settled"
        )));
    }
    if !barrier.cannot_reply.contains(&STALLED) {
        return Ok(Err(format!(
            "the barrier settled and does not say node {STALLED} cannot reply"
        )));
    }
    checks.barrier_holds = true;
    write(sim, STALLED, AFTER_THE_BARRIER, checks)?;
    checks.barrier_holds = false;
    sim.adopt_change(STALLED, APP, CHANGE, checks)?;
    if !write_until_answered(sim, STALLED, AFTER_ADOPTING, checks)? {
        return Ok(Err(
            "once every node had adopted, the app's write was never answered".to_owned()
        ));
    }
    Ok(Ok(()))
}

pub fn run(seed: u64) -> Ending {
    let condition = Condition::of_seed(seed);
    let mut checks = Watch::default();
    let mut sim = start::<Sample>(seed, condition, condition.options(8_000));
    let (failure, fact) = match script(&mut sim, condition, &mut checks) {
        Ok(fact) => (None, fact),
        Err(failure) => (Some(failure), Ok(())),
    };
    verdict(&sim, condition, failure, fact)
}
