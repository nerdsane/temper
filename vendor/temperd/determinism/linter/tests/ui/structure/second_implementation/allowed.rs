//@ compile-flags: --crate-type=lib -Dstructure
//@ rustc-env: CARGO_PKG_NAME=temper-scenarios
//@ aux-build: ../auxiliary/temper_kernel.rs
//@ check-pass
//
// The sample folders hold samples, and a trait of the same name is another trait.

#[path = "../../../../scenarios/sim/foundation/sample.rs"]
mod foundation_sample;
#[path = "../../../../scenarios/host/conformance/sample.rs"]
mod conformance_sample;

trait ActorMachine {}
impl ActorMachine for u8 {}
