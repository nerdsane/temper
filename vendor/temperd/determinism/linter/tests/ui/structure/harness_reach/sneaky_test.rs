//@ compile-flags: --crate-type=lib -Dstructure_harness_reach
//@ rustc-env: CARGO_PKG_NAME=temper-sim
//@ aux-build: ../auxiliary/sneaky/test.rs
//
// Nor the name of what a test harness links.
pub fn first_item() -> u128 {
//~^ ERROR: links a crate named `test` that is not that crate
    test::now_ms()
}
