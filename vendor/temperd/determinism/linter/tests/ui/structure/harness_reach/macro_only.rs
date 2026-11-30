//@ compile-flags: --crate-type=lib -Dstructure_harness_reach
//@ rustc-env: CARGO_PKG_NAME=temper-scenarios
//@ aux-build: ../auxiliary/helper.rs
//
// A dependency used only for a macro leaves no path to see, and a proc macro has already
// run by the time a lint looks, so linking it counts.
pub fn first_item() -> u8 {
//~^ ERROR: links `helper`
    helper::only_a_macro!()
}
