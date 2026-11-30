//@ compile-flags: --crate-type=lib -Dstructure
//@ rustc-env: CARGO_PKG_NAME=temper-host
//@ aux-build: ../auxiliary/temperd_dst.rs
//@ aux-build: ../auxiliary/temperd_ownership.rs
//
// The crate that runs on the runtime may use what its row names of it, and never its harness.

pub fn uses_what_its_row_names() -> temperd_ownership::Now {
//~^ ERROR: links `temperd_dst`
    temperd_ownership::Now::sample()
}

pub fn uses_what_its_row_does_not(process: temperd_ownership::Process) -> temperd_ownership::Process {
//~^ ERROR: reaches `temperd_ownership::Process`
//~| ERROR: reaches `temperd_ownership::Process`
//~| ERROR: reaches `temperd_ownership::Process`
    process
}

pub fn uses_the_harness(cluster: &temperd_dst::Cluster) {
//~^ ERROR: reaches `temperd_dst::Cluster`
//~| ERROR: reaches `temperd_dst::Cluster`
    cluster.run();
    //~^ ERROR: reaches `temperd_dst::Cluster::run`
}
