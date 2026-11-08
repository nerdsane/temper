//! Known failing on the pinned runtime, so it declares no covers line until the lead rules on it.
//! fact = "every answered write is in every later restore, on a disk that returns what no one wrote"
//!
//! The same fact as `answered_writes_are_in_every_later_restore`, with bytes changing on nodes' disks
//! among the faults. Nothing in the seam says a local disk may do this, and the standard for the
//! simulator says it must be tried, so what the pinned runtime does with it is news either way.
use super::answered_writes_are_in_every_later_restore::under;
use crate::Ending;
use temper_sim::{FaultKind, Options};

pub fn run(seed: u64) -> Ending {
    let options = Options {
        faults: vec![
            FaultKind::DiskCorrupted,
            FaultKind::CrashRestart,
            FaultKind::StoreReplyLost,
        ],
        steps: 5_000,
        ..Options::default()
    };
    under(seed, options, Some(FaultKind::DiskCorrupted))
}
