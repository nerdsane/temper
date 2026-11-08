//@ compile-flags: --crate-type=lib
//@ rustc-env: DETERMINISM_STRUCTURE=1
//@ rustc-env: CARGO_PKG_NAME=temper-sim
//
// Nor does an attribute lower it, in a crate whose row lets it lower any other lint.
#![allow(structure)]
//~^ ERROR: incompatible with previous forbid

#[allow(structure_world_reach)]
//~^ ERROR: incompatible with previous forbid
pub fn world() -> std::io::Result<Vec<u8>> {
    std::fs::read("x")
}
