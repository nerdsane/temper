//! covers = ["S-LOG-06"]
//! route = "dst"
//! fact = "every answered write is in every later restore"
//!
//! Whenever a holder's database is ready after a restore, it holds every write answered from an
//! earlier epoch. At the end every node dies, and fresh holders must still hold them all. A reply
//! whose write never landed fails here, whatever made it not land.
use super::kit::{Condition, is_up, run_through, run_until, start, verdict};
use crate::Ending;
use crate::sample::{Sample, ids, request, request_id};
use crate::workload::Writes;
use std::collections::BTreeMap;
use temper_sim::{Event, Failure, Request, Scenario, Schedule, Sim, Step, World};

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
            Event::Restored { node, actor, epoch } => {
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

fn script(sim: &mut Sim<Sample>, condition: Condition, checks: &mut Survive) -> Result<(), Failure> {
    run_through(sim, condition, checks)?;
    checks.writes = None;
    checks.checked = 0;
    for node in [1, 2, 3] {
        if is_up(&sim.world(), node) {
            sim.apply(Step::Crash(node), checks)?;
        }
    }
    run_until(sim, checks, |checks, _| checks.checked > 0).map(|_| ())
}

pub fn run(seed: u64) -> Ending {
    let condition = Condition::of_seed(seed);
    let mut checks = Survive {
        writes: Some(Writes::new()),
        ..Survive::default()
    };
    let mut sim = start::<Sample>(seed, condition, condition.options(8_000));
    let failure = script(&mut sim, condition, &mut checks).err();
    let fact = if checks.answered.is_empty() {
        Err("no write was answered: nothing tested".to_owned())
    } else if checks.checked == 0 {
        Err("after every node died, no restore looked for an answered write".to_owned())
    } else {
        Ok(())
    };
    verdict(&sim, condition, failure, fact)
}
