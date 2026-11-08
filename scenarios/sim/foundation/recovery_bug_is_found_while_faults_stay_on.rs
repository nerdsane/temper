//! covers = ["C-09"]
//! route = "dst"
//!
//! A recovery bug that shows only if a node dies during its own restore is found, because faults stay
//! on through recovery. That a node did die in its own recovery is what the harness saw.
use super::canary::{Canary, Looking, SEEDS, options};
use crate::Ending;
use crate::workload::{folded, run_seed};

pub fn run(seed: u64) -> Ending {
    let mut hashes = vec![];
    let mut killed_recovering = 0;
    let mut found = false;
    for s in seed..seed.saturating_add(SEEDS) {
        let mut looking = Looking::new();
        let (sim, failure) = run_seed::<Canary>(s, options(), &mut looking);
        hashes.push(sim.trace_hash());
        if let Some(failure) = failure {
            return Ending::failed(folded(&hashes), format!("seed {s}: {}", failure.message));
        }
        killed_recovering += sim.killed_in_own_recovery();
        found |= looking.found;
        if found && killed_recovering > 0 {
            break;
        }
    }
    if !found {
        Ending::failed(
            folded(&hashes),
            format!("the recovery bug went unfound over {SEEDS} seeds from {seed}"),
        )
    } else if killed_recovering == 0 {
        Ending::failed(
            folded(&hashes),
            format!("the bug showed with no node dying in its own recovery over {SEEDS} seeds from {seed}"),
        )
    } else {
        Ending::passed(folded(&hashes))
    }
}
