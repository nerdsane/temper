//@ compile-flags: --crate-type=lib -Dstructure_harness_reach
//@ rustc-env: CARGO_PKG_NAME=temper-v2
//@ aux-build: ../auxiliary/helper.rs
//
// The tool is standard library only.
pub fn first_item() -> u128 {
//~^ ERROR: links `helper`
    helper::now_ms()
    //~^ ERROR: reaches `helper::now_ms`
}
