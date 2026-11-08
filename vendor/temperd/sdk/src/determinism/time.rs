//! Deterministic replacements for `std::time`.

use super::{config, Clock};
use alloc::sync::Arc;
use core::{
    cmp::Ordering,
    hash::{Hash, Hasher},
    time::Duration,
};
use std::time::SystemTime;

/// A monotonic reading retaining the clock that produced it.
///
/// Clones share a clock domain. Instants from independently configured clocks
/// cannot be ordered or subtracted, even when their readings happen to match.
#[derive(Debug, Clone)]
pub struct Instant {
    /// Originating clock, retained after its scope exits.
    clock: Arc<dyn Clock>,
    /// Monotonic reading in that clock's domain.
    reading: Duration,
}

impl Instant {
    /// Duration since `earlier`, or `None` for reversed or different-domain readings.
    #[must_use]
    #[inline]
    pub fn checked_duration_since(&self, earlier: &Self) -> Option<Duration> {
        if !Arc::ptr_eq(&self.clock, &earlier.clock) {
            return None;
        }
        self.reading.checked_sub(earlier.reading)
    }

    /// Read elapsed time from the originating clock, even after its scope exits.
    #[must_use]
    #[inline]
    pub fn elapsed(&self) -> Duration {
        self.clock.monotonic().saturating_sub(self.reading)
    }

    /// Capture the active clock and its current monotonic reading.
    #[track_caller]
    #[must_use]
    #[inline]
    pub fn now() -> Self {
        let clock = config().clock;
        let reading = clock.monotonic();
        Self { clock, reading }
    }

    /// Duration since `earlier`, saturating reversed readings at zero.
    ///
    /// # Panics
    /// Panics when the instants originate from different clock domains.
    #[track_caller]
    #[must_use]
    #[inline]
    pub fn saturating_duration_since(&self, earlier: &Self) -> Duration {
        assert!(
            Arc::ptr_eq(&self.clock, &earlier.clock),
            "cannot subtract instants from different clock domains"
        );
        self.reading.saturating_sub(earlier.reading)
    }
}

impl PartialEq for Instant {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.clock, &other.clock) && self.reading == other.reading
    }
}
impl Eq for Instant {}
impl PartialOrd for Instant {
    #[inline]
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Arc::ptr_eq(&self.clock, &other.clock).then(|| self.reading.cmp(&other.reading))
    }
}
impl Hash for Instant {
    #[inline]
    fn hash<H>(&self, state: &mut H)
    where
        H: Hasher,
    {
        self.reading.hash(state);
    }
}

/// Read the active clock's monotonic duration from its opaque origin.
///
/// Values are comparable only within the same clock domain. Protocol adapters
/// needing an integer timestamp should use this rather than reconstructing time
/// from a wall clock. Ordinary elapsed-time measurements should use [`Instant`].
#[track_caller]
#[must_use]
#[inline]
pub fn monotonic() -> Duration {
    config().clock.monotonic()
}

/// A deterministic replacement for [`std::time::SystemTime::now`].
///
/// Reads the clock from the configuration installed by [`crate::determinism::scope`] or
/// [`crate::determinism::install`], or the system clock by default.
#[track_caller]
#[must_use]
#[inline]
pub fn now() -> SystemTime {
    config().clock.now()
}

#[cfg(test)]
mod tests;
