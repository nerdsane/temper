//@ compile-flags: --crate-type=lib

use std::time::SystemTime;

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn direct() -> SystemTime {
    SystemTime::now()
    //~^ ERROR: call to nondeterministic `std::time::SystemTime::now`
}

// Resolution is by definition, not by source text, so an alias is still caught.
type Clock = SystemTime;

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn through_alias() -> Clock {
    Clock::now()
    //~^ ERROR: call to nondeterministic `std::time::SystemTime::now`
}

// A re-export is likewise caught.
mod reexport {
    pub use std::time::SystemTime as Timestamp;
}

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn through_reexport() -> reexport::Timestamp {
    reexport::Timestamp::now()
    //~^ ERROR: call to nondeterministic `std::time::SystemTime::now`
}
