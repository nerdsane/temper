//@ compile-flags: --crate-type=lib -Dstructure
//@ rustc-env: CARGO_PKG_NAME=temper-kernel
//@ check-pass
//
// What does not panic, and a method that only shares a name.

pub struct Mine;
impl Mine {
    pub fn unwrap(self) {}
}

pub fn fine(option: Option<u8>, result: Result<u8, u8>) -> (u8, u8, u8) {
    Mine.unwrap();
    (option.unwrap_or(0), result.unwrap_or_default(), option.unwrap_or_else(|| 1))
}
