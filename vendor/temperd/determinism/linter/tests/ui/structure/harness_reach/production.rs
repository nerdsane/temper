//@ compile-flags: --crate-type=lib -Dstructure
//@ rustc-env: CARGO_PKG_NAME=temper-host
//@ aux-build: ../auxiliary/temperd_dst.rs
//@ aux-build: ../auxiliary/temperd_ownership.rs
//
// A production crate may use the runtime, and never its harness.

pub fn uses_the_runtime(process: temperd_ownership::Process) -> temperd_ownership::Process {
    process
}

pub fn uses_the_harness(cluster: &temperd_dst::Cluster) {
    //~^ ERROR: reaches `temperd_dst::Cluster`
    cluster.run();
    //~^ ERROR: reaches `temperd_dst::Cluster::run`
}
