//@ compile-flags: --crate-type=lib -Dstructure_harness_reach
//@ rustc-env: CARGO_PKG_NAME=temper-sim
//@ aux-build: ../auxiliary/sneaky/temperd_dst.rs
//
// Nor the runtime's.
pub fn first_item() -> u128 {
//~^ ERROR: links a crate named `temperd_dst` that is not that crate
    temperd_dst::now_ms()
}
