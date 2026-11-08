//@ compile-flags: --crate-type=lib
//@ rustc-env: DETERMINISM_STRUCTURE=1
//@ rustc-env: CARGO_PKG_NAME=temper-kernel
//@ check-pass
//
// Setting the other group aside is the gate's doing, so it is not a kernel crate lowering a lint.
pub fn first_item() {}
