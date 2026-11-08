//@ compile-flags: --crate-type=lib -Dstructure --check-cfg=cfg(feature,values(any()))
//@ rustc-env: CARGO_PKG_NAME=temper-sim
//
// A false `cfg` hides anything from a lint, so the simulator asks after none either.

#[cfg(feature = "real")]
//~^ ERROR: unexpected `cfg` condition name: `feature`
pub fn behind_a_feature() {
    let _ = std::fs::read("x");
}

#[cfg(not(debug_assertions))]
//~^ ERROR: unexpected `cfg` condition name: `debug_assertions`
pub fn only_in_release() {}

#[cfg(windows)]
//~^ ERROR: unexpected `cfg` condition name: `windows`
pub fn on_a_machine_nobody_runs() {}
