//@ compile-flags: --crate-type=lib --force-warn=structure --force-warn=determinism
//@ rustc-env: CARGO_PKG_NAME=temper-kernel
//@ check-pass
//
// What switches a group of this linter on lowers nothing.
pub fn first_item() {}
