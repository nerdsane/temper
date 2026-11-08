//@ compile-flags: --crate-type=lib
//@ check-pass
//
// `#![expect]` at crate scope covers the whole crate.
#![expect(nondeterministic_system_time_now, reason = "Exercise explicit opt-outs and expectation tracking for this lint.")]

use std::time::SystemTime;

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn a() -> SystemTime {
    SystemTime::now()
}

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn b() -> SystemTime {
    SystemTime::now()
}
