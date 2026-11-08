//@ compile-flags: --crate-type=lib -Dstructure_harness_reach
//@ rustc-env: CARGO_PKG_NAME=temper-kernel
//@ aux-build: ../auxiliary/helper.rs
//@ aux-build: ../auxiliary/temper_egress.rs
//@ aux-build: ../auxiliary/temper_io.rs
//@ aux-build: ../auxiliary/temperd_dst.rs
//
// A kernel crate calls no dependency its row does not name, so whatever a helper crate
// does inside, and whatever it hands out, the call is what shows.
use std::io::Read as _;
//~^ ERROR: links `helper`
//~| ERROR: links `temper_egress`
//~| ERROR: links `temper_io`
//~| ERROR: links `temperd_dst`

pub fn a_number() -> u128 {
    helper::now_ms()
    //~^ ERROR: reaches `helper::now_ms`
}

pub fn a_function_pointer() -> u32 {
    (helper::PID)() + helper::PID_CONST() + helper::pid_function()()
    //~^ ERROR: reaches `helper::pid_function`
    //~| ERROR: reaches `helper::PID`
    //~| ERROR: reaches `helper::PID`
    //~| ERROR: reaches `helper::PID_CONST`
}

pub fn a_hidden_file() -> bool {
    let mut read = Vec::new();
    helper::opened().read_to_end(&mut read).is_ok() && helper::boxed().read_to_end(&mut read).is_ok()
    //~^ ERROR: reaches `helper::opened::{opaque#0}`
    //~| ERROR: reaches `helper::opened`
    //~| ERROR: reaches `helper::boxed`
}

pub fn a_foreign_function() -> i32 {
    unsafe { helper::getpid() }
    //~^ ERROR: reaches `helper::getpid`
}

pub fn production_that_does_io() {
    temper_io::read();
    //~^ ERROR: reaches `temper_io::read`
}

pub fn the_harness() {
    temperd_dst::Cluster.run();
    //~^ ERROR: reaches `temperd_dst::Cluster`
    //~| ERROR: reaches `temperd_dst::Cluster::run`
}

// A crate that goes out through the I/O crate takes whoever calls it out too.
pub fn through_the_door() {
    temper_egress::send()
    //~^ ERROR: reaches `temper_egress::send`
}
