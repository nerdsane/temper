//! Known failing, so it declares no covers line: held, as history rows 38, 40 and 87 restored fail on today's code.
//! fact = "a head an answer names is the log's on every node's view, a former holder's too, with eight receipts in one 2,400-step run under every fault kind"
//!
//! What a_head_in_an_answer_is_the_logs held before e1ffdf71d, 56a3ae8f6 and d831c113b, on today's code
//! (`chained_as_restored.rs`): each head an answer named held against what every node's log shows, and against an
//! owner's whole read once the faults are over, with its floors met in one run of 2,400 steps under every fault kind at
//! its usual weight.
use super::chained_as_restored::{Items, Reached, a_run};
use crate::Ending;
use temper_sim::Sim;

/// The least a run has to have told its callers to have said anything of what an answer names.
const LEAST_RECEIPTS: u64 = 8;
const LEAST_READS: u64 = 1;
const LEAST_RANGES: u64 = 1;

fn holds(sim: &Sim<Items>, reached: &Reached) -> Result<(), String> {
    if reached.receipts < LEAST_RECEIPTS || reached.reads < LEAST_READS || reached.ranges < LEAST_RANGES {
        return Err(format!("too little was answered to say anything: {reached:?}"));
    }
    if sim.landed().values().all(|landings| landings.times == 0) {
        return Err("no fault of the seed's landed, so this ran nothing but the plain path".to_owned());
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    a_run(seed, holds)
}
