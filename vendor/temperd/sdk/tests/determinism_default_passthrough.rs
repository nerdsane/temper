//! Default behavior without process-wide installation.

#![cfg(test)]

use std::{
    panic::catch_unwind,
    time::{SystemTime, UNIX_EPOCH},
};
use temper_sdk::determinism::{rand, scope, time, Config};

#[test]
#[expect(
    nondeterministic_system_time_now,
    reason = "Compare the default SDK clock against real system time."
)]
fn default_clock_is_system_time() {
    let before = SystemTime::now();
    let now = time::now();
    let after = SystemTime::now();
    assert!(before <= now && now <= after);
    let instant = time::Instant::now();
    assert!(time::Instant::now() >= instant);
}

#[test]
fn default_random_accessors_work() {
    let _random: u64 = rand::random();
    let _draw: u64 = rand::rng().draw();
}

#[test]
fn seeded_scope_restores_default_after_return_and_panic() {
    let seeded = || scope(Config::seeded(42), || (time::now(), rand::random::<u64>()));
    assert_eq!(seeded(), seeded());
    assert_eq!(
        seeded().0.duration_since(UNIX_EPOCH).unwrap().as_secs(),
        1_700_000_000
    );
    default_clock_is_system_time();
    assert!(catch_unwind(|| {
        scope(Config::seeded(42), || panic!("test unwind"));
    })
    .is_err());
    default_clock_is_system_time();
}
