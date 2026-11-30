//@ compile-flags: --force-warn=structure
//@ rustc-env: CARGO_PKG_NAME=temper-scenarios
//
// Forced, as a gate would run it: no attribute lowers it.
#![allow(structure, unexpected_cfgs)]

#[allow(structure_test_code, unexpected_cfgs)]
#[test]
//~^ WARN: a test function
//~| WARN: unexpected `cfg` condition name: `test`
fn suppressed() {}

#[allow(unexpected_cfgs)]
#[cfg(test)]
//~^ WARN: unexpected `cfg` condition name: `test`
mod suppressed_too {}

// Warnings alone end a compile well, and a compile-fail fixture must not.
#[expect(unused_mut)]
//~^ ERROR: this lint expectation is unfulfilled
pub fn ends_the_compile_in_an_error() {}
