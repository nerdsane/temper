//@ compile-flags: --crate-type=lib -Dstructure_harness_reach
//@ rustc-env: CARGO_PKG_NAME=temper-host
//@ aux-build: ../auxiliary/temper_kernel.rs
//@ aux-build: ../auxiliary/temper_io.rs
//
// What decides calls what else decides, and the crate that does I/O is not among those.
pub fn real_input() {
//~^ ERROR: links `temper_io`
    temper_io::read();
    //~^ ERROR: reaches `temper_io::read`
}

pub fn a_decision(transaction: &impl temper_kernel::Txn) {
    let _ = transaction;
}
