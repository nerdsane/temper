//@ compile-flags: --remap-path-prefix=tests/ui/structure/auxiliary/temper_io.rs=crates/temper-io/src/lib.rs
// Stands in for the production crate that does the I/O.
#![crate_type = "lib"]

pub fn read() {}
