//! covers = ["S-LOG-06", "C-09"]
//! route = "dst"
//! fact = "every answered write is in every later restore, and a reply waits until everything its handler read is durable"
//!
//! Whenever a holder's database is ready after a restore, it holds every write that a reply from an
//! earlier epoch showed, whether its handler wrote it or only read it. At the end every node dies, and a
//! fresh holder of every actor must still hold them all. Faults stay on as they come back, and any actor
//! not back by the end of the run gets its last look with them over. This runs under the seed's faults, and
//! then on a script in which a handler reads a write and its holder dies, so that a restore surely looks
//! for one.
use super::scripted::{ACTOR, held_by_node_1, lease_runs_out};
use crate::Ending;
use crate::sample::{Sample, ids_in_reply, request, written};
use crate::workload::{Writes, ending, folded, run_seed};
use std::collections::{BTreeMap, BTreeSet};
use temper_sim::{Event, Failure, Options, Request, Scenario, Schedule, Sim, Step, World};

/// How many times, with the faults over, a read goes to an actor that has not come back.
const LAST_LOOKS: u64 = 3;

#[derive(Default)]
struct Shown {
    /// The epoch each request last ran under, by actor and request.
    ran_in: BTreeMap<(String, Vec<u8>), u64>,
    /// What reached a caller, by actor: each write and the first epoch whose reply showed it.
    shown: BTreeMap<String, BTreeMap<u64, u64>>,
    /// Restores that had a write to look for, and the actors they were of.
    checked: u64,
    restored: BTreeSet<String>,
}

struct Survive {
    writes: Option<Writes>,
    state: Shown,
}
impl Scenario for Survive {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.writes.as_mut()?.next(rng)
    }
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        let state = &mut self.state;
        match event {
            Event::Finished {
                actor,
                epoch,
                body: Some(body),
                ..
            } => {
                state.ran_in.insert((actor.clone(), body.clone()), *epoch);
            }
            Event::Answered { actor, body, reply, .. } => {
                if let Some(epoch) = state.ran_in.get(&(actor.clone(), body.clone())) {
                    for id in ids_in_reply(reply) {
                        let shown = state.shown.entry(actor.clone()).or_default();
                        shown.entry(id).or_insert(*epoch);
                    }
                }
            }
            Event::Restored {
                node,
                actor,
                epoch,
                rows,
            } => {
                let held = written(rows);
                let owed = state.shown.get(actor).into_iter().flatten();
                let mut any = false;
                for (id, shown_in) in owed.filter(|(_, shown_in)| *shown_in < epoch) {
                    any = true;
                    if !held.contains(id) {
                        return Err(format!(
                            "{actor} restored on node {node} at epoch {epoch} without write {id}, shown in epoch {shown_in}"
                        ));
                    }
                }
                state.checked += u64::from(any);
                state.restored.extend(any.then(|| actor.clone()));
            }
            _ => {}
        }
        Ok(())
    }
    fn done(&self, _: &World<'_>) -> bool {
        self.writes.is_none() && self.state.shown.keys().all(|actor| self.state.restored.contains(actor))
    }
}

/// The seed's faults run their course. Then every node dies, and a read of each actor must restore it.
fn under_faults(seed: u64) -> Ending {
    let options = Options {
        steps: 5_000,
        ..Options::default()
    };
    let mut checks = Survive {
        writes: Some(Writes::new()),
        state: Shown::default(),
    };
    let (mut sim, failure) = run_seed::<Sample>(seed, options, &mut checks);
    if failure.is_some() {
        return ending(&sim, failure, Ok(()));
    }
    checks.writes = None;
    checks.state.restored.clear();
    for node in [1, 2, 3] {
        if sim.world().nodes().iter().any(|n| n.id() == node) {
            let died = sim.apply(Step::Crash(node), &mut checks);
            if let Err(failure) = died {
                return ending(&sim, Some(failure), Ok(()));
            }
        }
    }
    let actors: Vec<String> = checks.state.shown.keys().cloned().collect();
    let mut reads = Reads {
        checks: &mut checks,
        actors,
        next: 1_000_000,
    };
    if let Err(failure) = sim.run(&mut reads) {
        return ending(&sim, Some(failure), Ok(()));
    }
    // Under faults that go on, an actor need not come back, so the last look is with them over.
    if let Err(failure) = last_look(&mut sim, &mut reads) {
        return ending(&sim, Some(failure), Ok(()));
    }
    let state = &checks.state;
    let missed: Vec<&String> = state
        .shown
        .keys()
        .filter(|actor| !state.restored.contains(*actor))
        .collect();
    let result = if missed.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "after every node died, {missed:?} never came back on a fresh holder"
        ))
    };
    ending(&sim, None, result)
}

/// Each actor not yet back is read until it is, with the faults over.
fn last_look(sim: &mut Sim<Sample>, reads: &mut Reads<'_>) -> Result<(), Failure> {
    sim.quiet(reads)?;
    for attempt in 0..LAST_LOOKS {
        let restored = &reads.checks.state.restored;
        let not_back: Vec<String> = reads
            .actors
            .iter()
            .filter(|actor| !restored.contains(*actor))
            .cloned()
            .collect();
        for actor in &not_back {
            sim.send(1, actor, &request("read", reads.next + attempt), reads)?;
        }
        sim.drive(reads, |_| true, |_| false)?;
        sim.pass(sim.lease_ms(), &[1, 2, 3], reads)?;
    }
    Ok(())
}

fn scripted(seed: u64, checks: &mut Survive) -> Result<Sim<Sample>, Failure> {
    let mut sim = held_by_node_1(seed, checks)?;
    sim.send(1, ACTOR, &request("read", 2), checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    sim.apply(Step::Crash(1), checks)?;
    lease_runs_out(&mut sim, &[2, 3], checks)?;
    sim.send(2, ACTOR, &request("read", 3), checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    Ok(sim)
}

pub fn run(seed: u64) -> Ending {
    let first = under_faults(seed);
    if first.failed.is_some() {
        return first;
    }
    let mut checks = Survive {
        writes: None,
        state: Shown::default(),
    };
    let sim = match scripted(seed, &mut checks) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(folded(&[first.trace, failure.trace]), failure.message),
    };
    let last = if checks.state.checked == 0 {
        Err("no restore looked for a write a reply had shown: nothing tested".to_owned())
    } else {
        Ok(())
    };
    let mut end = ending(&sim, None, last);
    end.trace = folded(&[first.trace, end.trace]);
    end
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
