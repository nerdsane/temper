//! The plan's transfer on `TestCluster`, written with `#[actor]`, under the simulator.
mod common;
use common::*;
use std::sync::Arc;
use std::time::Duration;
use temperd_testing::TestCluster;

fn bank(seed: u64) -> (TestCluster, Arc<Seen>) {
    let seen = Arc::new(Seen::default());
    let c = TestCluster::builder()
        .nodes(2)
        .seed(seed)
        .register::<Account>()
        .provide(seen.clone())
        .start()
        .unwrap();
    (c, seen)
}

/// What one run left, which two runs of one seed must agree on.
fn transfer(
    seed: u64,
) -> (
    Vec<temperd_dst::Step>,
    String,
    std::collections::BTreeMap<u64, u64>,
) {
    let (mut c, seen) = bank(seed);
    let (one, two) = (c.actor::<Account>("1"), c.actor::<Account>("2"));
    assert_eq!(
        c.call(1, &one, Deposit { amount: 100 }).unwrap().amount,
        100
    );
    assert_eq!(c.call(2, &two, Deposit { amount: 0 }).unwrap().amount, 0);
    c.call(
        2,
        &one,
        Transfer {
            id: "t7".into(),
            to: "2".into(),
            amount: 10,
        },
    )
    .unwrap();
    c.settle();
    assert_eq!(c.call(2, &one, Read {}).unwrap().balance, 90);
    assert_eq!(c.call(1, &two, Read {}).unwrap().balance, 10);
    assert!(c.call(2, &one, Read {}).unwrap().pending.is_empty());
    assert_eq!(
        seen.responses(),
        [("account/1".to_owned(), "t7".to_owned(), None)],
        "one Response, to the actor that asked, under its label"
    );
    assert_eq!(seen.credit_runs(), 1);
    // Far past the timer's deadline, and it was cancelled.
    c.pass(RETRY_AFTER * 5);
    assert_eq!(seen.firings(), 0, "the timer was cancelled");
    assert_eq!(seen.credit_runs(), 1);
    let saved = c.sim().restorable_timers("account/1").unwrap();
    assert!(saved.rows.is_empty(), "no timer left: {:?}", saved.rows);
    assert_eq!(
        c.saved::<AccountState>("account/1", "state")
            .unwrap()
            .balance,
        90
    );
    assert_eq!(
        c.saved::<AccountState>("account/2", "state")
            .unwrap()
            .balance,
        10
    );
    let counts = c.request_counts();
    assert_eq!(counts.responses_sent, 1);
    assert_eq!(counts.responses_delivered, 1);
    let stored = format!("{:?} {:?}", c.sim().notices, c.sim().stored);
    (c.sim().trace.clone(), stored, c.sim().disk_hashes())
}

#[test]
fn the_transfer_ends_with_the_balances_and_no_timer() {
    for seed in 0..8 {
        transfer(seed);
    }
}

#[test]
fn the_same_seed_gives_the_same_trace() {
    for seed in [0, 1, 2] {
        let first = transfer(seed);
        assert_eq!(first, transfer(seed), "seed {seed}");
    }
}

#[test]
fn another_seed_gives_another_order() {
    assert_ne!(transfer(0).0, transfer(1).0);
}

/// Replaying a saved trace on a bare simulator gives the same run, with no `TestCluster` deciding anything: a `Response` is an
/// ordinary step in it.
#[test]
fn a_saved_trace_replays_exactly_after_a_json_round_trip() {
    let (trace, stored, disks) = transfer(4);
    let steps: Vec<temperd_dst::Step> =
        serde_json::from_str(&serde_json::to_string(&trace).unwrap()).unwrap();
    let seen = Arc::new(Seen::default());
    let mut replay = TestCluster::builder()
        .nodes(0)
        .register::<Account>()
        .provide(seen)
        .start()
        .unwrap();
    // `start` took no steps but its settings, and the trace has those too.
    replay.replay(&steps).unwrap();
    assert_eq!(
        stored,
        format!("{:?} {:?}", replay.sim().notices, replay.sim().stored)
    );
    assert_eq!(disks, replay.sim().disk_hashes());
}

#[test]
fn a_time_passes_with_nothing_to_do() {
    let (mut c, _) = bank(0);
    c.pass(Duration::from_secs(120));
    assert!(c.sim().elapsed_ms() >= 120_000);
}
