//! covers = ["S-LOG-07"]
//! route = "dst"
//!
//! An actor's log is a hash chain, and it stays one under the seed's faults, from a run's first step through every
//! recovery. On each node's view of each log, as each run ends and each restore gives a holder its rows, every entry names
//! the head of the one before it, as the function an owner's tool runs reads them. A takeover over a lost tail may put
//! another entry at a position nobody was told of, and the chain goes on from what the new holder found. The holder its
//! owner record names has every head a caller was told, every other node's view holds each such head that it reaches, and
//! a new holder's log reaches every one; when the faults are over an owner's whole read of each log walks to the end.
use super::chained::{Reached, a_run};
use crate::Ending;

/// The least a run has to have reached to have said anything of a chain under faults.
const LEAST_WALKS: u64 = 40;
const LEAST_RESTORES_WITH_A_HEAD: u64 = 1;

fn holds(_: &temper_sim::Sim<super::chained::Items>, reached: &Reached) -> Result<(), String> {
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
