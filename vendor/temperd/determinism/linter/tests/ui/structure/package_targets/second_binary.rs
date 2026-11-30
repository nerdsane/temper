//@ compile-flags: --crate-type=bin --crate-name=another -Dstructure_target
//@ rustc-env: CARGO_PKG_NAME=temper-admission
//@ rustc-env: CARGO_MANIFEST_DIR=crates/temper-admission
//@ rustc-env: CARGO_CRATE_NAME=another
//
// The list does not name this one.
fn main() {}
//~^ ERROR: a package on the list builds its library and its binary
