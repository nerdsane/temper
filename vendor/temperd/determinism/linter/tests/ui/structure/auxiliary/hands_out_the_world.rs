// A dependency that names the world so its user need not.
#![crate_type = "lib"]

pub use std::thread::yield_now as give_way;

pub fn open() -> std::fs::File {
    loop {}
}

pub type AliasToFile = std::fs::File;
