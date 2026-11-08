//! What kernel code says instead of panicking (C-03).
//!
//! No bundle, record or request can crash kernel code. What can't go on gets one of these, and the
//! caller hands it back to the one app whose input it read. These hold no text from that input, so
//! showing one can't be read as code. `checks/45-app-input` refuses what would panic instead.

use crate::limits::{Reason, Unit};
//@ use vstd::prelude::*;

//@ verus! {

/*~ verus! { ~*/

/// An amount past its limit, with the reason written for that limit (C-04).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LimitReached {
    pub resource: &'static str,
    pub unit: Unit,
    pub limit: u64,
    pub amount: u64,
    pub reason: Reason,
}

/// Why one app's bundle, record or request can't go on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputError {
    /// It went past a limit, a depth limit included.
    Limit(LimitReached),
    /// Its bytes are not what they should be, such as a corrupt row or a bad bundle. This says what
    /// was being read.
    Malformed { reading: &'static str },
}

/*~ } ~*/
//@ } // verus!

impl From<LimitReached> for InputError {
    fn from(reached: LimitReached) -> Self {
        Self::Limit(reached)
    }
}
