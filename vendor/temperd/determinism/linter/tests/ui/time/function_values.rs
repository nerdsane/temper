//@ compile-flags: --crate-type=lib
//@no-rustfix: function values deliberately have no automatic rewrite.

use std::time::SystemTime as Clock;
pub use std::process::id as process_id;

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn binding() {
    let now = Clock::now;
    //~^ ERROR: reference to nondeterministic `std::time::SystemTime::now`
    let _ = now();
}

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn callback() {
    let clock = std::sync::OnceLock::new();
    clock.get_or_init(Clock::now);
    //~^ ERROR: reference to nondeterministic `std::time::SystemTime::now`
}

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn reexport() {
    let id = process_id;
    //~^ ERROR: reference to nondeterministic `std::process::id`
    let _ = id();
}

#[expect(nondeterministic_system_time_now, reason = "Exercise explicit opt-outs and expectation tracking for this lint.")]
#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn expected() {
    let _ = Clock::now;
}

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn direct() {
    let _ = Clock::now();
    //~^ ERROR: call to nondeterministic `std::time::SystemTime::now`
}
