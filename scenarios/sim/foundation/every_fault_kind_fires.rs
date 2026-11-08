//! covers = ["C-09"]
//! route = "dst"
//!
//! Over a few seeds, every kind of fault does harm while the system runs, and does it during a
//! recovery, and on no seed do faults stop before the end. The harm is what the harness saw happen to
//! the system, not what the simulator asked for.
use super::faults::verdict;
use crate::Ending;

pub fn run(seed: u64) -> Ending {
    match verdict(seed, None) {
        (trace, Ok(())) => Ending::passed(trace),
        (trace, Err(message)) => Ending::failed(trace, message),
    }
}
