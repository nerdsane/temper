use super::*;
use crate::determinism::{scope, time, Config};
use core::iter;
use core::ops::Range;
use std::{sync::Barrier, thread};

#[test]
fn concurrent_reads_allocate_each_tick_once() {
    let clock = LogicalClock::with_tick(Duration::from_nanos(1));
    let barrier = Barrier::new(4);
    let mut ticks = thread::scope(|scope| {
        let workers: Vec<_> = iter::repeat_with(|| {
            scope.spawn(|| {
                let _ready = barrier.wait();
                iter::repeat_with(|| clock.monotonic())
                    .take(1_000)
                    .collect::<Vec<_>>()
            })
        })
        .take(4)
        .collect();
        workers
            .into_iter()
            .flat_map(|worker| worker.join().unwrap())
            .collect::<Vec<_>>()
    });
    ticks.sort_unstable();
    assert_eq!(
        ticks,
        (0_u64..4_000_u64)
            .map(Duration::from_nanos)
            .collect::<Vec<_>>()
    );
}

#[test]
fn logical_counter_exceeds_u32_without_wrapping() {
    let clock = LogicalClock::with_tick(Duration::from_nanos(3));
    clock.ticks.store(u64::from(u32::MAX), Ordering::Relaxed);
    assert_eq!(
        clock.monotonic(),
        Duration::from_nanos(u64::from(u32::MAX) * 3)
    );
    assert_eq!(
        clock.monotonic(),
        Duration::from_nanos((u64::from(u32::MAX) + 1) * 3)
    );
    clock.ticks.store(u64::MAX - 1, Ordering::Relaxed);
    let before = clock.monotonic();
    let last = clock.monotonic();
    assert!(last > before);
    assert_eq!(clock.monotonic(), last);
    assert_eq!(clock.ticks.load(Ordering::Relaxed), u64::MAX);
}

#[test]
fn overflowing_duration_saturates() {
    let clock = LogicalClock::with_tick(Duration::MAX);
    assert_eq!(clock.monotonic(), Duration::ZERO);
    assert_eq!(clock.monotonic(), Duration::MAX);
    assert_eq!(clock.monotonic(), Duration::MAX);
}

#[test]
fn logical_clock_starts_at_the_fixed_epoch() {
    let clock = LogicalClock::new();
    assert_eq!(clock.now(), *LOGICAL_START);
}

#[test]
fn logical_clock_advances_one_tick_per_read() {
    let clock = LogicalClock::with_tick(Duration::from_secs(1));
    let first = clock.now();
    let second = clock.now();
    assert_eq!(
        second.duration_since(first).unwrap(),
        Duration::from_secs(1)
    );
}

#[test]
fn logical_clock_is_monotonic_and_never_goes_backwards() {
    let clock = LogicalClock::new();
    let mut previous = clock.monotonic();
    let reads: Range<usize> = 0..100;
    for _ in reads {
        let next = clock.monotonic();
        assert!(next >= previous, "{next:?} < {previous:?}");
        previous = next;
    }
}

#[test]
fn seeded_scopes_read_the_same_times() {
    let read = || scope(Config::seeded(7), || (time::now(), time::now()));
    assert_eq!(read(), read());
}

#[test]
fn system_clock_monotonic_does_not_go_backwards() {
    let clock = SystemClock::new();
    let first = clock.monotonic();
    let second = clock.monotonic();
    assert!(second >= first);
}
