//@ compile-flags: --remap-path-prefix=tests/ui/structure/auxiliary/temper_check.rs=crates/temper-check/src/lib.rs
// Stands in for a core crate: what it makes of a spec, with no `std` below it to read anything else by.
#![crate_type = "lib"]
#![no_std]

extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;

pub fn generated(spec: &str) -> String {
    let mut text = String::from(spec);
    text.push_str("\n// generated");
    text
}

pub fn loaded(text: &str) -> Vec<u8> {
    text.bytes().collect()
}
