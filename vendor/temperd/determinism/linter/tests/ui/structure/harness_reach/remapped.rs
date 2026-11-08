//@ compile-flags: --crate-type=lib -Dstructure_harness_reach --remap-path-prefix=/anywhere=/elsewhere
//@ rustc-env: CARGO_PKG_NAME=temper-scenarios
//
// A path in a crate's metadata says where it is from, unless the build remapped it.
pub fn first_item() {}
//~^ ERROR: `--remap-path-prefix` can say a crate is from where it is not
