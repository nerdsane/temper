//! Verify fixes preserve calls that need human review.

use core::hint::black_box;
use rand::distr::{Distribution, StandardUniform};
use std::collections::HashMap;
use std::time::{Instant, SystemTime};
use std::{env, thread};

/// No automatic rewrite: the SDK does not implement Random for tuples.
#[expect(
    dead_code,
    reason = "This compile-only fixture is checked by the linter, not executed."
)]
fn unsupported_random() -> (u32, bool) {
    rand::random()
}

/// The rand bound alone does not prove the SDK's Random bound.
#[expect(
    dead_code,
    reason = "This compile-only fixture is checked by the linter, not executed."
)]
fn generic_random<T>() -> T
where
    StandardUniform: Distribution<T>,
{
    rand::random::<T>()
}

/// Function values need review even when the direct call has a machine-applicable fix.
#[expect(
    dead_code,
    reason = "This compile-only fixture is checked by the linter, not executed."
)]
fn clock_callback() -> SystemTime {
    let now = SystemTime::now;
    now()
}

/// Automatic: rewritten.
#[must_use]
#[inline]
pub fn automatic_clock() -> SystemTime {
    ::temper_sdk::determinism::time::now()
}

/// Review-only: changing randomness must not happen automatically.
#[must_use]
#[inline]
pub fn review_random() -> u64 {
    rand::random::<u64>()
}

/// Review-only: a suggestion is shown, but the type change is visible in this
/// signature, so it must NOT be applied.
#[must_use]
#[inline]
pub fn review_instant() -> Instant {
    Instant::now()
}

/// Review-only: swapping the hasher is visible in the signature.
#[must_use]
#[inline]
pub fn review_map() -> HashMap<u8, u8> {
    HashMap::new()
}

/// Manual: no replacement exists at all.
///
/// # Errors
/// Returns the standard environment error when PATH is unavailable.
#[inline]
pub fn manual_env() -> Result<String, env::VarError> {
    env::var("PATH")
}

/// Start a thread; this API has no deterministic replacement.
#[inline]
pub fn manual_thread() {
    thread::spawn(|| {});
}

fn main() {
    let _samples = black_box((
        automatic_clock(),
        review_random(),
        review_instant(),
        review_map(),
        manual_env(),
    ));
    manual_thread();
}
