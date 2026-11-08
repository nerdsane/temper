//! covers = ["C-09"]
//! route = "dst"
//!
//! An actor breaks a rule in one commit and heals it in the next. A check only at the end of a run
//! would pass it, so this passes only if the hook inside each node runs on every transition.
use crate::Ending;
use crate::workload::{Writes, run_seed};
use temper_kernel::{ActorMachine, DueTimer, MachineError, Txn};
use temper_sim::{NodeView, Options, Request, Scenario, Schedule};

const BROKEN: &[u8] = b"broken";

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
    let (sim, failure) = run_seed::<Flicker>(seed, Options::default(), &mut NothingBroken(Writes::new()));
    match failure {
        Some(failure) if failure.message.contains("holds the broken row") => Ending::passed(failure.trace),
        Some(failure) => Ending::failed(
            failure.trace,
            format!("another failure came first: {}", failure.message),
        ),
        None => Ending::failed(sim.trace_hash(), "a rule broken for a moment went unseen"),
    }
}
