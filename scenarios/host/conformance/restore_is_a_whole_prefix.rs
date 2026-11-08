//! covers = ["S-LOG-06", "C-09"]
//! route = "dst"
//! fact = "A restore is a whole prefix of the history, in order, with no hole"
//!
//! The hook inside each node keeps every state a holder has committed, whether or not any caller ever
//! heard of it. Whatever a later restore holds must be one of those states, exactly: a hole, even at a
//! write no one was answered about, makes a state no holder ever had. A holder's database counts only once
//! its restore is done, so that a restore can never vouch for itself. This runs under the seed's faults,
//! and then on a script in which a holder dies with a write in hand and another restores, so that a restore
//! with a history surely comes, or this says nothing.
use super::scripted::{ACTOR, held_by_node_1, lease_runs_out};
use crate::Ending;
use crate::sample::{Sample, ids, request, written};
use crate::workload::{Writes, ending, folded, run_seed};
use std::collections::{BTreeMap, BTreeSet};
use temper_sim::{Event, Failure, NodeView, Options, Request, Scenario, Schedule, Sim, Step, World};

/// How many writes the script's holder makes.
const WRITES: u64 = 4;

struct WholePrefix {
    writes: Writes,
    /// Every state a holder committed, by actor.
    states: BTreeMap<String, BTreeSet<Vec<u64>>>,
    /// Restores that held anything.
    restores: u64,
}
impl Scenario for WholePrefix {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.writes.next(rng)
    }
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        let Event::Restored {
            node,
            actor,
            epoch,
            rows,
        } = event
        else {
            return Ok(());
        };
        let held = written(rows);
        if held.is_empty() {
            return Ok(());
        }
        let states = self.states.entry(actor.clone()).or_default();
        if !states.contains(&held) {
            return Err(format!(
                "{actor} restored on node {node} at epoch {epoch} holding {held:?}, which no holder ever committed"
            ));
        }
        self.restores += 1;
        Ok(())
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        for actor in node.actors() {
            if node.ready(&actor)
                && let Some(rows) = node.rows(&actor, b"row/")?
            {
                self.states.entry(actor).or_default().insert(ids(&rows));
            }
        }
        Ok(())
    }
}

impl WholePrefix {
    fn new() -> Self {
        Self {
            writes: Writes::of(&["add", "add", "read"]),
            states: BTreeMap::new(),
            restores: 0,
        }
    }
}

fn scripted(seed: u64, checks: &mut WholePrefix) -> Result<Sim<Sample>, Failure> {
    let mut sim = held_by_node_1(seed, checks)?;
    for write in 2..WRITES {
        sim.send(1, ACTOR, &request("add", write), checks)?;
        sim.drive(checks, |_| true, |_| false)?;
    }
    sim.send(1, ACTOR, &request("add", WRITES), checks)?;
    sim.apply(Step::Crash(1), checks)?;
    lease_runs_out(&mut sim, &[2, 3], checks)?;
    sim.send(2, ACTOR, &request("read", WRITES + 1), checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    Ok(sim)
}

pub fn run(seed: u64) -> Ending {
    let options = Options {
        steps: 4_000,
        ..Options::default()
    };
    let mut checks = WholePrefix::new();
    let (sim, failure) = run_seed::<Sample>(seed, options, &mut checks);
    let under_faults = ending(&sim, failure, Ok(()));
    if under_faults.failed.is_some() {
        return under_faults;
    }
    drop(sim);
    let mut checks = WholePrefix::new();
    let sim = match scripted(seed, &mut checks) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(folded(&[under_faults.trace, failure.trace]), failure.message),
    };
    let last = if checks.restores == 0 {
        Err("no restore held anything: nothing tested".to_owned())
    } else {
        Ok(())
    };
    let mut end = ending(&sim, None, last);
    end.trace = folded(&[under_faults.trace, end.trace]);
    end
}
