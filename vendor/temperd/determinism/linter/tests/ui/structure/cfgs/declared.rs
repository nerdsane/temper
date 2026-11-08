//@ compile-flags: --crate-type=lib -Dstructure --check-cfg=cfg(any()) --check-cfg=cfg(windows) --check-cfg=cfg(feature,values(any()))
//@ rustc-env: CARGO_PKG_NAME=temper-kernel
//
// What a build script prints and a manifest's `check-cfg` passes declare nothing here,
// and `cfg(any())`, which turns rustc's own check off, leaves it on.

#[cfg(windows)]
//~^ ERROR: unexpected `cfg` condition name: `windows`
pub fn declared_by_name() {}

#[cfg(feature = "a_switch")]
//~^ ERROR: unexpected `cfg` condition name: `feature`
pub fn declared_with_any_value() {}

#[cfg(made_up)]
//~^ ERROR: unexpected `cfg` condition name: `made_up`
pub fn declared_by_any_name() {}

#[cfg(test)]
//~^ ERROR: unexpected `cfg` condition name: `test`
pub fn only_under_test() {}

#[cfg(doctest)]
//~^ ERROR: unexpected `cfg` condition name: `doctest`
pub fn only_for_doctests() {}

pub const ASKED_IN_AN_EXPRESSION: bool = cfg!(debug_assertions);
//~^ ERROR: unexpected `cfg` condition name: `debug_assertions`
