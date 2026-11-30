//@ compile-flags: --crate-type=lib -Dstructure
//@ rustc-env: CARGO_PKG_NAME=temper-host
//@ aux-build: ../auxiliary/temper_kernel.rs
//@ check-pass
//
// What production crates are for.

pub struct Real;
impl temper_kernel::Txn for Real {}
