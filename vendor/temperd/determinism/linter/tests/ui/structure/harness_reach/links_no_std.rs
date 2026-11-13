//@ compile-flags: --crate-type=lib -Dstructure_harness_reach
//@ rustc-env: CARGO_PKG_NAME=temper-check
//@ check-pass
//
// A core crate links `core` and `alloc`, and no `std`.
#![no_std]

extern crate alloc;

pub fn generated(spec: &str) -> alloc::string::String {
    alloc::string::String::from(spec)
}
