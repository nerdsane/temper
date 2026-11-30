//! Clocks.

use super::{Clock, LogicalClock, SystemClock};

use core::sync::atomic::{AtomicU64, Ordering};
use core::time::Duration;
use std::sync::OnceLock;
use std::time::{Instant, SystemTime};

use crate::determinism::{LOGICAL_START, LOGICAL_TICK};

impl SystemClock {
    /// Construct a clock that reads real system time.
    #[must_use]
    #[inline]
    pub const fn new() -> Self {
        Self { _private: () }
    }
}

impl Clock for SystemClock {
    #[expect(
        nondeterministic_instant_now,
        nondeterministic_instant_elapsed,
        reason = "Passthrough configurations measure real elapsed time from a process-wide origin."
    )]
    #[inline]
    fn monotonic(&self) -> Duration {
        // Measured from a process-wide origin so successive reads are
        // comparable, matching what `Instant::now().elapsed()` gives.
        static ORIGIN: OnceLock<Instant> = OnceLock::new();
        ORIGIN.get_or_init(Instant::now).elapsed()
    }

    // The real-clock implementation used by passthrough configurations.
    #[expect(
        nondeterministic_system_time_now,
        reason = "Passthrough configurations deliberately read the real system clock."
    )]
    #[inline]
    fn now(&self) -> SystemTime {
        SystemTime::now()
    }
}

impl LogicalClock {
    /// Return the elapsed duration for this read, then advance the read counter.
    fn advance(&self) -> Duration {
        let mut ticks = self.ticks.load(Ordering::Relaxed);
        loop {
            match self.ticks.compare_exchange_weak(
                ticks,
                ticks.saturating_add(1),
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => break,
                Err(current) => ticks = current,
            }
        }
        let nanos = self.tick.as_nanos().saturating_mul(u128::from(ticks));
        let Ok(secs) = u64::try_from(nanos.checked_div(1_000_000_000).unwrap_or_default()) else {
            return Duration::MAX;
        };
        Duration::new(
            secs,
            u32::try_from(nanos.checked_rem(1_000_000_000).unwrap_or_default()).unwrap_or_default(),
        )
    }

    /// A logical clock with the default one-millisecond tick.
    #[must_use]
    #[inline]
    pub const fn new() -> Self {
        Self::with_tick(LOGICAL_TICK)
    }

    /// A logical clock advancing by `tick` on each read.
    #[must_use]
    #[inline]
    pub const fn with_tick(tick: Duration) -> Self {
        Self {
            ticks: AtomicU64::new(0),
            tick,
        }
    }
}

impl Default for LogicalClock {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl Clock for LogicalClock {
    #[inline]
    fn monotonic(&self) -> Duration {
        self.advance()
    }

    #[inline]
    fn now(&self) -> SystemTime {
        {
            let now = LOGICAL_START.checked_add(self.advance());
            assert!(now.is_some(), "overflow when adding duration to instant");
            // Overflow must panic; the fallback is unreachable after the assertion.
            now.unwrap_or(SystemTime::UNIX_EPOCH)
        }
    }
}

#[cfg(test)]
mod tests;
