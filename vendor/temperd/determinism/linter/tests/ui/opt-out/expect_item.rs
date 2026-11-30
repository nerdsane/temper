//@ compile-flags: --crate-type=lib
//@ check-pass
//
// `#[expect]` at item scope suppresses the lint. This is the documented
// per-site opt-out: a deny-list with no escape hatch gets disabled wholesale.

use std::time::SystemTime;

#[expect(nondeterministic_system_time_now, reason = "Exercise explicit opt-outs and expectation tracking for this lint.")]
#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn deliberate() -> SystemTime {
    SystemTime::now()
}

// `#[allow]` also works, for the rare site that should stay suppressed without
// being tracked.
#[allow(nondeterministic_system_time_now, reason = "Exercise explicit opt-outs and expectation tracking for this lint.")]
#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn deliberate_untracked() -> SystemTime {
    SystemTime::now()
}
