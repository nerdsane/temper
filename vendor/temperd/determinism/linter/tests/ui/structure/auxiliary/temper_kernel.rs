//@ compile-flags: --remap-path-prefix=tests/ui/structure/auxiliary/temper_kernel.rs=crates/temper-kernel/src/lib.rs
// Stands in for the crate that defines the seam.
#![crate_type = "lib"]

pub trait ActorMachine {}
pub trait Txn {}
