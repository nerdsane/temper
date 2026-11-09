//! covers = ["S-TENANT-05"]
//! route = "dst"
//!
//! An app as a node's store holds it: the bytes the IR's one encoder writes of what the one loader made, read back
//! through its one decoder, with no skin parsed on the way (S-EVOLVE-08). A good bundle's actors serve, as a bad one's
//! never do: the bytes read back as that same app, and its moves commit through the one step under the seed's faults.
use super::running::{COMMITS_IN_A_RUN, STEPS, committed_at_least, ended, stored_under_faults};
use super::texts::COUNTER;
use crate::Ending;

pub fn run(seed: u64) -> Ending {
    let (sim, run, failure) = match stored_under_faults(seed, COUNTER, STEPS) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    ended(&sim, failure, committed_at_least(&run.checks, COMMITS_IN_A_RUN))
}
