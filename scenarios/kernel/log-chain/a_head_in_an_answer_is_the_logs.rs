//! covers = ["S-LOG-07"]
//! route = "dst"
//!
//! A head an answer names is the head the log holds at the position that answer says it reflects, under the seed's faults:
//! a receipt and a repeat of it name one head, a read names the head of the position it reflects, a refusal names none, and
//! each is held against the log of the holder its owner record names, whichever holder gave it, and what an owner's whole
//! read shows once the faults are over. A range answers its owner, and nobody else, whichever node holds the log by then.
use super::chained::{Items, Reached, a_run};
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

/// What this asks of a run's answers it holds of the run as it came, so a run goes no further for them.
fn enough(_: &Reached) -> bool {
    true
}

pub fn run(seed: u64) -> Ending {
    a_run(seed, enough, holds)
}
