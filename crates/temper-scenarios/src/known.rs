//! Known-failing facts kept in a folder of their own: each folder past host/conformance that has any names them in a
//! `KNOWN_FAILING` of its own, and `main.rs` lists those, so that no folder's code names another's (a folder that did
//! would reach it, and every change there would void its reds). host/conformance keeps its own list as it was.
use crate::Ending;

/// A fact the code under test does not keep, checked by a scenario that fails on it. `--list` leaves these out,
/// `--run` runs them, and `--known-failing` lists them.
pub struct KnownFailing {
    pub scenario: &'static str,
    pub run: fn(u64) -> Ending,
    pub fact: &'static str,
    /// A seed it fails on, as of when it was recorded.
    pub seed: u64,
    /// It fails whatever the seed.
    pub every_seed: bool,
    /// Each way its failure is known to go, by a part of the failure's message.
    pub fails_with: &'static [&'static str],
    /// Why it fails: a finding's number, or the question it waits on.
    pub description: &'static str,
}
