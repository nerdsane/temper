//! covers = ["S-VERIFY-05"]
//! route = "dst"
//!
//! On every move the simulator drives through the real machine under faults, the step over solver terms, its result
//! evaluated on the move's concrete values, and the step over values come to the same decision and the same next
//! records. No move that reached the step goes uncompared, and a run that drove too little fails.
//!
//! Every fault kind stays at its usual weight. A call dies with its node, and with a draw for a fault on every move
//! many seeds never answer enough, so two moves come between draws and a run may take longer. That is all this changes:
//! seeds still lose nodes, in and out of their recoveries, and a run still owes 20 applied and 20 refused answers.
use super::fixture::{AsWritten, EveryMoveCompared, ending_of, run_app, start_counting};
use crate::Ending;
use temper_sim::Options;

/// Ordinary moves between two draws for a fault.
const WORK_BETWEEN_FAULTS: usize = 2;

pub fn run(seed: u64) -> Ending {
    start_counting();
    let mut checks = EveryMoveCompared::new();
    let options = Options {
        steps: 40_000,
        work_between_faults: WORK_BETWEEN_FAULTS,
        ..Options::default()
    };
    let (sim, failure) = run_app::<AsWritten>(seed, options, &mut checks);
    let last = checks.exercised();
    ending_of(&sim, failure, last)
}
