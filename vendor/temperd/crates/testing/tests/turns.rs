//! A12: clusters in one process take turns, so a plain `cargo test` works. Each test here runs on whatever thread the harness
//! gives it, and the one that holds threads of its own runs under `run_tests.py` too, which gives each test a process.
mod common;
use common::*;
use std::sync::Arc;
use temperd_testing::{TestCluster, TestError};

fn run(seed: u64) -> i64 {
    let mut c = TestCluster::builder()
        .seed(seed)
        .register::<Account>()
        .provide(Arc::new(Seen::default()))
        .start()
        .unwrap();
    let one = c.actor::<Account>("1");
    c.call(1, &one, Deposit { amount: 10 }).unwrap().amount
}

#[test]
fn a_test_on_any_thread_gets_its_turn() {
    assert_eq!(run(1), 10);
}

#[test]
fn another_test_on_any_thread_gets_its_turn() {
    assert_eq!(run(2), 10);
}

#[test]
#[should_panic(expected = "this test panics")]
fn a_test_that_panics_holding_a_cluster() {
    assert_eq!(run(3), 10);
    let _c = TestCluster::builder()
        .register::<Account>()
        .provide(Arc::new(Seen::default()))
        .start()
        .unwrap();
    panic!("this test panics");
}

#[test]
fn a_panic_holding_a_cluster_does_not_block_the_others() {
    let threads: Vec<_> = (0..8u64)
        .map(|n| {
            temperd_testing_thread(move || {
                let mut c = TestCluster::builder()
                    .seed(n)
                    .register::<Account>()
                    .provide(Arc::new(Seen::default()))
                    .start()
                    .unwrap();
                let one = c.actor::<Account>("1");
                let amount = c.call(1, &one, Deposit { amount: 10 }).unwrap().amount;
                assert!(n % 3 != 0, "cluster {n} panics with its turn in hand");
                amount
            })
        })
        .collect();
    let mut panicked = 0;
    for thread in threads {
        match thread.join() {
            Ok(amount) => assert_eq!(amount, 10),
            Err(_) => panicked += 1,
        }
    }
    assert_eq!(panicked, 3, "clusters 0, 3 and 6");
    // The last one's turn ended too.
    assert_eq!(run(99), 10);
}

/// Real threads, which only this test wants: it is about what happens on them.
fn temperd_testing_thread<T: Send + 'static>(
    f: impl FnOnce() -> T + Send + 'static,
) -> std::thread::JoinHandle<T> {
    std::thread::spawn(f)
}

#[test]
fn two_clusters_on_one_thread_is_a_clear_error_at_once() {
    let _first = TestCluster::builder()
        .register::<Account>()
        .provide(Arc::new(Seen::default()))
        .start()
        .unwrap();
    let second = TestCluster::builder()
        .register::<Account>()
        .provide(Arc::new(Seen::default()))
        .start()
        .unwrap_err();
    assert_eq!(second, TestError::TwoOnOneThread);
    assert!(second.to_string().contains("take turns"), "{second}");
}
