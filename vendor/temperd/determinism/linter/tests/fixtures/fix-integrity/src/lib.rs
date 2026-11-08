//! Automatic clock fixes and review-only random suggestions.
//!
//! The tests below are written against *behaviour*, not against the text of
//! the call, so they pass before and after the clock fixes. Random calls stay
//! unchanged because deterministic randomness requires human review.

use std::time::SystemTime;

/// Rewritten through a type alias.
pub type Clock = SystemTime;

/// Rewritten to `::temper_sdk::determinism::time::now`.
#[must_use]
#[inline]
pub fn timestamp() -> SystemTime {
    SystemTime::now()
}

/// Read time through the alias.
#[must_use]
#[inline]
pub fn aliased() -> Clock {
    Clock::now()
}

/// Review-only randomness remains unchanged by cargo fix.
#[must_use]
#[inline]
pub fn typed_random() -> u64 {
    rand::random::<u64>()
}

/// Review-only randomness with an inferred output type.
#[must_use]
#[inline]
pub fn inferred_random() -> u32 {
    rand::random()
}

/// Deliberately kept, and tracked.
#[expect(
    nondeterministic_system_time_now,
    reason = "Exercise explicit opt-outs and expectation tracking for this lint."
)]
#[must_use]
#[inline]
pub fn real_wall_clock() -> SystemTime {
    SystemTime::now()
}

#[cfg(test)]
mod tests;
