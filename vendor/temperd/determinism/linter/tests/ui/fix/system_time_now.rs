//@ compile-flags: --crate-type=lib
//
// The `.fixed` snapshot beside this file records the rewrite, and ui_test
// recompiles it to prove the result resolves against the real `determinism`
// crate rather than merely looking plausible.

use std::time::SystemTime;

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn direct() -> SystemTime {
    SystemTime::now()
    //~^ ERROR: call to nondeterministic `std::time::SystemTime::now`
}

type Clock = SystemTime;

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn through_alias() -> Clock {
    Clock::now()
    //~^ ERROR: call to nondeterministic `std::time::SystemTime::now`
}

// Not flagged, so the fix must leave it byte-identical.
#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn epoch() -> SystemTime {
    SystemTime::UNIX_EPOCH
}
