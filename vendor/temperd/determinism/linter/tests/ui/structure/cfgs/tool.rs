//@ compile-flags: --crate-type=lib -Dstructure
//@ rustc-env: CARGO_PKG_NAME=temper-v2
//
// Nor the build's own tool.

#[cfg(unix)]
//~^ ERROR: unexpected `cfg` condition name: `unix`
pub fn on_this_machine() {}
