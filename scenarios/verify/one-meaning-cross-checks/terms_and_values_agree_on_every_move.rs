//! covers = ["S-VERIFY-05"]
//! route = "dst"
//!
//! On every move the simulator drives through the real machine under faults, the step over solver terms, its result
//! evaluated on the move's concrete values, and the step over values come to the same decision and the same next
//! records. No move that reached the step goes uncompared, and a run that drove too little fails.
use super::fixture::{AsWritten, EveryMoveCompared, ending_of, run_app, start_counting};
use crate::Ending;
use temper_sim::Options;

pub fn run(seed: u64) -> Ending {
    start_counting();
    let mut checks = EveryMoveCompared::new();
    let options = Options {
        steps: 20_000,
        ..Options::default()
    };
    let (sim, failure) = run_app::<AsWritten>(seed, options, &mut checks);
    let last = checks.exercised();
    ending_of(&sim, failure, last)
}
