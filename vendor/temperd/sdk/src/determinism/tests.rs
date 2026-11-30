use super::*;
use alloc::rc::Rc;
use core::future::pending;
use core::ops::Range;
use core::pin::Pin;
use core::task::{Context, Poll, Waker};
use std::{panic::catch_unwind, thread};

/// A future that returns `Pending` exactly once, forcing a second `poll`.
struct Yield(bool);

impl Future for Yield {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        if self.0 {
            Poll::Ready(())
        } else {
            self.0 = true;
            cx.waker().wake_by_ref();
            Poll::Pending
        }
    }
}

#[test]
fn scopes_nest_with_the_innermost_winning() {
    scope(Config::seeded(1), || {
        // Advance the outer clock so the two scopes are distinguishable;
        // the first read of any seeded scope is the epoch.
        assert_eq!(time::now(), *LOGICAL_START);
        let outer = time::now();
        assert!(outer > *LOGICAL_START);

        // A nested scope has its own clock, which starts over.
        let inner = scope(Config::seeded(1), time::now);
        assert_eq!(inner, *LOGICAL_START);
        assert_ne!(outer, inner);

        // Leaving the inner scope resumes the outer one where it was,
        // rather than restarting or inheriting the inner clock.
        assert!(time::now() > outer);
    });
}

#[test]
fn a_scope_is_popped_after_it_returns() {
    scope(Config::seeded(1), || {});
    assert!(current().is_none(), "scope leaked past its closure");
}

#[test]
fn a_panic_inside_a_scope_does_not_leak_it() {
    let result = catch_unwind(|| {
        scope(Config::seeded(1), || panic!("boom"));
    });
    assert!(result.is_err());
    assert!(
        current().is_none(),
        "an unwinding panic left the scope stack corrupted"
    );
}

#[test]
fn scopes_are_thread_local() {
    scope(Config::seeded(1), || {
        let installed_elsewhere = thread::spawn(|| current().is_some()).join().unwrap();
        assert!(
            !installed_elsewhere,
            "a scope must not apply to an unrelated thread"
        );
    });
}

#[test]
fn with_clock_and_with_entropy_replace_only_their_own_source() {
    let config = Config::seeded(4).with_clock(Arc::new(SystemClock::new()));
    scope(config, || {
        // Clock is now the real one, so two reads are not the epoch.
        assert_ne!(time::now(), *LOGICAL_START);
        // Entropy is still seeded, so it stays reproducible.
        let first: u64 = rand::random();
        let replayed = scope(Config::seeded(4), || rand::random::<u64>());
        assert_eq!(first, replayed);
    });
}

/// `scope_async` installs the configuration around each `poll`, so it must
/// survive an await point without leaking outside the future.
#[test]
fn scope_async_spans_await_points() {
    let future = scope_async(Config::seeded(2), async {
        let first = time::now();
        Yield(false).await;
        let second = time::now();
        (first, second)
    });

    let (first, second) = block_on(future);
    assert_eq!(first, *LOGICAL_START);
    assert!(second > first, "the clock did not survive the await");
    assert!(current().is_none(), "scope_async leaked its configuration");
}

#[test]
fn interleaved_async_scopes_restore_the_outer_scope_after_each_poll() {
    let mut cx = Context::from_waker(Waker::noop());
    let first_config = Config::seeded(1);
    let second_config = Config::seeded(2);
    let mut first = pin!(scope_async(
        first_config.clone(),
        poll_fn(|_| {
            assert!(
                Arc::ptr_eq(&config().clock, &first_config.clock),
                "first future observed another scope"
            );
            Poll::<()>::Pending
        })
    ));
    let mut second = pin!(scope_async(
        second_config.clone(),
        poll_fn(|_| {
            assert!(
                Arc::ptr_eq(&config().clock, &second_config.clock),
                "second future observed another scope"
            );
            Poll::<()>::Pending
        })
    ));
    let outer = Config::seeded(3);
    scope(outer.clone(), || {
        let polls: Range<usize> = 0..3;
        for _ in polls {
            assert!(
                first.as_mut().poll(&mut cx).is_pending(),
                "first future completed"
            );
            assert!(
                Arc::ptr_eq(&config().clock, &outer.clock),
                "first scope leaked"
            );
            assert!(
                second.as_mut().poll(&mut cx).is_pending(),
                "second future completed"
            );
            assert!(
                Arc::ptr_eq(&config().clock, &outer.clock),
                "second scope leaked"
            );
        }
    });
    assert!(current().is_none(), "outer scope leaked");
}

#[test]
fn a_panic_while_polling_restores_the_outer_scope() {
    let outer = Config::seeded(1);
    scope(outer.clone(), || {
        let result = catch_unwind(|| {
            block_on(scope_async(Config::seeded(2), async {
                Yield(false).await;
                panic!("poll panic");
            }));
        });
        result.unwrap_err();
        assert!(
            Arc::ptr_eq(&config().clock, &outer.clock),
            "panic corrupted the outer scope"
        );
    });
    assert!(current().is_none(), "scope leaked after panic");
}

#[test]
fn cancelling_a_non_send_future_releases_it_without_leaking_scope() {
    let payload = Rc::new(());
    let weak = Rc::downgrade(&payload);
    {
        let mut future = pin!(scope_async(Config::seeded(1), async move {
            pending::<()>().await;
            drop(payload);
        }));
        let mut cx = Context::from_waker(Waker::noop());
        assert!(
            future.as_mut().poll(&mut cx).is_pending(),
            "future completed"
        );
        assert!(current().is_none(), "scope leaked after Pending");
        assert!(
            weak.upgrade().is_some(),
            "payload dropped before cancellation"
        );
    }
    assert!(
        weak.upgrade().is_none(),
        "cancellation retained the inner future"
    );
    assert!(current().is_none(), "scope leaked after cancellation");
}

#[test]
fn scope_async_supports_self_borrowing_send_futures() {
    /// Assert that wrapping a sendable future preserves its `Send` bound.
    fn require_send<T>(value: T) -> T
    where
        T: Send,
    {
        value
    }

    let future = require_send(scope_async(Config::seeded(1), async {
        let value = String::from("pinned across suspension");
        let borrowed = &value;
        Yield(false).await;
        borrowed.len()
    }));
    assert_eq!(block_on(future), "pinned across suspension".len());
}

/// A minimal executor, so the crate needs no async runtime to be tested.
fn block_on<F>(future: F) -> F::Output
where
    F: Future,
{
    // Polling in a loop, so the waker never needs to do anything.
    let mut cx = Context::from_waker(Waker::noop());
    let mut pinned_future = pin!(future);
    loop {
        if let Poll::Ready(value) = pinned_future.as_mut().poll(&mut cx) {
            return value;
        }
    }
}

#[test]
fn captured_configuration_shares_live_sources_on_a_worker() {
    scope(Config::seeded(15), || {
        let captured = Config::capture();
        let first = time::now();
        let expected_random = scope(Config::seeded(15), || rand::random::<u64>());
        let (worker_time, worker_random) =
            thread::spawn(move || scope(captured, || (time::now(), rand::random::<u64>())))
                .join()
                .unwrap();
        assert_eq!(worker_time.duration_since(first).unwrap(), LOGICAL_TICK);
        assert_eq!(worker_random, expected_random);
        let next = time::now();
        assert_eq!(next.duration_since(worker_time).unwrap(), LOGICAL_TICK);
    });
    assert!(current().is_none());
}
