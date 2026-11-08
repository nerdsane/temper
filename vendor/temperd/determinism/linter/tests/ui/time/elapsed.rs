//@ compile-flags: --crate-type=lib
//@no-rustfix: elapsed requires changing the receiver or the full expression.

use std::time::{Instant as Monotonic, SystemTime as Wall};

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn wall_clock(time: Wall) {
    let _ = time.elapsed();
    //~^ ERROR: call to nondeterministic `std::time::SystemTime::elapsed`
    let _ = Wall::elapsed(&time);
    //~^ ERROR: call to nondeterministic `std::time::SystemTime::elapsed`
    let elapsed = Wall::elapsed;
    //~^ ERROR: reference to nondeterministic `std::time::SystemTime::elapsed`
    let _ = elapsed(&time);
}

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn monotonic_clock(time: Monotonic) {
    let _ = time.elapsed();
    //~^ ERROR: call to nondeterministic `std::time::Instant::elapsed`
    let _ = Monotonic::elapsed(&time);
    //~^ ERROR: call to nondeterministic `std::time::Instant::elapsed`
    let elapsed = Monotonic::elapsed;
    //~^ ERROR: reference to nondeterministic `std::time::Instant::elapsed`
    let _ = elapsed(&time);
}

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn sdk_timestamp_still_has_std_elapsed() {
    let time = temper_sdk::determinism::time::now();
    let _ = time.elapsed();
    //~^ ERROR: call to nondeterministic `std::time::SystemTime::elapsed`
}

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn fixed_timestamp_still_reads_the_clock() {
    let _ = Wall::UNIX_EPOCH.elapsed();
    //~^ ERROR: call to nondeterministic `std::time::SystemTime::elapsed`
}
