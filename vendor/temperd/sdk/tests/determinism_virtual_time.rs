//! Scoped clocks, randomness, and Tokio timers under virtual time.

#![cfg(test)]
#![cfg(feature = "tokio")]

extern crate alloc;
use alloc::rc::Rc;
use core::future::{pending, poll_fn, Future};
use core::pin::{pin, Pin};
use core::task::Poll;
use core::time::Duration;
use std::{panic::catch_unwind, time::SystemTime};
use temper_sdk::determinism::{rand, scope, testing, time, Config};
use tokio::time::{sleep, timeout};

async fn assert_pending<F>(mut future: Pin<&mut F>)
where
    F: Future,
{
    poll_fn(|cx| {
        assert!(
            future.as_mut().poll(cx).is_pending(),
            "operation completed before virtual time reached its deadline"
        );
        Poll::Ready(())
    })
    .await;
}

#[test]
fn clocks_share_virtual_time_and_reads_do_not_advance() {
    testing::tokio_time_travel(42, async {
        let wall = time::now();
        assert_eq!(
            wall,
            SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000)
        );
        let monotonic = time::Instant::now();
        assert_eq!(wall, time::now());
        assert_eq!(monotonic.elapsed(), Duration::ZERO);
        let hour = Duration::from_secs(3600);
        testing::advance_tokio_time(hour).await;
        assert_eq!(time::now(), wall + hour);
        assert_eq!(monotonic.elapsed(), hour);
    });
}

#[test]
fn pending_callback_times_out_at_one_hour_not_before() {
    testing::tokio_time_travel(42, async {
        let hour = Duration::from_secs(3600);
        let mut operation = pin!(timeout(hour, pending::<bool>()));
        assert_pending(operation.as_mut()).await;
        let before_deadline = hour.checked_sub(Duration::from_millis(1)).unwrap();
        testing::advance_tokio_time(before_deadline).await;
        assert_pending(operation.as_mut()).await;
        testing::advance_tokio_time(Duration::from_millis(1)).await;
        operation.await.unwrap_err();
    });
}

#[test]
fn sleep_completes_before_timeout() {
    testing::tokio_time_travel(42, async {
        let mut operation = pin!(timeout(Duration::from_secs(3600), async {
            sleep(Duration::from_secs(1)).await;
            true
        }));
        assert_pending(operation.as_mut()).await;
        testing::advance_tokio_time(Duration::from_secs(1)).await;
        assert!(operation.await.unwrap());
    });
}

#[test]
fn runs_have_isolated_clocks_and_accept_non_send_futures() {
    let first = testing::tokio_time_travel(42, async {
        let state: Rc<u32> = Rc::new(7);
        testing::advance_tokio_time(Duration::from_secs(3600)).await;
        assert_eq!(*state, 7);
        time::now()
    });
    let second = testing::tokio_time_travel(42, async { time::now() });
    assert_eq!(
        first.duration_since(second).unwrap(),
        Duration::from_secs(3600)
    );
}

#[test]
fn randomness_repeats_for_the_same_seed() {
    let draw = |seed| {
        testing::tokio_time_travel(seed, async {
            let first = rand::random::<u64>();
            testing::advance_tokio_time(Duration::from_secs(3600)).await;
            (first, rand::random::<u64>())
        })
    };
    assert_eq!(draw(42), draw(42));
    assert_ne!(draw(42), draw(43));
}

#[test]
fn restores_scope_after_panics_and_preserves_seeded_clock_behavior() {
    scope(Config::seeded(42), || {
        let before = time::now();
        let result = catch_unwind(|| {
            testing::tokio_time_travel(42, async {
                testing::advance_tokio_time(Duration::from_secs(3600)).await;
                panic!("test panic");
            });
        });
        assert!(result.is_err());
        assert_eq!(
            time::now().duration_since(before).unwrap(),
            Duration::from_millis(1)
        );
    });
}

#[test]
#[should_panic(expected = "must be called outside a Tokio runtime")]
fn rejects_nested_runtimes() {
    testing::tokio_time_travel(42, async { testing::tokio_time_travel(42, async {}) });
}
