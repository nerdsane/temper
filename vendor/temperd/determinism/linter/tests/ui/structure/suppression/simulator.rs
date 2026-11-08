//@ compile-flags: --crate-type=lib -Dstructure
//@ rustc-env: CARGO_PKG_NAME=temper-sim
//@ check-pass
//
// The rule is for the crates that decide.
#[allow(unused_mut)]
pub fn plain() {}
