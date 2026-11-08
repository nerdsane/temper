//! covers = ["C-11"]
//! route = "dst"
//!
//! A real load under every fault, with nothing planted. The trace check must find no illegal step,
//! and over these seeds real runs must bring every fact it judges, each way it can hear it. A fact it
//! judges that no run ever brings would leave a rule about nothing, and that rule would pass whatever
//! the program did. A recording that forged one of a fact's values would fail here: real runs would
//! never bring the other.
use crate::Ending;
use crate::trace_check::real_run;
use crate::workload::folded;
use std::collections::BTreeMap;
use temper_sim::protocol::{FACTS_OF_THE_LOAD, FACTS_OF_THE_SCRIPT};

const SEEDS: u64 = 8;

pub fn run(seed: u64) -> Ending {
    let mut judged = BTreeMap::<&'static str, u64>::new();
    let mut hashes = vec![];
    for s in seed..seed.saturating_add(SEEDS) {
        let (sim, failure) = real_run(s, None);
        hashes.push(sim.trace_hash());
        if let Some(failure) = failure {
            let message = format!("seed {s}: transition {}: {}", failure.transition, failure.message);
            return Ending::failed(folded(&hashes), message);
        }
        for (step, count) in sim.protocol_steps() {
            *judged.entry(step).or_default() += count;
        }
    }
    let missing: Vec<&str> = FACTS_OF_THE_LOAD
        .iter()
        .copied()
        .filter(|fact| !judged.contains_key(fact))
        .collect();
    let unlisted: Vec<&str> = judged
        .keys()
        .copied()
        .filter(|fact| !FACTS_OF_THE_LOAD.contains(fact) && !FACTS_OF_THE_SCRIPT.contains(fact))
        .collect();
    if missing.is_empty() && unlisted.is_empty() {
        Ending::passed(folded(&hashes))
    } else {
        Ending::failed(
            folded(&hashes),
            format!("over {SEEDS} seeds, never judged: {missing:?}; judged but not listed: {unlisted:?}"),
        )
    }
}
