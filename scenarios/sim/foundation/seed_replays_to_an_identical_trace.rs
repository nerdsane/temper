//! covers = ["C-17", "C-09"]
//! route = "dst"
//!
//! One seed run twice gives one trace, another seed gives another, and the run is a real one.
use crate::Ending;
use crate::sample::Sample;
use crate::workload::{Writes, run_seed};
use temper_sim::{Options, Request, Scenario, Schedule};

struct Load(Writes);
impl Scenario for Load {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.0.next(rng)
    }
}

fn hash_of(seed: u64) -> Result<String, String> {
    let (sim, failure) = run_seed::<Sample>(seed, Options::default(), &mut Load(Writes::new()));
    match failure {
        Some(failure) => Err(failure.message),
        None => sim.self_check().map(|()| sim.trace_hash()),
    }
}

pub fn run(seed: u64) -> Ending {
    let other_seed = seed.wrapping_add(1);
    let (first, again, other) = (hash_of(seed), hash_of(seed), hash_of(other_seed));
    let trace = first.clone().unwrap_or_default();
    match (first, again, other) {
        (Err(message), ..) | (_, Err(message), _) | (.., Err(message)) => Ending::failed(trace, message),
        (Ok(first), Ok(again), _) if first != again => {
            Ending::failed(trace, format!("seed {seed} gave traces {first} and {again}"))
        }
        (Ok(first), _, Ok(other)) if first == other => Ending::failed(
            trace,
            format!("seeds {seed} and {other_seed} gave the one trace {first}"),
        ),
        _ => Ending::passed(trace),
    }
}
