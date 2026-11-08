//! covers = ["S-LOG-06", "C-09"]
//! route = "dst"
//! fact = "every answered write is in every later restore"
//!
//! Whenever a holder's database is ready after a restore, it holds every write answered from an
//! earlier epoch. At the end every node dies, and fresh holders must still hold them all.
use crate::Ending;
use crate::sample::{Sample, ids, request, request_id};
use crate::workload::{Writes, ending, run_seed};
use std::collections::BTreeMap;
use temper_sim::{Event, FaultKind, Options, Request, Scenario, Schedule, Step, World};

#[derive(Default)]
struct Answered {
    /// The epoch each write committed under, by actor and write.
    committed: BTreeMap<(String, u64), u64>,
    /// What reached a caller, by actor: each write and that epoch.
    answered: BTreeMap<String, BTreeMap<u64, u64>>,
    /// How many restores had an answered write to look for.
    checked: u64,
}

struct Survive {
    writes: Option<Writes>,
    answered: Answered,
}
impl Scenario for Survive {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.writes.as_mut()?.next(rng)
    }
    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        let state = &mut self.answered;
        match event {
            Event::Finished {
                actor,
                epoch,
                body: Some(body),
                ..
            } if body.starts_with(b"add") => {
                if let Some(id) = request_id(body) {
                    state.committed.insert((actor.clone(), id), *epoch);
                }
            }
            Event::Answered { actor, body, .. } if body.starts_with(b"add") => {
                if let Some(id) = request_id(body)
                    && let Some(epoch) = state.committed.get(&(actor.clone(), id))
                {
                    state.answered.entry(actor.clone()).or_default().insert(id, *epoch);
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
                let owed = state.answered.get(actor).into_iter().flatten();
                let mut any = false;
                for (id, answered_in) in owed.filter(|(_, answered_in)| *answered_in < epoch) {
                    any = true;
                    if !held.contains(id) {
                        return Err(format!(
                            "{actor} restored on node {node} at epoch {epoch} without write {id}, answered in epoch {answered_in}"
                        ));
                    }
                }
                state.checked += u64::from(any);
            }
            _ => {}
        }
        Ok(())
    }
    fn done(&self, _: &World<'_>) -> bool {
        self.writes.is_none() && self.answered.checked > 0
    }
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        steps: 5_000,
        ..Options::default()
    };
    under(seed, options, None)
}

/// The fact under these faults, with this kind of fault having to land.
pub fn under(seed: u64, options: Options, must_land: Option<FaultKind>) -> Ending {
    let mut checks = Survive {
        writes: Some(Writes::new()),
        answered: Answered::default(),
    };
    let (mut sim, failure) = run_seed::<Sample>(seed, options, &mut checks);
    if failure.is_some() {
        return ending(&sim, failure, Ok(()));
    }
    // Every node dies, and a read of each actor must restore it.
    checks.writes = None;
    checks.answered.checked = 0;
    for node in [1, 2, 3] {
        if sim.world().nodes().iter().any(|n| n.id() == node) {
            let died = sim.apply(Step::Crash(node), &mut checks);
            if let Err(failure) = died {
                return ending(&sim, Some(failure), Ok(()));
            }
        }
    }
    let actors: Vec<String> = checks.answered.answered.keys().cloned().collect();
    let last = sim.run(&mut Reads {
        checks: &mut checks,
        actors,
        next: 1_000_000,
    });
    let landed = must_land.is_none_or(|kind| sim.landed().contains_key(&kind));
    let result = if checks.answered.answered.is_empty() || !landed {
        Err(format!(
            "{must_land:?} landed {landed}, and no write was answered: nothing tested"
        ))
    } else if checks.answered.checked == 0 {
        Err("no restore looked for an answered write".to_owned())
    } else {
        Ok(())
    };
    ending(&sim, last.err(), result)
}

/// The workload after everyone died: reads, which load each actor.
struct Reads<'a> {
    checks: &'a mut Survive,
    actors: Vec<String>,
    next: u64,
}
impl Scenario for Reads<'_> {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        if self.actors.is_empty() {
            return None;
        }
        self.next += 1;
        let actor = self.actors[rng.choose(self.actors.len())].clone();
        Some(Request {
            actor,
            body: request("read", self.next),
        })
    }
    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        self.checks.heard(event, world)
    }
    fn done(&self, world: &World<'_>) -> bool {
        self.checks.done(world)
    }
}
