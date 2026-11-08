//@ compile-flags: --crate-type=lib
//@ check-pass

use std::time::Duration;

#[expect(nondeterministic_thread_sleep, reason = "Exercise explicit opt-outs and expectation tracking for this lint.")]
#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn intentional_blocking_sleep() {
    std::thread::sleep(Duration::from_secs(1));
}

fn sleep(_: Duration) {}

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn unrelated_sleep() {
    sleep(Duration::from_secs(1));
}
