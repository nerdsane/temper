//@ compile-flags: --crate-type=lib
//@ no-rustfix
// Stale expectations fail without requiring extra compiler flags.

use std::time::SystemTime;

// Already fixed, but the suppression was left behind.
#[expect(nondeterministic_system_time_now, reason = "Exercise explicit opt-outs and expectation tracking for this lint.")]
//~^ ERROR: this lint expectation is unfulfilled
#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn no_longer_violating() -> SystemTime {
    SystemTime::UNIX_EPOCH
}

// Rust's allow attributes remain untracked.
#[allow(nondeterministic_system_time_now, reason = "Exercise explicit opt-outs and expectation tracking for this lint.")]
#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn also_no_longer_violating() -> SystemTime {
    SystemTime::UNIX_EPOCH
}
