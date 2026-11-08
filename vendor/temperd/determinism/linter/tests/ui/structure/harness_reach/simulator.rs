//@ compile-flags: --crate-type=lib -Dstructure
//@ rustc-env: CARGO_PKG_NAME=temper-sim
//@ aux-build: ../auxiliary/temperd_dst.rs
//@ aux-build: ../auxiliary/temperd_ownership.rs
//
// The simulator runs the harness. Of the rest of the runtime, it uses what is listed.
#![allow(determinism)]

pub fn runs_the_harness(cluster: &temperd_dst::Cluster, process: temperd_ownership::Process) {
    cluster.run();
    let _ = process;
}

pub fn a_real_clock() {
    let _ = temperd_ownership::Now::sample();
    //~^ ERROR: reaches `temperd_ownership::Now`
    //~| ERROR: reaches `temperd_ownership::Now::sample`
    //~| ERROR: reaches `temperd_ownership::Now`
}
