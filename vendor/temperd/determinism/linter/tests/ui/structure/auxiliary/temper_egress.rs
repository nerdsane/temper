//@ compile-flags: --remap-path-prefix=tests/ui/structure/auxiliary/temper_egress.rs=crates/temper-egress/src/lib.rs
// Stands in for a production crate that goes out through the crate that does the I/O.
#![crate_type = "lib"]

pub fn send() {}
