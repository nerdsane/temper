//! covers = ["S-VERIFY-05"]
//! route = "dst"
//!
//! The app kept in the shape a corpus app takes, through the one loader and on the real machine under the seed's faults, its moves drawn from its own action
//! table. Each commit is what the one step says on the records before it, what its own rules say holds of what it
//! leaves, and every commit an answer named is in every later restore. Follow-ons it leaves are held to the step in
//! its commit, and nothing delivers an intent or a message yet (S-WORK-05).
use super::running::{STEPS, committed_at_least, ended, under_faults};
use super::texts::REGISTRY;
use crate::Ending;

/// This app's asks are refused more than most: a seed's faults can leave a run with a dozen commits, so what this holds
/// is that it had some.
const COMMITS_IN_THIS_RUN: u64 = 5;

pub fn run(seed: u64) -> Ending {
    let (sim, run, failure) = match under_faults(seed, REGISTRY, STEPS) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    ended(&sim, failure, committed_at_least(&run.checks, COMMITS_IN_THIS_RUN))
}
