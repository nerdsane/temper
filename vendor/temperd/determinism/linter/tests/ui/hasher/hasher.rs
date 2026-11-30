//@ compile-flags: --crate-type=lib
//@no-rustfix: review-only diagnostics intentionally remain after fixes.

use std::hash::{DefaultHasher, RandomState};

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn random_state() -> RandomState {
    //~^ ERROR: use of nondeterministic `std::hash::RandomState`
    RandomState::new()
    //~^ ERROR: use of nondeterministic `std::hash::RandomState`
}

#[expect(dead_code, reason = "This compile-only fixture is checked by the linter, not executed.")]
fn default_hasher() -> DefaultHasher {
    //~^ ERROR: use of nondeterministic `std::hash::DefaultHasher`
    DefaultHasher::new()
    //~^ ERROR: use of nondeterministic `std::hash::DefaultHasher`
}
