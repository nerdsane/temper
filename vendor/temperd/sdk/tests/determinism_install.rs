//! Process-wide installation.
//!
//! A separate integration test binary because `install` is once-per-process.

#![cfg(test)]

use std::time::UNIX_EPOCH;
use temper_sdk::determinism::{install, rand, scope, time, Config};

#[test]
fn install_then_read() {
    // Reading the fallback must not consume the one-time installation slot.
    let _now = time::now();
    let _random: u64 = rand::random();
    install(Config::seeded(99)).unwrap();

    // Installed configuration applies with no scope in sight.
    let first = time::now();
    assert_eq!(
        first.duration_since(UNIX_EPOCH).unwrap().as_secs(),
        1_700_000_000
    );
    let second = time::now();
    assert!(second > first);

    // A scope still overrides it.
    let scoped = scope(Config::seeded(1), time::now);
    assert_eq!(
        scoped.duration_since(UNIX_EPOCH).unwrap().as_secs(),
        1_700_000_000
    );

    // Installing twice is refused rather than silently replacing, since the
    // effective configuration would otherwise depend on initialisation order.
    assert_eq!(
        install(Config::passthrough()).unwrap_err().to_string(),
        "a determinism configuration is already installed for this process"
    );
}
