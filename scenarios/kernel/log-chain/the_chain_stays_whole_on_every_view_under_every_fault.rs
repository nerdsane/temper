//! Known failing, so it declares no covers line: held, as history rows 38, 40 and 87 restored fail on today's code.
//! fact = "every node's view of a log, a former holder's too, holds every head a caller was told, in one 2,400-step run under every fault kind"
//!
//! What the_chain_stays_whole_across_restarts held before e1ffdf71d, 56a3ae8f6 and d831c113b, on today's code
//! (`chained_as_restored.rs`): its chain on every view, as each run ends and each restore gives a holder its rows, held
//! to every head a caller was told, and its floors met in one run of 2,400 steps under every fault kind at its usual
//! weight.
use super::chained_as_restored::{Items, Reached, a_run};
use crate::Ending;
use temper_sim::Sim;

/// The least a run has to have reached to have said anything of a chain under faults.
const LEAST_WALKS: u64 = 40;
const LEAST_RESTORES_WITH_A_HEAD: u64 = 1;

fn holds(_: &Sim<Items>, reached: &Reached) -> Result<(), String> {
    if reached.walks < LEAST_WALKS {
        return Err(format!(
            "only {} views of a log were walked: {reached:?}",
            reached.walks
        ));
    }
    if reached.restores_with_a_head < LEAST_RESTORES_WITH_A_HEAD {
        return Err(format!(
            "no holder came up on a log a caller had a head of: {reached:?}"
        ));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    a_run(seed, holds)
}
