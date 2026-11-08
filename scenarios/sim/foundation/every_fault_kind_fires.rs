//! covers = ["C-09"]
//! route = "dst"
//!
//! Over a few seeds, faults of every kind fire while the system runs.
use crate::Ending;
use crate::sample::Sample;
use crate::workload::{Writes, folded, run_seed};
use std::collections::BTreeMap;
use temper_sim::{FaultKind, Options, Request, Scenario, Schedule};

struct Load(Writes);
impl Scenario for Load {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.0.next(rng)
    }
}

const SEEDS: u64 = 16;

pub fn run(seed: u64) -> Ending {
    let mut fired = BTreeMap::<FaultKind, u64>::new();
    let mut hashes = vec![];
    let (mut in_recovery, mut most_nodes) = (0, 0);
    for s in seed..seed.saturating_add(SEEDS) {
        let (sim, failure) = run_seed::<Sample>(s, Options::default(), &mut Load(Writes::new()));
        hashes.push(sim.trace_hash());
        if let Some(failure) = failure {
            return Ending::failed(folded(&hashes), format!("seed {s}: {}", failure.message));
        }
        for (kind, count) in sim.fired() {
            *fired.entry(kind).or_default() += count;
        }
        in_recovery += sim.fired_in_recovery();
        most_nodes = most_nodes.max(sim.nodes_that_ran());
    }
    let missing: Vec<FaultKind> = FaultKind::ALL
        .iter()
        .copied()
        .filter(|k| !fired.contains_key(k))
        .collect();
    if in_recovery == 0 {
        Ending::failed(folded(&hashes), "no fault landed during a recovery")
    } else if most_nodes < 2 {
        Ending::failed(folded(&hashes), "handlers ran on one node only")
    } else if missing.is_empty() {
        Ending::passed(folded(&hashes))
    } else {
        Ending::failed(
            folded(&hashes),
            format!("never fired over {SEEDS} seeds: {missing:?}; fired {fired:?}"),
        )
    }
}
