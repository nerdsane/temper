//@ compile-flags: --crate-type=lib -Dstructure_world_reach
//@ rustc-env: CARGO_PKG_NAME=temper-sim
//@ aux-build: ../auxiliary/hands_out_the_world.rs
//
// A dependency's alias names the world where no value shows it.
pub struct AField(pub hands_out_the_world::AliasToFile);
//~^ ERROR: reaches `std::fs::File`

pub fn in_a_signature(_: &hands_out_the_world::AliasToFile) {}
//~^ ERROR: reaches `std::fs::File`
//~| ERROR: reaches `std::fs::File`
