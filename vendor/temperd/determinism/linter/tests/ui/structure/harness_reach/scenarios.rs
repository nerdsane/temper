//@ compile-flags: --crate-type=lib -Dstructure
//@ rustc-env: CARGO_PKG_NAME=temper-scenarios
//@ aux-build: ../auxiliary/temper_kernel.rs
//@ aux-build: ../auxiliary/temper_io.rs
//@ aux-build: ../auxiliary/temper_sim.rs
//@ aux-build: ../auxiliary/temperd_dst.rs
//
// A scenario calls the simulator and production crates, and a re-export is seen through.
#![allow(determinism)]
//~^ ERROR: links `temper_io`
//~| ERROR: links `rand`

use temper_kernel::Txn;
use temper_sim::{Schedule, Step};

use temperd_dst as harness;
//~^ ERROR: reaches `temperd_dst`
use temper_sim::HandedOnByMistake;
//~^ ERROR: reaches `temperd_dst::Cluster`

pub fn what_a_scenario_may_do(transaction: &impl Txn, schedule: &Schedule) -> Step {
    let _ = transaction;
    schedule.choose();
    temper_sim::run();
    Step::Crash
}

pub fn past_the_simulator(cluster: &HandedOnByMistake) {
//~^ ERROR: reaches `temperd_dst::Cluster`
//~| ERROR: reaches `temperd_dst::Cluster`
    cluster.run();
    //~^ ERROR: reaches `temperd_dst::Cluster::run`
    harness::Cluster.run();
    //~^ ERROR: reaches `temperd_dst::Cluster::run`
    //~| ERROR: reaches `temperd_dst::Cluster`
}

pub fn past_production() {
    temper_io::read();
    //~^ ERROR: reaches `temper_io::read`
}

pub fn through_another_crate() -> u8 {
    rand::random()
    //~^ ERROR: reaches `rand::random`
}

macro_rules! from_a_macro {
    () => {
        temperd_dst::Cluster.run()
    };
}
pub fn in_a_macro() {
    from_a_macro!();
    //~^ ERROR: reaches `temperd_dst::Cluster`
    //~| ERROR: reaches `temperd_dst::Cluster::run`
}
