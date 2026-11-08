//@ compile-flags: --crate-type=lib -Dstructure_world_reach
//@ rustc-env: CARGO_PKG_NAME=temper-sim
//@ aux-build: ../auxiliary/hands_out_the_world.rs
//
// By resolved path: renames, re-exports, aliases, macros, and a dependency's own
// re-export all land on the same definition, and each message says where it really is.
#![allow(determinism)]

use std::io::Read as _;
//~^ ERROR: reaches `std::io::Read`
use std::time::Instant as NotAClock;
//~^ ERROR: reaches `std::time::Instant`

mod reexported {
    pub use std::fs::File as NotAFile;
    //~^ ERROR: reaches `std::fs::File`
}
type AlsoNotAFile = std::fs::File;
//~^ ERROR: reaches `std::fs::File`

pub fn threads() {
    let by_value = std::thread::yield_now;
    //~^ ERROR: reaches `std::thread::functions::yield_now`
    by_value();
}

pub fn clocks() {
    let _ = NotAClock::now();
    //~^ ERROR: reaches `std::time::Instant`
    //~| ERROR: reaches `std::time::Instant::now`
    //~| ERROR: reaches `std::time::Instant`
    let _ = std::time::SystemTime::UNIX_EPOCH;
    //~^ ERROR: reaches `std::time::SystemTime::UNIX_EPOCH`
    //~| ERROR: reaches `std::time::SystemTime`
    //~| ERROR: reaches `std::time::SystemTime`
}

pub fn sockets_and_processes() {
    let _ = std::net::UdpSocket::bind::<&str>;
    //~^ ERROR: reaches `std::net::udp::UdpSocket::bind`
    //~| ERROR: reaches `std::net::udp::UdpSocket`
    let _ = std::process::Command::new::<&str>;
    //~^ ERROR: reaches `std::process::Command::new`
    //~| ERROR: reaches `std::process::Command`
}

pub fn files() {
    let _ = reexported::NotAFile::open::<&str>;
    //~^ ERROR: reaches `std::fs::File::open`
    //~| ERROR: reaches `std::fs::File`
    let _ = AlsoNotAFile::create::<&str>;
    //~^ ERROR: reaches `std::fs::File::create`
}

pub fn randomness() -> u8 {
    rand::random()
    //~^ ERROR: reaches `rand::random`
}

pub fn tasks() {
    let _ = tokio::spawn(async {});
    //~^ ERROR: reaches `tokio::runtime::task::join::JoinHandle`
    //~| ERROR: reaches `tokio::task::spawn::spawn`
}

macro_rules! from_a_macro {
    () => {
        std::process::id()
    };
}
pub fn in_a_macro() -> u32 {
    from_a_macro!()
    //~^ ERROR: reaches `std::process::id`
}

// What leaves the language names nothing a path could show.
extern "C" {
//~^ ERROR: leaves the language by `extern` or `asm!`
    fn clock_gettime(id: i32, at: *mut u8) -> i32;
}
std::arch::global_asm!("");
//~^ ERROR: leaves the language by `extern` or `asm!`

pub fn outside_the_language() -> u64 {
    // SAFETY: never run; this file is only compiled.
    unsafe {
        let _ = clock_gettime(0, std::ptr::null_mut());
        std::arch::asm!("nop");
        //~^ ERROR: leaves the language by `extern` or `asm!`
        std::arch::x86_64::_rdtsc()
        //~^ ERROR: reaches `core::core_arch::x86::rdtsc::_rdtsc`
    }
}

// A dependency hands out the world, under its own name or with no name at all.
pub fn through_a_dependency() {
    hands_out_the_world::give_way();
    //~^ ERROR: reaches `std::thread::functions::yield_now`
    let file = hands_out_the_world::open();
    //~^ ERROR: reaches `std::fs::File`
    let mut buffer = Vec::new();
    let _ = (&file).read_to_end(&mut buffer);
    //~^ ERROR: reaches `std::io::Read::read_to_end`
    //~| ERROR: reaches `std::io::error::Error`
    //~| ERROR: reaches `std::fs::File`
    //~| ERROR: reaches `std::fs::File`
}
