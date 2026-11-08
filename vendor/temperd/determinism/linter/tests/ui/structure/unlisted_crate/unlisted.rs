//@ compile-flags: --crate-type=lib -Dstructure
//@ rustc-env: CARGO_PKG_NAME=a-new-crate
//
// A new crate is held to no rule until the list names it, and the group says so.
pub fn first_item() {}
//~^ ERROR: the list of crates has no row for this package
