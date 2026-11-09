//! covers = ["S-LOG-06"]
//! route = "dst"
//! fact = "every answered write is in every later restore"
//!
//! Whenever a holder's database is ready after a restore, it holds every write answered from an
//! earlier epoch. A write's answer waits while its upload is held back, since a restore then would not
//! hold it. At the end every node dies, and fresh holders must still hold them all. A reply whose write
//! never landed fails here, whatever made it not land.
use super::kit::{
    ATTEMPTS, Condition, is_up, quiesce, run_through, run_until, settle, start, upload_from, verdict,
    wait_between_tries,
};
use crate::Ending;
use crate::sample::{Sample, ids, request, request_id};
use crate::workload::Writes;
use std::collections::BTreeMap;
use temper_sim::{Event, Failure, Request, Scenario, Schedule, Sim, Step, World};

const HELD_BACK: &str = "held-back";
/// A try's first write, and the one whose upload is held back.
const FIRST: u64 = 1;
const UPLOAD_HELD: u64 = 1_000;

#[derive(Default)]
struct Survive {
    writes: Option<Writes>,
    next_read: u64,
    /// The epoch each write ended under, by actor and write.
    ended_in: BTreeMap<(String, u64), u64>,
    /// What reached a caller, by actor: each write and that epoch.
    answered: BTreeMap<String, BTreeMap<u64, u64>>,
    /// How many restores had an answered write to look for.
    checked: u64,
    /// The node that restored each actor last.
    holders: BTreeMap<String, u64>,
}
impl Survive {
    fn was_answered(&self, actor: &str, id: u64) -> bool {
        self.answered.get(actor).is_some_and(|writes| writes.contains_key(&id))
    }
}
impl Scenario for Survive {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        if let Some(writes) = &mut self.writes {
            return writes.next(rng);
        }
        let actors: Vec<&String> = self.answered.keys().collect();
        let actor = (!actors.is_empty()).then(|| actors[rng.choose(actors.len())].clone())?;
        self.next_read += 1;
        Some(Request {
            actor,
            body: request("read", self.next_read),
        })
    }
    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        match event {
            Event::Finished {
                actor,
                epoch,
                body: Some(body),
                ..
            } if body.starts_with(b"add") => {
                if let Some(id) = request_id(body) {
                    self.ended_in.insert((actor.clone(), id), *epoch);
                }
            }
            Event::Answered { actor, body, .. } if body.starts_with(b"add") => {
                if let Some(id) = request_id(body)
                    && let Some(epoch) = self.ended_in.get(&(actor.clone(), id))
                {
                    self.answered.entry(actor.clone()).or_default().insert(id, *epoch);
                }
            }
            Event::Restored { node, actor, epoch, .. } => {
                self.holders.insert(actor.clone(), *node);
                let Some(view) = world.nodes().into_iter().find(|n| n.id() == *node) else {
                    return Ok(());
                };
                let Some(rows) = view.rows(actor, b"row/")? else {
                    return Ok(());
                };
                let held = ids(&rows);
                let owed = self.answered.get(actor).into_iter().flatten();
                let mut any = false;
                for (id, answered_in) in owed.filter(|(_, answered_in)| *answered_in < epoch) {
                    any = true;
                    if !held.contains(id) {
                        return Err(format!(
                            "{actor} restored on node {node} at epoch {epoch} without write {id}, answered in epoch {answered_in}"
                        ));
                    }
                }
                self.checked += u64::from(any);
            }
            _ => {}
        }
        Ok(())
    }
    fn done(&self, _: &World<'_>) -> bool {
        self.checked > 0
    }
}

/// A quiet holder takes a write with what it uploads held back. Its answer must wait, since a restore now
/// would not hold it, and must come once the upload goes.
fn answer_waits_for_its_upload(sim: &mut Sim<Sample>, checks: &mut Survive) -> Result<Result<(), String>, Failure> {
    for attempt in 0..ATTEMPTS as u64 {
        let up = quiesce(sim, checks)?;
        let first = FIRST + attempt;
        if let Some(asker) = up.first().copied() {
            sim.send(asker, HELD_BACK, &request("add", first), checks)?;
            settle(sim, &up, checks, |checks| checks.was_answered(HELD_BACK, first))?;
        }
        let holder = checks.holders.get(HELD_BACK).copied().filter(|node| up.contains(node));
        if let (true, Some(holder)) = (checks.was_answered(HELD_BACK, first), holder) {
            return answer_waits_on(sim, checks, &up, holder);
        }
        wait_between_tries(sim, checks)?;
    }
    Ok(Err("a quiet holder never answered a write: nothing tested".to_owned()))
}

fn answer_waits_on(
    sim: &mut Sim<Sample>,
    checks: &mut Survive,
    up: &[u64],
    holder: u64,
) -> Result<Result<(), String>, Failure> {
    sim.send(holder, HELD_BACK, &request("add", UPLOAD_HELD), checks)?;
    sim.drive(checks, |step| !upload_from(holder, step), |_| false)?;
    if checks.was_answered(HELD_BACK, UPLOAD_HELD) {
        return Ok(Err(format!(
            "write {UPLOAD_HELD} was answered with its upload held back, so a restore now would not hold it"
        )));
    }
    sim.drive(checks, |_| true, |_| false)?;
    settle(sim, up, checks, |checks| checks.was_answered(HELD_BACK, UPLOAD_HELD))?;
    if !checks.was_answered(HELD_BACK, UPLOAD_HELD) {
        return Ok(Err(format!(
            "with its upload let go, write {UPLOAD_HELD} was never answered"
        )));
    }
    Ok(Ok(()))
}

fn script(sim: &mut Sim<Sample>, condition: Condition, checks: &mut Survive) -> Result<Result<(), String>, Failure> {
    run_through(sim, condition, checks)?;
    let waited = answer_waits_for_its_upload(sim, checks)?;
    if waited.is_err() {
        return Ok(waited);
    }
    checks.writes = None;
    checks.checked = 0;
    for node in [1, 2, 3] {
        if is_up(&sim.world(), node) {
            sim.apply(Step::Crash(node), checks)?;
        }
    }
    run_until(sim, checks, |checks, _| checks.checked > 0)?;
    Ok(Ok(()))
}

pub fn run(seed: u64) -> Ending {
    let condition = Condition::of_seed(seed);
    let mut checks = Survive {
        writes: Some(Writes::new()),
        ..Survive::default()
    };
    let mut sim = start::<Sample>(seed, condition, condition.options(8_000));
    let (failure, waited) = match script(&mut sim, condition, &mut checks) {
        Ok(waited) => (None, waited),
        Err(failure) => (Some(failure), Ok(())),
    };
    let fact = waited.and_then(|()| {
        if checks.answered.is_empty() {
            Err("no write was answered: nothing tested".to_owned())
        } else if checks.checked == 0 {
            Err("after every node died, no restore looked for an answered write".to_owned())
        } else {
            Ok(())
        }
    });
    verdict(&sim, condition, failure, fact)
}
