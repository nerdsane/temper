//@ compile-flags: --test -Dstructure_suppression
//@ rustc-env: CARGO_PKG_NAME=temper-kernel
//@ check-pass
//
// A test build of a binary marks its `main` dead code itself, and that lowers nothing a
// crate wrote.
fn main() {}
