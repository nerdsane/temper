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

// A value that runs the harness in every way that needs no path to it.
#[derive(Clone)]
pub struct Handle {
    pub nodes: u8,
    pub run: fn(),
}
impl Iterator for Handle {
    type Item = u8;
    fn next(&mut self) -> Option<u8> {
        None
    }
}
impl core::ops::Add<u8> for Handle {
    type Output = u8;
    fn add(self, _: u8) -> u8 {
        0
    }
}
