//@ compile-flags: --crate-type=lib -Dstructure_second_implementation
//@ rustc-env: CARGO_PKG_NAME=temper-host
//@ aux-build: ../auxiliary/temper_kernel.rs
//
// Production code may implement the seam, but not hand the behaviour on: with this,
// a scenario supplies the mock through `impl Behaviour`, with no `impl Txn` of its own.
pub trait Behaviour {}

pub struct Adapter<T>(pub T);
impl<T: Behaviour> temper_kernel::Txn for Adapter<T> {}
//~^ ERROR: an implementation of `Txn` over a type another crate can supply

pub struct Const<const N: usize>;
impl<const N: usize> temper_kernel::ActorMachine for Const<N> {}
//~^ ERROR: an implementation of `ActorMachine` over a type another crate can supply

// A lifetime supplies no behaviour.
pub struct Borrowing<'a>(pub &'a u8);
impl temper_kernel::Txn for Borrowing<'_> {}
impl<'a> temper_kernel::ActorMachine for Borrowing<'a> {}
