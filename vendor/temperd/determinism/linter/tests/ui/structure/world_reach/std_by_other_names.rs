//@ compile-flags: --crate-type=lib -Dstructure_world_reach
//@ rustc-env: CARGO_PKG_NAME=temper-sim
//
// What reaches the world without naming `std::fs`, `std::time` or `std::process`. All of
// `std` is the world but what is known not to be, so none of this had to be thought of.
#![allow(determinism)]

use std::path::Path;
//~^ ERROR: reaches `std::path::Path`
use std::sync::mpsc;
//~^ ERROR: reaches `std::sync::mpsc`
use std::sync::{Condvar, Mutex};
//~^ ERROR: reaches `std::sync::poison::condvar::Condvar`
//~| ERROR: reaches `std::sync::poison::mutex::Mutex`
use std::time::Duration;

pub fn files(path: &Path) -> bool {
//~^ ERROR: reaches `std::path::Path`
    path.exists()
    //~^ ERROR: reaches `std::path::Path::exists`
    //~| ERROR: reaches `std::path::Path`
}

pub fn directories(path: &Path) -> bool {
//~^ ERROR: reaches `std::path::Path`
    path.is_dir()
    //~^ ERROR: reaches `std::path::Path::is_dir`
    //~| ERROR: reaches `std::path::Path`
}

pub fn links(path: &Path) -> bool {
//~^ ERROR: reaches `std::path::Path`
    path.read_link().is_ok()
    //~^ ERROR: reaches `std::path::Path::read_link`
    //~| ERROR: reaches `std::path::PathBuf`
    //~| ERROR: reaches `std::io::error::Error`
    //~| ERROR: reaches `std::path::Path`
}

pub fn real_paths(path: &Path) -> bool {
//~^ ERROR: reaches `std::path::Path`
    path.canonicalize().is_ok()
    //~^ ERROR: reaches `std::path::Path::canonicalize`
    //~| ERROR: reaches `std::path::PathBuf`
    //~| ERROR: reaches `std::io::error::Error`
    //~| ERROR: reaches `std::path::Path`
}

pub fn input() -> bool {
    std::io::stdin().read_line(&mut String::new()).is_ok()
    //~^ ERROR: reaches `std::io::stdio::Stdin::read_line`
    //~| ERROR: reaches `std::io::error::Error`
    //~| ERROR: reaches `std::io::stdio::Stdin`
    //~| ERROR: reaches `std::io::stdio::stdin`
}

pub fn pipes() -> bool {
    std::io::pipe().is_ok()
    //~^ ERROR: reaches `std::io::pipe::PipeReader`
    //~| ERROR: reaches `std::io::pipe::PipeWriter`
    //~| ERROR: reaches `std::io::error::Error`
    //~| ERROR: reaches `std::io::pipe::pipe`
}

pub fn a_clock_in_a_channel(receiver: &mpsc::Receiver<u8>) -> bool {
//~^ ERROR: reaches `std::sync::mpsc::Receiver`
    receiver.recv_timeout(Duration::from_millis(5)).is_ok()
    //~^ ERROR: reaches `std::sync::mpsc::Receiver::recv_timeout`
    //~| ERROR: reaches `std::sync::mpsc::RecvTimeoutError`
    //~| ERROR: reaches `std::sync::mpsc::Receiver`
}

pub fn a_clock_in_a_condvar(mutex: &Mutex<u8>, condvar: &Condvar) -> bool {
//~^ ERROR: reaches `std::sync::poison::mutex::Mutex`
//~| ERROR: reaches `std::sync::poison::condvar::Condvar`
    let Ok(guard) = mutex.lock() else {
    //~^ ERROR: reaches `std::sync::poison::mutex::Mutex::lock`
    //~| ERROR: reaches `std::sync::poison::mutex::MutexGuard`
    //~| ERROR: reaches `std::sync::poison::PoisonError`
    //~| ERROR: reaches `std::sync::poison::mutex::Mutex`
        return false;
    };
    condvar.wait_timeout(guard, Duration::from_millis(5)).is_ok()
    //~^ ERROR: reaches `std::sync::poison::condvar::Condvar::wait_timeout`
    //~| ERROR: reaches `std::sync::poison::mutex::MutexGuard`
    //~| ERROR: reaches `std::sync::WaitTimeoutResult`
    //~| ERROR: reaches `std::sync::poison::PoisonError`
    //~| ERROR: reaches `std::sync::poison::condvar::Condvar`
    //~| ERROR: reaches `std::sync::poison::mutex::MutexGuard`
}

pub fn the_environment() -> bool {
    std::env::var("X").is_ok()
    //~^ ERROR: reaches `std::env::VarError`
    //~| ERROR: reaches `std::env::var`
}

pub fn arguments() -> usize {
    std::env::args().len()
    //~^ ERROR: reaches `std::env::Args`
    //~| ERROR: reaches `std::env::args`
}

pub fn where_it_runs() -> bool {
    std::env::current_dir().is_ok() || std::env::temp_dir().exists()
    //~^ ERROR: reaches `std::path::PathBuf`
    //~| ERROR: reaches `std::io::error::Error`
    //~| ERROR: reaches `std::env::current_dir`
    //~| ERROR: reaches `std::path::Path::exists`
    //~| ERROR: reaches `std::path::PathBuf`
    //~| ERROR: reaches `std::env::temp_dir`
}

pub fn hash_order() -> Vec<u8> {
    std::collections::HashMap::<u8, ()>::new().into_keys().collect()
    //~^ ERROR: reaches `std::collections::hash::map::HashMap::into_keys`
    //~| ERROR: reaches `std::collections::hash::map::IntoKeys`
    //~| ERROR: reaches `std::collections::hash::map::HashMap`
    //~| ERROR: reaches `std::hash::random::RandomState`
    //~| ERROR: reaches `std::collections::hash::map::HashMap::new`
    //~| ERROR: reaches `std::collections::hash::map::HashMap`
}

pub fn output() {
    println!("x");
    //~^ ERROR: reaches `std::io::stdio::_print`
}
