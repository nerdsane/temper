//@ compile-flags: --crate-type=lib -Dstructure
//@ rustc-env: CARGO_PKG_NAME=temper-scenarios
//@ error-in-other-file: reaches `std::collections::hash::map::HashMap::into_keys`
//@ error-in-other-file: reaches `std::collections::hash::map::IntoKeys`
//@ error-in-other-file: reaches `std::collections::hash::map::HashMap`
//@ error-in-other-file: reaches `std::hash::random::RandomState`
//@ error-in-other-file: reaches `std::collections::hash::map::HashMap::new`
//@ error-in-other-file: reaches `std::collections::hash::map::HashMap`
//
// A sample folder may plant a decision in hash order, and nothing else may.
#![allow(determinism)]

#[path = "../../../../scenarios/sim/foundation/hash_order.rs"]
pub mod a_sample;
#[path = "../../../../scenarios/sim/not_a_sample_of_hash_order.rs"]
pub mod not_a_sample;
