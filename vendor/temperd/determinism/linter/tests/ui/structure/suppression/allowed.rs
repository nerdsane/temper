//@ compile-flags: --crate-type=lib -Dstructure
//@ rustc-env: CARGO_PKG_NAME=temper-kernel
//@ check-pass
//
// Derives write these for themselves, and raising a lint lowers nothing.
#![deny(unused_mut)]
#![forbid(unsafe_code)]

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Plain;

#[derive(Clone, Debug, PartialEq)]
pub enum Kinds {
    One(u8),
    Two { value: u8 },
}
