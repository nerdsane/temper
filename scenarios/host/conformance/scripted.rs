//! What the scripted conformance scenarios share: a stalled holder replaced, step by step.
use crate::sample::{Sample, ids, request, request_id};
use std::collections::BTreeSet;
use temper_sim::{Event, Failure, IoId, Options, Scenario, Sim, Step, World, node_of};

pub const ACTOR: &str = "a";
/// Past the longest lease a seed can draw.
const LEASE_PASSED_MS: u64 = 25_000;
/// How many small moves take a clock three leases ahead.
const CREEPS: u64 = 12;

/// Node 1 holds the actor, with its first write answered.
pub fn held_by_node_1(seed: u64, checks: &mut impl Scenario) -> Result<Sim<Sample>, Failure> {
    let options = Options {
        faults: vec![],
        ..Options::default()
    };
    let mut sim = Sim::<Sample>::start(seed, options, checks)?;
    sim.send(1, ACTOR, &request("add", 1), checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    Ok(sim)
}
/// Node 1 stalls, and time passes on the others until its lease has run out.
pub fn node_1_stalls(sim: &mut Sim<Sample>, checks: &mut impl Scenario) -> Result<(), Failure> {
    sim.apply(Step::Pause(1), checks)?;
    sim.pass(LEASE_PASSED_MS, &[2, 3], checks)
}
/// Node 2's clock creeps ahead, a little at each renewal, so it keeps its own lease and comes to read
/// node 1's as lapsed. Every node goes on serving, taking only the steps `allowed` lets through.
pub fn node_2_creeps_past_node_1(
    sim: &mut Sim<Sample>,
    allowed: impl Fn(&Step) -> bool + Copy,
    checks: &mut impl Scenario,
) -> Result<(), Failure> {
    let lease = sim.lease_ms();
    for creeps in 1..=CREEPS {
        sim.pass_where(lease / 3 + 1, allowed, &[1, 2, 3], checks)?;
        sim.apply(Step::ClockAhead(2, creeps * lease / 4), checks)?;
    }
    sim.pass_where(lease / 3 + 1, allowed, &[1, 2, 3], checks)
}
/// Time passes on these nodes until the lease of any node that died has run out.
pub fn lease_runs_out(sim: &mut Sim<Sample>, nodes: &[u64], checks: &mut impl Scenario) -> Result<(), Failure> {
    sim.pass(LEASE_PASSED_MS, nodes, checks)
}
pub fn not_on(node: u64) -> impl Fn(&Step) -> bool {
    move |step| node_of(step) != Some(node)
}
pub fn only_on(node: u64) -> impl Fn(&Step) -> bool {
    move |step| node_of(step) == Some(node)
}
/// A file on its way to the bucket from this node.
pub fn upload_from(node: u64) -> impl Fn(&Step) -> bool {
    move |step| matches!(step, Step::Apply(IoId::Storage(request)) if request.process.node == node)
}

/// Writes committed by a holder the bucket had already replaced, and whether a restore shows them.
#[derive(Debug, Default)]
pub struct LateWrites {
    pub late: BTreeSet<u64>,
    /// Restores that came after there was a late write to look for.
    pub checked: u64,
    pub shown: BTreeSet<u64>,
    pub answered: BTreeSet<u64>,
    pub in_doubt: BTreeSet<u64>,
}
impl Scenario for LateWrites {
    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        match event {
            Event::Finished {
                actor,
                epoch,
                body: Some(body),
                ..
            } => {
                if world.owner_epoch(actor).is_some_and(|owner| owner > *epoch) {
                    self.late.extend(request_id(body));
                }
            }
            Event::Answered { body, .. } => self.answered.extend(request_id(body)),
            Event::NotAnswered { body, may_have_run, .. } if *may_have_run => self.in_doubt.extend(request_id(body)),
            Event::Restored { node, actor, .. } if !self.late.is_empty() => {
                let view = world.nodes().into_iter().find(|n| n.id() == *node);
                if let Some(rows) = view.map(|view| view.rows(actor, b"row/")).transpose()?.flatten() {
                    self.checked += 1;
                    let held = ids(&rows);
                    self.shown.extend(held.iter().filter(|id| self.late.contains(id)));
                }
            }
            _ => {}
        }
        Ok(())
    }
}
