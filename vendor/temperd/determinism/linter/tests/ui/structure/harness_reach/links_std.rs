//@ compile-flags: --crate-type=lib -Dstructure_harness_reach
//@ rustc-env: CARGO_PKG_NAME=temper-check
//
// A core crate links no `std`, so nothing it runs can read a clock, a file, the network, randomness or input, and a
// static may cache what it makes of a constant. With `std` linked it could.
pub fn generated(spec: &str) -> String {
//~^ ERROR: links `std`
    spec.to_owned()
}
