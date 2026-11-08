//@ compile-flags: --crate-type=lib
//@ rustc-env: CARGO_PKG_NAME=a-new-crate
//@ check-pass
//
// A project that does not turn the group on hears nothing of it.
pub fn first_item() {}
