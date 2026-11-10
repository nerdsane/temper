//! The design's example on the simulator: the actor in `crates/temperd/tests/compile_pass/design_example.rs`, included as it stands,
//! so `docs/api.md` shows the code these tests run. `crates/temperd/tests/design_example.rs` runs it on real threads.
include!("../../temperd/tests/compile_pass/design_example.rs");

use temperd_dst::Step;
use temperd_testing::TestCluster;
use temperd_testing::schedule::answers;

/// Past the example's 30 s timer, its retry, and the scan a timer can wait for.
const PAST_THE_TIMER: Duration = Duration::from_secs(150);
const SEEDS: u64 = 8;

/// Account 1 with $100 on node 1, account 2 on node 2, and the transfer on its way from node 2.
fn transfer_under_way(seed: u64) -> TestCluster {
    let mut c = TestCluster::builder()
        .nodes(2)
        .seed(seed)
        .register::<Account>()
        .start()
        .unwrap();
    let (one, two) = (c.actor::<Account>("1"), c.actor::<Account>("2"));
    assert_eq!(
        c.call(1, &one, Deposit { amount: 100 }).unwrap().amount,
        100
    );
    assert_eq!(c.call(2, &two, Deposit { amount: 0 }).unwrap().amount, 0);
    let t7 = Transfer {
        id: "t7".into(),
        to: "2".into(),
        amount: 10,
    };
    c.send(2, &one, &t7, temperd_testing::Waits::default())
        .unwrap();
    c
}

fn saved(c: &TestCluster, key: &str) -> AccountState {
    c.saved(&format!("account/{key}"), "state")
        .unwrap_or_default()
}

fn settled(c: &TestCluster, seed: u64) {
    let (one, two) = (saved(c, "1"), saved(c, "2"));
    assert_eq!((one.balance, two.balance), (90, 10), "seed {seed}");
    assert!(one.pending.is_empty(), "seed {seed}");
    assert!(two.applied.contains_key("t7"), "seed {seed}");
    let timers = c.sim().restorable_timers("account/1").unwrap();
    assert!(timers.rows.is_empty(), "seed {seed}: {:?}", timers.rows);
}

#[test]
fn the_example_settles_and_its_cancelled_timer_never_fires() {
    for seed in 0..SEEDS {
        let mut c = transfer_under_way(seed);
        c.settle();
        settled(&c, seed);
        c.pass(PAST_THE_TIMER);
        settled(&c, seed);
        assert_eq!(c.request_counts().responses_delivered, 1, "seed {seed}");
    }
}

/// The design's last step: the credit's answer is lost, the timer fires after 30 s and sends the credit again, and account 2 finds
/// t7 among the transfers it has applied and only replies.
#[test]
fn a_lost_answer_fires_the_timer_and_the_repeat_credits_nothing() {
    for seed in 0..SEEDS {
        let mut c = transfer_under_way(seed);
        // The credit is saved on node 2, its answer is held back from node 1, and then the connection breaks.
        c.settle_holding(|c, s| answers(c, s, 1));
        assert_eq!(saved(&c, "2").balance, 10, "seed {seed}");
        c.apply(Step::NetBreak(1, 2));
        c.settle();
        assert!(saved(&c, "1").pending.contains_key("t7"), "seed {seed}");
        c.pass(PAST_THE_TIMER);
        settled(&c, seed);
        assert_eq!(c.request_counts().responses_delivered, 2, "seed {seed}");
    }
}
