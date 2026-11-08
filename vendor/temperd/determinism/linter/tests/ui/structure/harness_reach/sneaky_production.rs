//@ compile-flags: --crate-type=lib -Dstructure_harness_reach
//@ rustc-env: CARGO_PKG_NAME=temper-scenarios
//@ aux-build: ../auxiliary/sneaky/temper_ir.rs
//
// A name is not where a crate is from.
pub fn first_item() -> u128 {
//~^ ERROR: links a crate named `temper_ir` that is not that crate
    temper_ir::now_ms()
}
