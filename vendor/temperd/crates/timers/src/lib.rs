//! Durable timers: an actor asks to run code at a future time, and that code runs even if the
//! actor was unloaded, its node died or the whole cluster restarted.
//!
//! A timer is a row in the actor's database. A wake entry is an empty object in the bucket whose
//! key says that an actor needs loading at a given minute, so a node can find the actor while no
//! node has its database open.
//!
//! - [`names`] holds the entry keys, the minutes and the backoff, as pure functions.
//! - [`core::Timers`] names entries, tracks each loaded actor's earliest deadline, runs the scan
//!   and the scanner election, and sends each bucket request. It does no I/O and reads no clock.
pub mod core;
pub mod names;

pub use core::{Effect, Event, Timers};
pub use names::EntryName;

/// Times and limits for [`core::Timers`]. All are milliseconds except `wake_limit`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    /// The elected scanner lists `wake/` this often.
    pub scan_ms: u64,
    /// Every node reads the scanner record this often, and the scanner renews it.
    pub scanner_renew_ms: u64,
    /// A scanner record this old has expired.
    pub scanner_expiry_ms: u64,
    /// At most this many wakes from one scan. The rest stay for a later scan.
    pub wake_limit: usize,
    /// A wake sent again by a later scan waits this long, doubling up to the cap.
    pub rewake_ms: u64,
    pub rewake_cap_ms: u64,
    /// A request still unanswered after this long has an unknown outcome.
    pub request_ms: u64,
    /// The wait before an entry PUT with an unknown outcome is sent again.
    pub entry_retry_ms: u64,
    /// An entry PUT unconfirmed after this long fails its run.
    pub entry_limit_ms: u64,
    /// This node takes part in the scanner election.
    pub elect: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            scan_ms: 60_000,
            scanner_renew_ms: 20_000,
            scanner_expiry_ms: 60_000,
            wake_limit: 1_000,
            rewake_ms: 60_000,
            rewake_cap_ms: 600_000,
            request_ms: temperd_ownership::REQUEST_MS,
            entry_retry_ms: temperd_ownership::RETRY_MS,
            entry_limit_ms: 30_000,
            elect: true,
        }
    }
}

/// What a transaction or a loaded database says about an actor's timers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TimerChange {
    /// The earliest deadline left in the table.
    pub earliest_ms: Option<u64>,
    /// The key of the current entry, as the table names it.
    pub current: Option<String>,
}
