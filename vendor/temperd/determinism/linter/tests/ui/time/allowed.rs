//@ compile-flags: --crate-type=lib
//@ check-pass
//
// Forms that must never be flagged. False positives are the primary failure
// mode for a determinism lint, so the allowed cases are tested as deliberately
// as the flagged ones.

use std::time::{Duration, SystemTime};

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn epoch() -> SystemTime {
    SystemTime::UNIX_EPOCH
}

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn arithmetic(base: SystemTime) -> SystemTime {
    base + Duration::from_secs(1)
}

/// An identically named method on an unrelated type.
struct Counter;

impl Counter {
    fn now() -> u32 {
        0
    }
}

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn unrelated_now() -> u32 {
    Counter::now()
}

/// A free function named `now` in the local crate.
fn now() -> u8 {
    0
}

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn local_now() -> u8 {
    now()
}

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn sdk_elapsed() {
    let instant = temper_sdk::determinism::time::Instant::now();
    let _ = instant.elapsed();
    let _ = temper_sdk::determinism::time::Instant::elapsed(&instant);
    let _ = temper_sdk::determinism::time::Instant::elapsed;
    let timestamp = temper_sdk::determinism::time::now();
    let _ = temper_sdk::determinism::time::now().duration_since(timestamp);
}

impl Counter {
    fn elapsed(&self) -> u32 { 0 }
}

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn unrelated_elapsed() -> u32 {
    Counter.elapsed()
}

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn explicit_durations(wall: SystemTime, instant: std::time::Instant) {
    let _ = wall.duration_since(SystemTime::UNIX_EPOCH);
    let _ = instant.duration_since(instant);
}

#[expect(nondeterministic_system_time_elapsed, reason = "Exercise explicit opt-outs and expectation tracking for this lint.")]
#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn expected_wall(time: SystemTime) {
    let _ = time.elapsed();
}

#[expect(nondeterministic_instant_elapsed, reason = "Exercise explicit opt-outs and expectation tracking for this lint.")]
#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn expected_monotonic(time: std::time::Instant) {
    let _ = time.elapsed();
}
