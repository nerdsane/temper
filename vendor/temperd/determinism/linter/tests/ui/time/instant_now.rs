//@ compile-flags: --crate-type=lib
//@no-rustfix: review-only diagnostics intentionally remain after fixes.

use std::time::Instant;

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn elapsed() -> Instant {
    Instant::now()
    //~^ ERROR: call to nondeterministic `std::time::Instant::now`
}
