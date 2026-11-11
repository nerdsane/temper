//! The suite (decision 189, run/unit-notes/new-dst-design.md): seeded storms over production, through its seams, judged
//! after every step by invariants that read only what an observer could see and say which SPEC promises they hold.
use crate::Entry;

pub mod apps;
pub mod invariant;
mod inv_one_log;
pub mod storm;

pub const SCENARIOS: &[Entry] = &[Entry {
    name: "a_storm_holds_every_invariant",
    run: storm::run,
}];
