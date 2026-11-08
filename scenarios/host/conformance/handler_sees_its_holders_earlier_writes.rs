//! covers = ["S-LOG-06", "C-09"]
//! route = "dst"
//! fact = "each handler seeing its holder's own earlier writes before they are durable"
//!
//! Every reply lists the rows its handler saw. When a handler starts, it must go on to see all that its
//! holder had committed by then, whether or not any of it is durable yet. The hook inside each node
//! keeps what each holder has committed, and a reply is held to what stood when its handler started.
//! This runs under the seed's faults, and then on a script in which node 1's uploads wait, so that a
//! handler surely starts with its holder's last write unanswered, or this says nothing about durability.
use super::scripted::{ACTOR, held_by_node_1, upload_from};
use crate::Ending;
use crate::sample::{Sample, ids, ids_in_reply, request};
use crate::workload::{Writes, ending, folded, run_seed};
use std::collections::{BTreeMap, BTreeSet};
use temper_sim::{Event, Failure, NodeView, Options, Request, Scenario, Schedule, Sim, World};

/// What a handler had to see, from one start of its request.
struct Start {
    must_see: BTreeSet<u64>,
    /// Some of that had not been answered when the handler started.
    before_durable: bool,
}

struct Sees {
    writes: Writes,
    /// What each node's holder of each actor has committed.
    committed: BTreeMap<(u64, String), BTreeSet<u64>>,
    /// Each start of each request.
    starts: BTreeMap<(String, Vec<u8>), Vec<Start>>,
    answered: BTreeSet<(String, u64)>,
    looked_before_durable: u64,
}
impl Scenario for Sees {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.writes.next(rng)
    }
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Started { node, actor, body, .. } => {
                let must_see = self.committed.get(&(*node, actor.clone())).cloned().unwrap_or_default();
                let before_durable = must_see.iter().any(|id| !self.answered.contains(&(actor.clone(), *id)));
                let start = Start {
                    must_see,
                    before_durable,
                };
                self.starts
                    .entry((actor.clone(), body.clone()))
                    .or_default()
                    .push(start);
            }
            Event::Answered { actor, body, reply, .. } => {
                let saw: BTreeSet<u64> = ids_in_reply(reply).into_iter().collect();
                let starts = self.starts.get(&(actor.clone(), body.clone()));
                let held_to = starts
                    .into_iter()
                    .flatten()
                    .find(|start| start.must_see.is_subset(&saw));
                let Some(start) = held_to else {
                    return Err(format!(
                        "{actor} answered {} seeing {saw:?}, which lacks what its holder had committed before it started",
                        String::from_utf8_lossy(body)
                    ));
                };
                self.looked_before_durable += u64::from(start.before_durable);
                self.answered.extend(saw.into_iter().map(|id| (actor.clone(), id)));
            }
            _ => {}
        }
        Ok(())
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        for actor in node.actors() {
            if let Some(rows) = node.rows(&actor, b"row/")? {
                self.committed
                    .insert((node.id(), actor), ids(&rows).into_iter().collect());
            }
        }
        Ok(())
    }
}

impl Sees {
    fn new() -> Self {
        Self {
            writes: Writes::new(),
            committed: BTreeMap::new(),
            starts: BTreeMap::new(),
            answered: BTreeSet::new(),
            looked_before_durable: 0,
        }
    }
}

fn scripted(seed: u64, checks: &mut Sees) -> Result<Sim<Sample>, Failure> {
    let mut sim = held_by_node_1(seed, checks)?;
    let waits = upload_from(1);
    sim.send(1, ACTOR, &request("add", 2), checks)?;
    sim.drive(checks, |step| !waits(step), |_| false)?;
    sim.send(1, ACTOR, &request("read", 3), checks)?;
    sim.drive(checks, |step| !waits(step), |_| false)?;
    sim.drive(checks, |_| true, |_| false)?;
    Ok(sim)
}

pub fn run(seed: u64) -> Ending {
    let mut checks = Sees::new();
    let (sim, failure) = run_seed::<Sample>(seed, Options::default(), &mut checks);
    let under_faults = ending(&sim, failure, Ok(()));
    if under_faults.failed.is_some() {
        return under_faults;
    }
    drop(sim);
    let mut checks = Sees::new();
    let sim = match scripted(seed, &mut checks) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(folded(&[under_faults.trace, failure.trace]), failure.message),
    };
    let last = if checks.looked_before_durable == 0 {
        Err("no handler started with a write of its holder still unanswered: nothing tested".to_owned())
    } else {
        Ok(())
    };
    let mut end = ending(&sim, None, last);
    end.trace = folded(&[under_faults.trace, end.trace]);
    end
}
