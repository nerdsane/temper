//! Checks that check/fix mode changes preserve caller flags.

#![allow(
    unexpected_cfgs,
    reason = "The cache-mode regression injects preserved_flag through rustflags."
)]

#[cfg(not(preserved_flag))]
compile_error!("the frontend discarded the caller's rustflags");

use std::process;

/// No automatic fix, so every mode transition must still diagnose this call.
#[must_use]
#[inline]
pub fn process_id() -> u32 {
    process::id()
}
