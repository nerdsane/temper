//@ compile-flags: --remap-path-prefix=tests/ui/structure/auxiliary/temperd_dst.rs=vendor/temperd/crates/dst/src/lib.rs
// Stands in for the runtime's harness.
#![crate_type = "lib"]

pub struct Cluster;
impl Cluster {
    pub fn run(&self) {}
}

pub enum Step {
    Crash,
}

pub mod schedule {
    pub struct Schedule;
    impl Schedule {
        pub fn choose(&self) {}
    }
}
