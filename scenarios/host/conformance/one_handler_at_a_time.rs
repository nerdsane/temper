//! Known failing on the pinned runtime, so it declares no covers line until the lead rules on it.
//! fact = "one handler at a time per actor"
//!
//! On every transition, no two nodes have a run open on one actor: under the seed's faults, and when
//! a holder stalls with a run open and another node takes the actor over.
use crate::Ending;
use crate::sample::{Sample, request};
use crate::workload::{Writes, ending, folded, run_seed};
use std::collections::BTreeMap;
use temper_sim::{Event, Failure, Options, Request, Scenario, Schedule, Sim, Step, World, node_of};

const ACTOR: &str = "stalls";
/// Past the longest lease a seed can draw.
const LEASE_PASSED_MS: u64 = 25_000;

struct OneAtATime {
    writes: Writes,
    started: u64,
}
impl Scenario for OneAtATime {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.writes.next(rng)
    }
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        if matches!(event, Event::Started { .. }) {
            self.started += 1;
        }
        Ok(())
    }
    fn across_nodes(&mut self, world: &World<'_>) -> Result<(), String> {
        let mut open = BTreeMap::<String, (u64, bool)>::new();
        for node in world.nodes() {
            for actor in node.actors() {
                if !node.run_open(&actor) {
                    continue;
                }
                if let Some((other, paused)) = open.insert(actor.clone(), (node.id(), node.paused())) {
                    return Err(format!(
                        "{actor} has a run open on nodes {other} (stalled: {paused}) and {} (stalled: {})",
                        node.id(),
                        node.paused()
                    ));
                }
            }
        }
        Ok(())
    }
}

/// A holder stalls with a run open, and another node takes the actor over.
fn stalled_with_a_run_open(seed: u64, checks: &mut OneAtATime) -> Result<Sim<Sample>, Failure> {
    let options = Options {
        faults: vec![],
        ..Options::default()
    };
    let mut sim = Sim::<Sample>::start(seed, options)?;
    sim.send(1, ACTOR, &request("add", 1), checks)?;
    let opened = |world: &World<'_>| world.nodes().iter().any(|n| n.run_open(ACTOR));
    if !sim.drive(checks, |_| true, opened)? {
        return Ok(sim);
    }
    sim.apply(Step::Pause(1), checks)?;
    sim.pass(LEASE_PASSED_MS, &[2, 3], checks)?;
    sim.send(2, ACTOR, &request("add", 2), checks)?;
    sim.drive(checks, |step| node_of(step) != Some(1), |_| false)?;
    Ok(sim)
}

pub fn run(seed: u64) -> Ending {
    let mut checks = OneAtATime {
        writes: Writes::new(),
        started: 0,
    };
    let (sim, failure) = run_seed::<Sample>(seed, Options::default(), &mut checks);
    if failure.is_some() || checks.started == 0 {
        let last = Err("no handler started".to_owned());
        return ending(&sim, failure, last);
    }
    let seeded = sim.trace_hash();
    drop(sim);
    checks.started = 0;
    match stalled_with_a_run_open(seed, &mut checks) {
        Ok(sim) if checks.started < 2 => {
            Ending::failed(sim.trace_hash(), "the replacement never started: nothing tested")
        }
        Ok(sim) => Ending::passed(folded(&[seeded, sim.trace_hash()])),
        Err(failure) => Ending::failed(failure.trace, failure.message),
    }
}
