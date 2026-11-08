//@ compile-flags: --crate-type=lib -Dstructure
//@ rustc-env: CARGO_PKG_NAME=temper-kernel
//@ check-pass
//
// Derives write these for themselves, the compiler writes one when it lowers `?`, and
// raising a lint lowers nothing.
#![deny(unused_mut)]
#![forbid(unsafe_code)]

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Plain;

#[derive(Clone, Debug, PartialEq)]
pub enum Kinds {
    One(u8),
    Two { value: u8 },
}

pub fn asks(given: Option<u8>) -> Option<u8> {
    Some(given?)
}
