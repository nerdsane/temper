//@ compile-flags: --crate-type=lib -Dstructure_harness_reach
//@ rustc-env: CARGO_PKG_NAME=temper-scenarios
//@ aux-build: ../auxiliary/sneaky/temper_sim.rs
//
// Nor is the simulator's name.
pub fn first_item() -> u128 {
//~^ ERROR: links a crate named `temper_sim` that is not that crate
    temper_sim::now_ms()
}
