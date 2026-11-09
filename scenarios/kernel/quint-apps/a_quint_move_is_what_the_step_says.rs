//! covers = ["S-VERIFY-05"]
//! route = "dst"
//!
//! The real path, under the seed's faults: a Quint app's text through the one loader, what it returns held by each
//! node, and each actor's real machine running the seed's moves off the app's own action table. On every transition,
//! inside each node, each commit a log shows is what the one step says of its move on the records before it: what it
//! wrote, what it left to happen later, and for a fire that refused, why. A refusal an answer gave is what the step
//! says too, on the records it was decided on. The step's other half, over solver terms, waits on the checker's own
//! scenario, so this does not meet that part of the row.
use super::running::{COMMITS_IN_A_RUN, STEPS, committed_at_least, ended, under_faults};
use super::texts::PARCELS;
use crate::Ending;

pub fn run(seed: u64) -> Ending {
    let (sim, run, failure) = match under_faults(seed, PARCELS, STEPS) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    ended(&sim, failure, committed_at_least(&run.checks, COMMITS_IN_A_RUN))
}
