//! Deterministic testing utilities.
//!
//! With the `tokio` feature, `tokio_time_travel` gives each test its own
//! Tokio runtime with virtual time. SDK clock reads and
//! Tokio timers share that runtime's virtual time; neither reads nor real
//! elapsed time move the clock. `advance_tokio_time` explicitly moves it forward.
//! Tokio can also skip to the next timer when the runtime is idle.
//!
//! This does not virtualize external I/O or `std::time`, and does not make task
//! scheduling deterministic. The scoped configuration does not automatically
//! propagate into spawned tasks; keep test operations in the scoped future or
//! explicitly wrap spawned futures with [`super::scope_async`].
//!
//! # Async time-travel tests
//!
//! This async `slow_function` sleeps for a random 1–60 seconds and returns a timeout
//! error if it exceeds 30 seconds. We must use Tokio's sleep, not `std::thread::sleep`,
//! so the Temper test runtime can control time without blocking the thread.
//!
//! Enable the test harness and add Tokio for the application's timer APIs:
//!
//! ```sh
//! cargo add temper-sdk --dev --features tokio
//! cargo add tokio --features time
//! ```
//!
//! ```rust,test_harness
//! # #[cfg(feature = "tokio")]
//! # mod time_travel_example {
//! use std::time::Duration;
//! use temper_sdk::determinism::rand;
//! use tokio::time::{error::Elapsed, sleep, timeout};
//!
//! async fn slow_function() -> Result<(), Elapsed> {
//!     let delay = Duration::from_secs(rand::rng().in_range(1..61));
//!     timeout(Duration::from_secs(30), sleep(delay)).await
//! }
//!
//! #[cfg(test)]
//! mod tests {
//!     use super::slow_function;
//!     use proptest::proptest;
//!     use std::future::{poll_fn, Future};
//!     use std::task::Poll;
//!     use std::time::Duration;
//!     use temper_sdk::determinism::{testing, time::Instant};
//!
//!     #[test]
//!     fn finishes_before_timeout() {
//!         // Seed 0 chooses a 21-second sleep.
//!         testing::tokio_time_travel(0, async {
//!             let start = Instant::now();
//!             assert!(slow_function().await.is_ok());
//!             assert_eq!(start.elapsed(), Duration::from_secs(21));
//!         });
//!     }
//!
//!     #[test]
//!     fn timeout_error_after_30s() {
//!         // Seed 1 chooses a 38-second sleep, exceeding the 30-second limit.
//!         testing::tokio_time_travel(1, async {
//!             let start = Instant::now();
//!             assert!(slow_function().await.is_err());
//!             assert_eq!(start.elapsed(), Duration::from_secs(30));
//!         });
//!     }
//!
//!     #[test]
//!     fn success_after_30s_sleep() {
//!         // This seed chooses a sleep of exactly 30 seconds.
//!         testing::tokio_time_travel(1954420102399189066, async {
//!             let start = Instant::now();
//!             assert!(slow_function().await.is_ok());
//!             assert_eq!(start.elapsed(), Duration::from_secs(30));
//!         });
//!     }
//!
//!     proptest! {
//!         #[test]
//!         fn manual_clock_control(seed in proptest::num::u64::ANY) {
//!             testing::tokio_time_travel(seed, async {
//!                 let start = Instant::now();
//!                 let mut operation = std::pin::pin!(slow_function());
//!                 // Poll once to start the sleep and timeout. Returning Ready
//!                 // from poll_fn lets us inspect Pending without waiting.
//!                 let initial = poll_fn(|cx| Poll::Ready(operation.as_mut().poll(cx))).await;
//!                 assert!(initial.is_pending());
//!
//!                 for second in 1..=30 {
//!                     // Manually advance the clock by 1 second each loop
//!                     testing::advance_tokio_time(Duration::from_secs(1)).await;
//!                     assert_eq!(start.elapsed(), Duration::from_secs(second));
//!                     let state = poll_fn(|cx| Poll::Ready(operation.as_mut().poll(cx))).await;
//!                     match state {
//!                         Poll::Pending => assert!(second < 30, "must finish by the deadline"),
//!                         Poll::Ready(result) => {
//!                             if second < 30 {
//!                                 assert!(result.is_ok(), "must not time out early");
//!                             }
//!                             break; // Finished: no more polling needed.
//!                         }
//!                     }
//!                 }
//!             });
//!         }
//!     }
//! }
//! # }
//! ```
//!
//! These tests finish without waiting real seconds: the elapsed assertions
//! measure virtual time. Timeouts are cooperative and cannot interrupt code
//! that blocks the executor without yielding.
//! The fixed-seed tests above guarantee coverage of both success and timeout;
//! the property test checks intermediate states across generated seeds. A
//! 30-second sleep succeeds at the deadline because Tokio polls the operation
//! before checking the timeout.
//!

#[cfg(feature = "tokio")]
use alloc::sync::Arc;
#[cfg(feature = "tokio")]
use core::{future::Future, time::Duration};
#[cfg(feature = "tokio")]
use std::time::SystemTime;
#[cfg(feature = "tokio")]
use tokio::{
    runtime::{Builder, Handle},
    time::{advance, Instant},
};

#[cfg(feature = "tokio")]
use super::{scope_async, Clock, Config, LOGICAL_START};

#[cfg(feature = "tokio")]
/// Relates SDK clock readings to the active Tokio runtime's virtual clock.
#[derive(Debug)]
struct VirtualClock {
    /// Runtime instant corresponding to the SDK's fixed logical epoch.
    origin: Instant,
}

#[cfg(feature = "tokio")]
impl Clock for VirtualClock {
    fn monotonic(&self) -> Duration {
        self.origin.elapsed()
    }

    fn now(&self) -> SystemTime {
        {
            let now = LOGICAL_START.checked_add(self.monotonic());
            assert!(now.is_some(), "overflow when adding duration to instant");
            // Overflow must panic; the fallback is unreachable after the assertion.
            now.unwrap_or(SystemTime::UNIX_EPOCH)
        }
    }
}

/// Run an async test with seeded randomness and a paused, isolated clock.
///
/// Requires the `tokio` feature.
///
/// Intended for ordinary `#[test]` functions. The future need not be `Send`.
/// Wall time starts at the same fixed epoch as [`Config::seeded`], but reads
/// do not advance it. Monotonic time starts at zero. Tokio timers are enabled;
/// I/O drivers are not. Scope state is restored even if the test panics.
///
/// # Panics
///
/// Panics if called inside a Tokio runtime or if the runtime cannot be built.
#[cfg(feature = "tokio")]
#[inline]
pub fn tokio_time_travel<F>(seed: u64, future: F) -> F::Output
where
    F: Future,
{
    assert!(
        Handle::try_current().is_err(),
        "determinism::testing::tokio_time_travel must be called outside a Tokio runtime; use an ordinary #[test]"
    );
    #[expect(
        clippy::expect_used,
        reason = "This test helper deliberately fails the test if runtime creation fails, as documented in Panics."
    )]
    let runtime = Builder::new_current_thread()
        .enable_time()
        .start_paused(true)
        .build()
        .expect("could not build the virtual-time test runtime");
    runtime.block_on(async {
        let clock = VirtualClock {
            origin: Instant::now(),
        };
        scope_async(Config::seeded(seed).with_clock(Arc::new(clock)), future).await
    })
}

/// Advance paused Tokio time, making timers at or before the new time eligible
/// to complete. Await the operation afterward: this does not wait for all
/// awakened tasks or timers to finish processing.
///
/// Requires the `tokio` feature.
///
/// # Panics
///
/// Panics outside a paused Tokio runtime, or if the duration overflows its clock.
#[cfg(feature = "tokio")]
#[inline]
pub async fn advance_tokio_time(duration: Duration) {
    advance(duration).await;
}
