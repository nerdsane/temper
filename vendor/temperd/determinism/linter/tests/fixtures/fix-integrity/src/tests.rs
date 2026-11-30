use super::*;
use core::mem::size_of_val;
use temper_sdk::determinism::{scope, Config};

/// Everything runs under a seeded scope after the fix, and under real
/// system behaviour before it. Both must satisfy these assertions.
fn in_scope<T>(body: impl FnOnce() -> T) -> T {
    scope(Config::seeded(42), body)
}

#[test]
fn timestamps_are_after_the_epoch() {
    in_scope(|| {
        assert!(timestamp() > SystemTime::UNIX_EPOCH);
        assert!(aliased() > SystemTime::UNIX_EPOCH);
    });
}

#[test]
fn timestamps_do_not_go_backwards() {
    in_scope(|| {
        let first = timestamp();
        let second = timestamp();
        assert!(second >= first);
    });
}

#[test]
fn random_draws_produce_values_of_the_requested_type() {
    in_scope(|| {
        // The random API keeps its original output type.
        let value = typed_random();
        assert_eq!(size_of_val(&value), 8);
        assert_eq!(size_of_val(&inferred_random()), 4);
    });
}

#[test]
fn the_tracked_exception_still_reads_the_real_clock() {
    // Not wrapped in a scope: this one is meant to bypass the abstraction.
    assert!(real_wall_clock() > SystemTime::UNIX_EPOCH);
}
