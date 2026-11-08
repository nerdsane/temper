//! covers = ["C-09"]
//! route = "dst"
//!
//! The hook runs on every transition, inside each node, and sees what lasts for a moment.
//!
//! An actor breaks a rule in one commit and heals it in the next. A database can be read only between
//! one handler's commit and the start of the next, and the script keeps that to the two transitions it
//! must be: the commit, and the first of its reports. Both must be seen, many times over.
//! Beside it the check counts: every transition the harness took must reach the hook, once per node up.
//! Then a run under faults must end on the same rule, since a hook's error ends a run as a failure.
use crate::Ending;
use crate::workload::{Writes, run_seed};
use temper_kernel::{ActorMachine, DueTimer, MachineError, Txn};
use temper_sim::{Failure, JobKind, NodeView, Options, Request, Scenario, Schedule, Sim, Step, World, node_of};

const BROKEN: &[u8] = b"broken";
const ACTOR: &str = "a";
/// How many moments a run holds, and how many transitions each lasts.
const MOMENTS: usize = 8;
const TRANSITIONS_IN_A_MOMENT: usize = 2;

/// Every commit flips the broken row.
#[derive(Debug, Default)]
struct Flicker;
impl ActorMachine for Flicker {
    fn handle(&mut self, _: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        if txn.get(BROKEN)?.is_some() {
            txn.delete(BROKEN)?;
        } else {
            txn.put(BROKEN, b"1")?;
        }
        Ok(vec![])
    }
    fn on_timer(&mut self, _: &DueTimer, _: &mut impl Txn) -> Result<(), MachineError> {
        Ok(())
    }
}

/// Counts what the hook saw, and ends nothing.
#[derive(Default)]
struct Moments {
    /// The transitions on which the hook, inside node 1, saw the broken row.
    seen_at: Vec<usize>,
    /// The hook's calls inside a node since the last call across nodes.
    in_node_calls: usize,
    last_transition: usize,
    gap: Option<String>,
}
impl Scenario for Moments {
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        self.in_node_calls += 1;
        if node.rows(ACTOR, BROKEN)?.is_some_and(|rows| !rows.is_empty()) {
            self.seen_at.push(self.last_transition + 1);
        }
        Ok(())
    }
    fn across_nodes(&mut self, world: &World<'_>) -> Result<(), String> {
        let (transition, up) = (world.transition(), world.nodes().len());
        if self.gap.is_none() && transition != self.last_transition + 1 {
            self.gap = Some(format!(
                "the hook saw transition {} and next {transition}",
                self.last_transition
            ));
        }
        if self.gap.is_none() && self.in_node_calls != up {
            self.gap = Some(format!(
                "at transition {transition} the hook ran inside {} nodes of {up}",
                self.in_node_calls
            ));
        }
        self.in_node_calls = 0;
        self.last_transition = transition;
        Ok(())
    }
}

/// Node 1 runs requests one after another, with no other step between a commit and the reports that
/// start the next run, so what a commit shows lasts for as short as it can.
fn moments(seed: u64, checks: &mut Moments) -> Result<Sim<Flicker>, Failure> {
    let options = Options {
        faults: vec![],
        ..Options::default()
    };
    let mut sim = Sim::<Flicker>::start(seed, options, checks)?;
    for _ in 0..2 * MOMENTS {
        sim.send(1, ACTOR, b"flip", checks)?;
    }
    let on_node_1 = |step: &Step| node_of(step).is_none_or(|node| node == 1);
    let commit_waiting = |world: &World<'_>| world.job_waiting(1, JobKind::Commit);
    while sim.drive(checks, on_node_1, |world| commit_waiting(world).is_some())? {
        let Some(work) = commit_waiting(&sim.world()) else {
            break;
        };
        sim.apply(Step::Work(1, work), checks)?;
        sim.drive(checks, |step| *step == Step::Report(1, work), |_| false)?;
    }
    Ok(sim)
}

struct NothingBroken(Writes);
impl Scenario for NothingBroken {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.0.next(rng)
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        for actor in node.actors() {
            if node.rows(&actor, BROKEN)?.is_some_and(|rows| !rows.is_empty()) {
                return Err(format!("{actor} on node {} holds the broken row", node.id()));
            }
        }
        Ok(())
    }
}

pub fn run(seed: u64) -> Ending {
    let mut checks = Moments::default();
    let sim = match moments(seed, &mut checks) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let trace = sim.trace_hash();
    drop(sim);
    if let Some(gap) = checks.gap {
        return Ending::failed(trace, gap);
    }
    if checks.seen_at.len() != MOMENTS * TRANSITIONS_IN_A_MOMENT {
        return Ending::failed(
            trace,
            format!(
                "of {MOMENTS} moments of {TRANSITIONS_IN_A_MOMENT} transitions each, the hook saw these transitions: {:?}",
                checks.seen_at
            ),
        );
    }
    let (sim, failure) = run_seed::<Flicker>(seed, Options::default(), &mut NothingBroken(Writes::new()));
    match failure {
        Some(failure) if failure.message.contains("holds the broken row") => Ending::passed(failure.trace),
        Some(failure) => Ending::failed(
            failure.trace,
            format!("another failure came first: {}", failure.message),
        ),
        None => Ending::failed(sim.trace_hash(), "a rule broken under faults went unseen"),
    }
}
