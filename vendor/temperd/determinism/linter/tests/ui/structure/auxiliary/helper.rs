// A dependency that carries the world for whoever calls it, with nothing of it in the
// caller's types or in any name the caller has to write.
#![crate_type = "lib"]
#![allow(determinism)]

use std::io::Read;

pub fn now_ms() -> u128 {
    loop {}
}

fn pid() -> u32 {
    std::process::id()
}
pub static PID: fn() -> u32 = pid;
pub const PID_CONST: fn() -> u32 = pid;
pub fn pid_function() -> fn() -> u32 {
    pid
}

pub fn opened() -> impl Read {
    std::io::empty()
}
pub fn boxed() -> Box<dyn Read> {
    Box::new(std::io::empty())
}

extern "C" {
    pub fn getpid() -> i32;
}

#[macro_export]
macro_rules! only_a_macro {
    () => {
        1u8
    };
}
