//@ compile-flags: --crate-type=lib -Dstructure
//@ rustc-env: CARGO_PKG_NAME=temper-scenarios
//@ aux-build: ../auxiliary/temper_kernel.rs
//
// However the trait is named and however the impl is written, it resolves to the
// same trait.

use temper_kernel::ActorMachine as Renamed;
use temper_kernel::{ActorMachine, Txn};

mod reexported {
    pub use temper_kernel::Txn as Transaction;
}

pub struct Mock;

impl ActorMachine for Mock {}
//~^ ERROR: a second implementation of `ActorMachine`
impl Txn for Mock {}
//~^ ERROR: a second implementation of `Txn`

pub struct UnderAnotherName;

impl Renamed for UnderAnotherName {}
//~^ ERROR: a second implementation of `ActorMachine`
impl reexported::Transaction for UnderAnotherName {}
//~^ ERROR: a second implementation of `Txn`

pub struct Blanket<T>(T);

impl<T> Txn for Blanket<T> {}
//~^ ERROR: a second implementation of `Txn`
//~| ERROR: an implementation of `Txn` over a type another crate can supply

macro_rules! whole_impl {
    ($for_type:ty) => {
        impl temper_kernel::ActorMachine for $for_type {}
    };
}
macro_rules! trait_from_input {
    ($of_trait:path, $for_type:ty) => {
        impl $of_trait for $for_type {}
    };
}

pub struct FromAMacro;

whole_impl!(FromAMacro);
//~^ ERROR: a second implementation of `ActorMachine`
trait_from_input!(temper_kernel::Txn, FromAMacro);
//~^ ERROR: a second implementation of `Txn`

// A `#[path]` can't place code in a sample folder it is not in.
//@ error-in-other-file: a second implementation of `Txn`
#[path = "../../../../scenarios/sim/foundation/../not_a_sample.rs"]
mod not_a_sample;
