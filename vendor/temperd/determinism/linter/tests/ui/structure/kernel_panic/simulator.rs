//@ compile-flags: --crate-type=lib -Dstructure
//@ rustc-env: CARGO_PKG_NAME=temper-sim
//@ check-pass
//
// The rule is for the crates that decide.

pub fn fine(option: Option<u8>) -> u8 {
    option.unwrap()
}
