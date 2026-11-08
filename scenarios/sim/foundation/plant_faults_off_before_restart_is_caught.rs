//! covers = ["C-09"]
//! route = "dst"
//!
//! The plant: faults stop once a node has died, so none lands in its recovery. The check must notice:
//! no fault counts as landing in a recovery, and the recovery bug goes unfound.
use super::canary::{Canary, Looking, SEEDS, options};
use crate::Ending;
use crate::workload::{Writes, folded, run_seed};
use temper_sim::{FaultKind, Options};

pub fn run(seed: u64) -> Ending {
    let mut hashes = vec![];
    let mut deaths = 0;
    for s in seed..seed.saturating_add(SEEDS) {
        let planted = Options {
            plant_faults_off_before_restart: true,
            ..options()
        };
        let mut looking = Looking {
            writes: Writes::mixed("add", 2),
            found: false,
        };
        let (sim, failure) = run_seed::<Canary>(s, planted, &mut looking);
        hashes.push(sim.trace_hash());
        if let Some(failure) = failure {
            return Ending::failed(folded(&hashes), format!("seed {s}: {}", failure.message));
        }
        if looking.found || sim.fired_in_recovery() > 0 {
            return Ending::failed(folded(&hashes), format!("seed {s}: the plant went unnoticed"));
        }
        deaths += [FaultKind::CrashRestart, FaultKind::CrashInCommit]
            .iter()
            .filter_map(|kind| sim.fired().get(kind).copied())
            .sum::<u64>();
    }
    if deaths == 0 {
        return Ending::failed(folded(&hashes), "the plant never ran: no node died");
    }
    Ending::passed(folded(&hashes))
}
