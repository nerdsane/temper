//! covers = ["C-09"]
//! route = "dst"
//!
//! A recovery bug that shows only if another fault lands during a recovery is found, because faults
//! stay on through recovery.
use super::canary::{Canary, Looking, SEEDS, options};
use crate::Ending;
use crate::workload::{Writes, folded, run_seed};

pub fn run(seed: u64) -> Ending {
    let mut hashes = vec![];
    let mut in_recovery = 0;
    for s in seed..seed.saturating_add(SEEDS) {
        let mut looking = Looking {
            writes: Writes::mixed("add", 2),
            found: false,
        };
        let (sim, failure) = run_seed::<Canary>(s, options(), &mut looking);
        hashes.push(sim.trace_hash());
        if let Some(failure) = failure {
            return Ending::failed(folded(&hashes), format!("seed {s}: {}", failure.message));
        }
        in_recovery += sim.fired_in_recovery();
        if looking.found {
            return if in_recovery == 0 {
                Ending::failed(folded(&hashes), "found, with no fault counted in a recovery")
            } else {
                Ending::passed(folded(&hashes))
            };
        }
    }
    Ending::failed(
        folded(&hashes),
        format!("the recovery bug went unfound over {SEEDS} seeds from {seed}"),
    )
}
