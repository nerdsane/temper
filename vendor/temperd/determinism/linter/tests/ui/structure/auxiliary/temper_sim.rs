//@ compile-flags: --remap-path-prefix=tests/ui/structure/auxiliary/temper_sim.rs=crates/temper-sim/src/lib.rs
//@ aux-build: temperd_dst.rs
// Stands in for the simulator: what it runs, what it hands on, and what it should not.
#![crate_type = "lib"]

pub use temperd_dst::schedule::Schedule;
pub use temperd_dst::Cluster as HandedOnByMistake;
pub use temperd_dst::Step;

pub fn run() {}

pub type Mine = temperd_dst::Handle;

pub fn hand() -> temperd_dst::Handle {
    temperd_dst::Handle { nodes: 0, run: || {} }
}

pub const RUN: fn(&temperd_dst::Handle) = |_| {};
