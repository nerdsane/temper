//@ compile-flags: --crate-type=lib -Dstructure
//@ rustc-env: CARGO_PKG_NAME=temper-scenarios
//@ aux-build: ../auxiliary/temper_sim.rs
//@ aux-build: ../auxiliary/temperd_dst.rs
//
// A static whose initialiser can reach a clock, a file, the network, randomness or input keeps what the first seed's
// run read for every later run in the process, so it stays a finding however far from the static the reading is: the
// simulator's world and a program's arguments too, which a scenario may read and a cache may not. So does a static
// whose value can change once made, one set anywhere but by its initialiser, and one whose initialiser takes a value
// from whoever asks first.
#![allow(determinism)]

use std::sync::OnceLock;
//~^ ERROR: reaches `std::sync::once_lock::OnceLock`

fn stamped() -> String {
    format!("{:?}", std::time::Instant::now())
    //~^ ERROR: reaches `std::time::Instant`
    //~| ERROR: reaches `std::time::Instant::now`
    //~| ERROR: reaches `std::time::Instant`
}

/// A clock, a call away.
pub fn a_clock() -> &'static str {
    static HELD: OnceLock<String> = OnceLock::new();
    //~^ ERROR: reaches `std::sync::once_lock::OnceLock`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock::new`
    HELD.get_or_init(|| stamped())
    //~^ ERROR: reaches `std::sync::once_lock::OnceLock::get_or_init`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock`
}

/// A file.
pub fn a_file() -> &'static str {
    static HELD: OnceLock<String> = OnceLock::new();
    //~^ ERROR: reaches `std::sync::once_lock::OnceLock`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock::new`
    HELD.get_or_init(|| std::fs::read_to_string("spec.qnt").unwrap_or_default())
    //~^ ERROR: reaches `std::sync::once_lock::OnceLock::get_or_init`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock`
    //~| ERROR: reaches `std::fs::read_to_string`
    //~| ERROR: reaches `std::io::error::Error`
}

/// The network.
pub fn the_network() -> &'static bool {
    static HELD: OnceLock<bool> = OnceLock::new();
    //~^ ERROR: reaches `std::sync::once_lock::OnceLock`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock::new`
    HELD.get_or_init(|| std::net::UdpSocket::bind("127.0.0.1:0").is_ok())
    //~^ ERROR: reaches `std::sync::once_lock::OnceLock::get_or_init`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock`
    //~| ERROR: reaches `std::net::udp::UdpSocket::bind`
    //~| ERROR: reaches `std::net::udp::UdpSocket`
    //~| ERROR: reaches `std::net::udp::UdpSocket`
    //~| ERROR: reaches `std::io::error::Error`
}

/// Randomness, in a map's hash order.
pub fn randomness() -> &'static Vec<u8> {
    static HELD: OnceLock<Vec<u8>> = OnceLock::new();
    //~^ ERROR: reaches `std::sync::once_lock::OnceLock`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock::new`
    HELD.get_or_init(|| std::collections::HashMap::<u8, ()>::from([(1, ()), (2, ())]).into_keys().collect())
    //~^ ERROR: reaches `std::sync::once_lock::OnceLock::get_or_init`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock`
    //~| ERROR: reaches `std::collections::hash::map::HashMap`
    //~| ERROR: reaches `std::collections::hash::map::HashMap`
    //~| ERROR: reaches `std::hash::random::RandomState`
    //~| ERROR: reaches `std::collections::hash::map::IntoKeys`
    //~| ERROR: reaches `std::collections::hash::map::HashMap::into_keys`
}

/// Input: the program's arguments, which a scenario may read and a cache may not.
pub fn input() -> &'static Vec<String> {
    static HELD: OnceLock<Vec<String>> = OnceLock::new();
    //~^ ERROR: reaches `std::sync::once_lock::OnceLock`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock::new`
    HELD.get_or_init(|| std::env::args().collect())
    //~^ ERROR: reaches `std::sync::once_lock::OnceLock::get_or_init`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock`
}

/// The simulator's seeded world, which a scenario may reach and a cache may not.
pub fn the_simulator() -> &'static () {
    static HELD: OnceLock<()> = OnceLock::new();
    //~^ ERROR: reaches `std::sync::once_lock::OnceLock`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock::new`
    HELD.get_or_init(temper_sim::run)
    //~^ ERROR: reaches `std::sync::once_lock::OnceLock::get_or_init`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock`
}

/// A value that can change once made: a count every run adds to.
pub fn a_count() -> u64 {
    static HELD: OnceLock<std::sync::atomic::AtomicU64> = OnceLock::new();
    //~^ ERROR: reaches `std::sync::once_lock::OnceLock`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock::new`
    let count = HELD.get_or_init(|| std::sync::atomic::AtomicU64::new(0));
    //~^ ERROR: reaches `std::sync::once_lock::OnceLock::get_or_init`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock`
    count.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// Set by whoever asks first, not by its initialiser.
static FIRST: OnceLock<u64> = OnceLock::new();
//~^ ERROR: reaches `std::sync::once_lock::OnceLock`
//~| ERROR: reaches `std::sync::once_lock::OnceLock`
//~| ERROR: reaches `std::sync::once_lock::OnceLock`
//~| ERROR: reaches `std::sync::once_lock::OnceLock::new`

pub fn first() -> u64 {
    *FIRST.get_or_init(|| 7)
    //~^ ERROR: reaches `std::sync::once_lock::OnceLock::get_or_init`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock`
}

pub fn set_first(seed: u64) -> bool {
    FIRST.set(seed).is_ok()
    //~^ ERROR: reaches `std::sync::once_lock::OnceLock::set`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock`
}

/// An initialiser that takes the first caller's seed, and gives it to every later one.
pub fn by_seed(seed: u64) -> u64 {
    static HELD: OnceLock<u64> = OnceLock::new();
    //~^ ERROR: reaches `std::sync::once_lock::OnceLock`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock::new`
    *HELD.get_or_init(|| seed)
    //~^ ERROR: reaches `std::sync::once_lock::OnceLock::get_or_init`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock`
}

/// Input, through a trait's method named as the initialiser: `Default::default` is core's, and the impl it lands on
/// reads the program's arguments.
pub struct Arguments(Vec<String>);

impl Default for Arguments {
    fn default() -> Self {
        Self(std::env::args().collect())
    }
}

pub fn input_by_a_trait_method() -> &'static Arguments {
    static HELD: OnceLock<Arguments> = OnceLock::new();
    //~^ ERROR: reaches `std::sync::once_lock::OnceLock`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock::new`
    HELD.get_or_init(Arguments::default)
    //~^ ERROR: reaches `std::sync::once_lock::OnceLock::get_or_init`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock`
}

/// Input, through an outside trait's impl for an outside type whose trait names a local type: `String::from(Seed)`
/// lands on `impl From<Seed> for String`, which reads the program's arguments.
pub struct Seed;

impl From<Seed> for String {
    fn from(_: Seed) -> Self {
        std::env::args().collect()
    }
}

pub fn input_by_an_outside_impl() -> &'static String {
    static HELD: OnceLock<String> = OnceLock::new();
    //~^ ERROR: reaches `std::sync::once_lock::OnceLock`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock::new`
    HELD.get_or_init(|| String::from(Seed))
    //~^ ERROR: reaches `std::sync::once_lock::OnceLock::get_or_init`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock`
}

/// Input, through an associated type of a local impl, met only as a projection: `Plain::made` is the trait's own
/// method, and what it makes is `Read`, whose `Default` reads the program's arguments.
pub trait Made {
    type Out: Default + Into<String>;

    fn made() -> String {
        Self::Out::default().into()
    }
}

pub struct Read(Vec<String>);

impl Default for Read {
    fn default() -> Self {
        Self(std::env::args().collect())
    }
}

impl From<Read> for String {
    fn from(read: Read) -> Self {
        read.0.concat()
    }
}

pub struct Plain;

impl Made for Plain {
    type Out = Read;
}

pub fn input_by_an_associated_type() -> &'static String {
    static HELD: OnceLock<String> = OnceLock::new();
    //~^ ERROR: reaches `std::sync::once_lock::OnceLock`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock::new`
    HELD.get_or_init(Plain::made)
    //~^ ERROR: reaches `std::sync::once_lock::OnceLock::get_or_init`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock`
}

/// The same through a generic function, for an outside type: `made::<u8>` names no local type, and the local trait's
/// impl for `u8` makes `Read`.
fn made<T: Made>() -> String {
    T::Out::default().into()
}

impl Made for u8 {
    type Out = Read;
}

pub fn input_by_a_generic() -> &'static String {
    static HELD: OnceLock<String> = OnceLock::new();
    //~^ ERROR: reaches `std::sync::once_lock::OnceLock`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock::new`
    HELD.get_or_init(made::<u8>)
    //~^ ERROR: reaches `std::sync::once_lock::OnceLock::get_or_init`
    //~| ERROR: reaches `std::sync::once_lock::OnceLock`
}
