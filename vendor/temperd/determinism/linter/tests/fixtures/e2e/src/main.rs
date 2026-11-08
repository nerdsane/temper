//! External-consumer fixture for automatic clock fixes and explicit opt-outs.

use core::hint::black_box;
use std::time::SystemTime;

/// Flagged through a type alias. Proves resolution is by definition, not text.
pub type Clock = SystemTime;

/// Flagged, and machine-applicable: `cargo determinism fix` rewrites this.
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

/// Deliberately kept nondeterministic, and tracked: if the call is ever fixed,
/// the driver reports an unfulfilled expectation so the opt-out cannot rot.
#[expect(
    nondeterministic_system_time_now,
    reason = "Exercise explicit opt-outs and expectation tracking for this lint."
)]
#[must_use]
#[inline]
pub fn intentionally_wall_clock() -> SystemTime {
    SystemTime::now()
}

/// Not flagged.
#[must_use]
#[inline]
pub const fn fixed_point() -> SystemTime {
    SystemTime::UNIX_EPOCH
}

fn main() {
    let _readings = black_box((
        timestamp(),
        aliased(),
        intentionally_wall_clock(),
        fixed_point(),
    ));
}
