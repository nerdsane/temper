//@ compile-flags: --crate-type=lib -Dstructure --force-warn=unsafe_code
//@ rustc-env: CARGO_PKG_NAME=temper-kernel
//
// A forced warning lowers a `forbid`, in a manifest's `[lints]` or in the code.
#![forbid(unsafe_code)]
//~^ ERROR: `unsafe_code` is set to force-warn
pub unsafe fn f() {}
