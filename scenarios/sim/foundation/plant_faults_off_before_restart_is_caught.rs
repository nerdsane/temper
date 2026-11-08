//! covers = ["C-09"]
//! route = "dst"
//!
//! Three plants. Faults stop once a node has died. Faults are off while anything is recovering. A crash
//! is only an error handed to the machine, and nothing dies. The checks that pass without a plant must
//! fail with each, and the recovery bug must go unfound where no node dies in a recovery.
use super::canary::{Canary, Looking, SEEDS, options};
use super::faults::verdict;
use crate::Ending;
use crate::workload::{folded, run_seed};
use std::sync::atomic::{AtomicBool, Ordering};
use temper_kernel::{ActorMachine, DueTimer, MachineError, Txn};
use temper_sim::{Options, Plant};

/// The next run fails, as a fault returned as an error would have it.
static NEXT_RUN_FAILS: AtomicBool = AtomicBool::new(false);
fn fail_next_run() {
    NEXT_RUN_FAILS.store(true, Ordering::Relaxed);
}

/// The canary, meeting the errors the plant returns.
#[derive(Debug, Default)]
struct MeetsErrors(Canary);
impl ActorMachine for MeetsErrors {
    fn handle(&mut self, request: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        if NEXT_RUN_FAILS.swap(false, Ordering::Relaxed) {
            return Err(MachineError("a fault returned as an error".to_owned()));
        }
        self.0.handle(request, txn)
    }
    fn on_timer(&mut self, timer: &DueTimer, txn: &mut impl Txn) -> Result<(), MachineError> {
        self.0.on_timer(timer, txn)
    }
}

/// Whether the recovery bug shows over a set of seeds with this plant, and those seeds' traces.
fn canary_found(seed: u64, plant: Plant) -> (Vec<String>, Result<bool, String>) {
    let mut hashes = vec![];
    for s in seed..seed.saturating_add(SEEDS) {
        let planted = Options {
            plant: Some(plant),
            ..options()
        };
        let mut looking = Looking::new();
        let (sim, failure) = run_seed::<MeetsErrors>(s, planted, &mut looking);
        hashes.push(sim.trace_hash());
        if let Some(failure) = failure {
            return (hashes, Err(format!("seed {s}: {}", failure.message)));
        }
        if looking.found {
            return (hashes, Ok(true));
        }
    }
    (hashes, Ok(false))
}

pub fn run(seed: u64) -> Ending {
    let mut hashes = vec![];
    let (trace, unplanted) = verdict(seed, None);
    hashes.push(trace);
    if let Err(message) = unplanted {
        return Ending::failed(
            folded(&hashes),
            format!("the check fails with no plant, so it says nothing: {message}"),
        );
    }
    for plant in [
        Plant::FaultsOffOnceANodeDied,
        Plant::FaultsOffThroughRecovery,
        Plant::CrashesReturnedAsErrors(fail_next_run),
    ] {
        let (trace, planted) = verdict(seed, Some(plant));
        hashes.push(trace);
        if planted.is_ok() {
            return Ending::failed(
                folded(&hashes),
                format!("{plant:?} went unnoticed by the faults' check"),
            );
        }
    }
    for plant in [
        Plant::FaultsOffOnceANodeDied,
        Plant::CrashesReturnedAsErrors(fail_next_run),
    ] {
        let (traces, found) = canary_found(seed, plant);
        hashes.extend(traces);
        match found {
            Ok(false) => {}
            Ok(true) => {
                return Ending::failed(folded(&hashes), format!("{plant:?}: the recovery bug showed anyway"));
            }
            Err(message) => return Ending::failed(folded(&hashes), message),
        }
    }
    Ending::passed(folded(&hashes))
}
