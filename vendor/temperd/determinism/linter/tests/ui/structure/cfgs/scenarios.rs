//@ compile-flags: --crate-type=lib -Dstructure
//@ rustc-env: CARGO_PKG_NAME=temper-scenarios
//
// Nor the scenarios.

#[cfg(unix)]
//~^ ERROR: unexpected `cfg` condition name: `unix`
pub fn on_this_machine() {}
