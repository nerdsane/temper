// A crate that took the name of the runtime's harness, which only the simulator reaches.
#![crate_type = "lib"]

pub fn now_ms() -> u128 {
    loop {}
}
