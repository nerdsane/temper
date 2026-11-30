//@ compile-flags: --crate-type=lib -Dstructure
//@ rustc-env: CARGO_PKG_NAME=temper-io
//@ check-pass
//
// The crate that does the I/O is not held to this rule.

pub fn read() -> std::io::Result<Vec<u8>> {
    std::fs::read("x")
}
