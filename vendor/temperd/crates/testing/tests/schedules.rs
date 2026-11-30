//! One written schedule for each failure the plan lists that needs one release, on `TestCluster`, each over several seeds.
//! Those marked step 8 in its section 11 need two releases and are not here.
mod common;
use common::*;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;
use temperd::{CallError, NeverRan, RequestError};
use temperd_dst::Step;
use temperd_dst::exec::ExecTuning;
use temperd_dst::messaging::MessagingTuning;
use temperd_testing::schedule::{answers, carries, checks_ownership, uploads};
use temperd_testing::{Pending, TestCluster, TestClusterBuilder, Waits};

const CREDIT: &str = "m:bank.Credit";
const SEEDS: u64 = 12;
const LIMIT: usize = 16 * 1024;
/// Long enough for a lease to run out, a scan to find an entry, and the timer to fire and its request to finish.
const RECOVERY: Duration = Duration::from_secs(300);

fn build(seed: u64, nodes: u64) -> (TestClusterBuilder, Arc<Seen>) {
    let seen = Arc::new(Seen::default());
    let build = TestCluster::builder()
        .nodes(nodes)
        .seed(seed)
        .register::<Account>()
        .provide(seen.clone());
    (build, seen)
}

/// Account 1 with $100 on node 1, and account 2 on node 2.
fn bank(seed: u64, nodes: u64) -> (TestCluster, Arc<Seen>) {
    let (build, seen) = build(seed, nodes);
    let mut c = build.start().unwrap();
    let (one, two) = (c.actor::<Account>("1"), c.actor::<Account>("2"));
    c.call(1, &one, Deposit { amount: 100 }).unwrap();
    c.call(2, &two, Deposit { amount: 0 }).unwrap();
    (c, seen)
}

fn t7() -> Transfer {
    Transfer {
        id: "t7".into(),
        to: "2".into(),
        amount: 10,
    }
}

/// The transfer leaves for account 1, from a node that is not going to crash.
fn start_transfer(c: &mut TestCluster, from: u64) -> Pending<Transfer> {
    let one = c.actor::<Account>("1");
    c.send(from, &one, &t7(), Waits::default()).unwrap()
}

fn saved(c: &TestCluster, key: &str) -> AccountState {
    c.saved::<AccountState>(&format!("account/{key}"), "state")
        .unwrap_or_default()
}

/// Money is where it should be, once, with nothing left to do.
fn settled_at_90_and_10(c: &TestCluster, seed: u64) {
    let (one, two) = (saved(c, "1"), saved(c, "2"));
    assert_eq!(one.balance, 90, "seed {seed}: {one:?}");
    assert_eq!(two.balance, 10, "seed {seed}: {two:?}");
    assert!(one.pending.is_empty(), "seed {seed}: {one:?}");
    let timers = c.sim().restorable_timers("account/1").unwrap();
    assert!(timers.rows.is_empty(), "seed {seed}: {:?}", timers.rows);
}

/// The debit is saved in the bucket, whatever any node believes.
fn debit_is_saved(c: &TestCluster) -> bool {
    saved(c, "1").pending.contains_key("t7")
}

// ---- A sender's node crashes: the worst finding from real use, on the plan's transfer ----

/// A crash forgets a request and its `Response`: nothing in `Requests`, the router or the core survives it. What brings the
/// credit is the timer alone, on whichever node runs the actor next.
fn after_the_crash(c: &mut TestCluster, seen: &Seen, seed: u64, credit_ran_already: u64) {
    // Before the timer's deadline nothing has come back, and nothing will.
    assert_eq!(
        seen.responses(),
        [],
        "seed {seed}: a dead process heard nothing"
    );
    c.boot(1);
    c.pass(RETRY_AFTER / 2);
    assert_eq!(
        seen.responses(),
        [],
        "seed {seed}: the crash forgot the request, so no Response comes before its timer's"
    );
    c.pass(RECOVERY);
    assert!(
        seen.firings() >= 1,
        "seed {seed}: the timer brought it back"
    );
    assert!(
        seen.credit_runs() > credit_ran_already,
        "seed {seed}: the credit was asked for again"
    );
    assert_eq!(saved(c, "2").applied.len(), 1, "seed {seed}");
    settled_at_90_and_10(c, seed);
    let heard = seen.responses();
    assert!(
        heard
            .iter()
            .all(|(at, label, error)| at == "account/1" && label == "t7" && error.is_none()),
        "seed {seed}: {heard:?}"
    );
    assert!(!heard.is_empty(), "seed {seed}");
}

#[test]
fn the_sender_crashes_before_the_request_leaves() {
    for seed in 0..SEEDS {
        let (mut c, seen) = bank(seed, 2);
        let call = start_transfer(&mut c, 2);
        // The handler ran and its changes reached the bucket. The gate is waiting on the check, so nothing has left.
        c.settle_holding(|c, s| checks_ownership(c, s, 1));
        assert!(debit_is_saved(&c), "seed {seed}");
        assert_eq!(seen.credit_runs(), 0, "seed {seed}");
        c.crash(1);
        c.settle();
        assert!(
            matches!(c.ended(&call), Some(Err(CallError::Unknown(_)))),
            "seed {seed}: the caller cannot tell: {:?}",
            c.ended(&call)
        );
        assert_eq!(seen.credit_runs(), 0, "seed {seed}: the request never left");
        after_the_crash(&mut c, &seen, seed, 0);
        assert_eq!(saved(&c, "2").balance, 10);
    }
}

#[test]
fn the_sender_crashes_with_the_request_in_flight_and_it_never_arrives() {
    for seed in 0..SEEDS {
        let (mut c, seen) = bank(seed, 2);
        let call = start_transfer(&mut c, 2);
        c.settle_holding(|c, s| carries(c, s, CREDIT));
        assert!(c.ended(&call).is_some(), "seed {seed}: the gate opened");
        let frames: Vec<u64> = c.sim().net.frames.keys().copied().collect();
        assert_eq!(frames.len(), 1, "seed {seed}: the Credit is on its way");
        c.crash(1);
        // The connection breaks, and the frame on it is lost.
        c.settle_holding(|c, s| carries(c, s, CREDIT));
        c.apply(Step::NetLose(frames[0]));
        assert_eq!(seen.credit_runs(), 0, "seed {seed}");
        after_the_crash(&mut c, &seen, seed, 0);
        assert_eq!(saved(&c, "2").applied.len(), 1);
    }
}

#[test]
fn the_sender_crashes_with_the_request_in_flight_and_it_runs_anyway() {
    for seed in 0..SEEDS {
        let (mut c, seen) = bank(seed, 2);
        start_transfer(&mut c, 2);
        c.settle_holding(|c, s| carries(c, s, CREDIT));
        c.crash(1);
        // A frame already sent can still arrive. Its handler runs, and its answer has nobody to go to.
        c.settle();
        assert_eq!(seen.credit_runs(), 1, "seed {seed}: it ran");
        assert_eq!(saved(&c, "2").balance, 10, "seed {seed}");
        after_the_crash(&mut c, &seen, seed, 1);
        assert!(
            seen.credit_runs() >= 2,
            "seed {seed}: a repeat, which account 2 recognised"
        );
    }
}

#[test]
fn the_sender_crashes_with_the_reply_on_its_way_back() {
    for seed in 0..SEEDS {
        let (mut c, seen) = bank(seed, 2);
        start_transfer(&mut c, 2);
        // The credit is saved and its answer is on the wire, held back from node 1. A held answer for the call from node 2 stays.
        c.settle_holding(|c, s| answers(c, s, 1));
        assert_eq!(seen.credit_runs(), 1, "seed {seed}");
        assert_eq!(saved(&c, "2").balance, 10, "seed {seed}");
        assert!(saved(&c, "1").pending.contains_key("t7"), "seed {seed}");
        assert!(!c.sim().net.answers.is_empty(), "seed {seed}");
        c.crash(1);
        c.settle();
        after_the_crash(&mut c, &seen, seed, 1);
        assert!(seen.credit_runs() >= 2, "seed {seed}");
    }
}

/// The same three, with the actor loading on another node instead of the one that came back.
#[test]
fn the_sender_crashes_for_good_and_the_timer_fires_on_another_node() {
    for (seed, hold) in (0..SEEDS).zip([0, 1, 2].into_iter().cycle()) {
        let (mut c, seen) = bank(seed, 3);
        start_transfer(&mut c, 2);
        match hold {
            0 => c.settle_holding(|c, s| checks_ownership(c, s, 1)),
            1 => c.settle_holding(|c, s| carries(c, s, CREDIT)),
            _ => c.settle_holding(|c, s| answers(c, s, 1)),
        }
        c.crash(1);
        c.pass(RECOVERY);
        assert!(!c.sim().booted(1));
        assert!(seen.firings() >= 1, "seed {seed}: hold {hold}");
        settled_at_90_and_10(&c, seed);
    }
}

// ---- The other failures ----

/// Lost reply: the connection breaks after account 2 saves. The `Response` says unknown, the timer fires, and account 2 is
/// credited once.
#[test]
fn a_lost_reply_says_unknown_the_timer_fires_and_the_credit_counts_once() {
    for seed in 0..SEEDS {
        let (mut c, seen) = bank(seed, 2);
        start_transfer(&mut c, 2);
        c.settle_holding(|c, s| answers(c, s, 1));
        assert_eq!(saved(&c, "2").balance, 10, "seed {seed}");
        c.apply(Step::NetBreak(1, 2));
        c.settle();
        let heard = seen.responses();
        assert!(
            matches!(heard.as_slice(), [(at, label, Some(RequestError::Unknown(_)))] if at == "account/1" && label == "t7"),
            "seed {seed}: {heard:?}"
        );
        assert!(saved(&c, "1").pending.contains_key("t7"), "seed {seed}");
        c.pass(RETRY_AFTER * 2);
        assert_eq!(seen.firings(), 1, "seed {seed}");
        assert_eq!(seen.credit_runs(), 2, "seed {seed}");
        settled_at_90_and_10(&c, seed);
    }
}

/// A1: the node crashes before the changes are saved. The handler's changes, its request and its timer all go together.
#[test]
fn a_crash_before_the_save_loses_the_debit_the_request_and_the_timer_together() {
    for seed in 0..SEEDS {
        let (mut c, seen) = bank(seed, 2);
        let call = start_transfer(&mut c, 2);
        c.settle_holding(|c, s| uploads(c, s, 1));
        assert!(!debit_is_saved(&c), "seed {seed}");
        c.crash(1);
        // Whatever upload was on its way never lands.
        let lost: Vec<_> = c
            .sim()
            .operations()
            .filter(|(id, _, done)| id.process().node == 1 && !done)
            .map(|(id, _, _)| id)
            .collect();
        for id in lost {
            c.apply(Step::Drop(id));
        }
        c.settle();
        assert!(
            matches!(c.ended(&call), Some(Err(CallError::Unknown(_)))),
            "seed {seed}: {:?}",
            c.ended(&call)
        );
        c.boot(1);
        c.pass(RECOVERY);
        assert_eq!(seen.firings(), 0, "seed {seed}");
        assert_eq!(seen.credit_runs(), 0, "seed {seed}");
        let one = c.actor::<Account>("1");
        let state = c.call(2, &one, Read {}).unwrap();
        assert_eq!(state.balance, 100, "seed {seed}: nothing happened");
        assert!(state.pending.is_empty(), "seed {seed}");
    }
}

/// A1 and A2's third run: a planned restart with the request on its way. It ends the same way a crash does, or better.
#[test]
fn a_planned_restart_with_a_request_out_still_settles() {
    for seed in 0..SEEDS {
        let (mut c, seen) = bank(seed, 3);
        start_transfer(&mut c, 2);
        c.settle_holding(|c, s| carries(c, s, CREDIT));
        c.shutdown(1);
        c.settle();
        c.pass(Duration::from_secs(5));
        // A node that shut down has finished, so its process ends and it comes back.
        c.crash(1);
        c.boot(1);
        c.pass(RECOVERY);
        assert!(seen.credit_runs() >= 1, "seed {seed}");
        settled_at_90_and_10(&c, seed);
    }
}

/// A3: a client retries after the unknown error, and the design's handler does not recognise the id. The money leaves twice and
/// arrives once. This documents it.
#[test]
fn a_client_retry_after_unknown_debits_twice_on_the_designs_example() {
    for seed in 0..SEEDS {
        let (mut c, _seen) = bank(seed, 2);
        let call = start_transfer(&mut c, 2);
        c.settle_holding(|c, s| answers(c, s, 2));
        // Only the client's answer is held, so account 1 has finished: its answer is what breaks.
        c.apply(Step::NetBreak(2, 1));
        c.settle();
        assert!(
            matches!(c.ended(&call), Some(Err(CallError::Unknown(_)))),
            "seed {seed}: {:?}",
            c.ended(&call)
        );
        let one = c.actor::<Account>("1");
        c.call(2, &one, t7()).unwrap();
        c.pass(RETRY_AFTER * 3);
        assert_eq!(saved(&c, "1").balance, 80, "seed {seed}: it left twice");
        assert_eq!(saved(&c, "2").balance, 10, "seed {seed}: it arrived once");
    }
}

/// A4: the receiver's handler returns an error. Its `Response` carries it, and what it changed in memory and in its state does
/// not last. The timer's next try works.
#[test]
fn a_receivers_failure_comes_back_in_its_response_and_its_state_is_unchanged() {
    for seed in 0..SEEDS {
        let (mut c, seen) = bank(seed, 2);
        seen.credits_fail.store(true, Ordering::Relaxed);
        start_transfer(&mut c, 2);
        c.settle();
        let heard = seen.responses();
        assert!(
            matches!(heard.as_slice(), [(at, label, Some(RequestError::Handler(why)))]
                if at == "account/1" && label == "t7" && why.contains("no credits")),
            "seed {seed}: {heard:?}"
        );
        let two = c.actor::<Account>("2");
        let read = c.call(2, &two, Read {}).unwrap();
        assert_eq!(read.balance, 0, "seed {seed}: the instance was rebuilt");
        assert!(read.applied.is_empty(), "seed {seed}");
        assert!(saved(&c, "1").pending.contains_key("t7"), "seed {seed}");
        seen.credits_fail.store(false, Ordering::Relaxed);
        c.pass(RETRY_AFTER * 2);
        settled_at_90_and_10(&c, seed);
        assert_eq!(seen.responses().last().unwrap().2, None, "seed {seed}");
    }
}

/// A13: a request with no timer whose `Response` is lost. The actor waits forever, which the docs have to say and the compiler
/// cannot stop.
#[test]
fn a_request_with_no_timer_whose_response_is_lost_waits_forever() {
    for seed in 0..SEEDS {
        let (mut c, seen) = bank(seed, 2);
        let one = c.actor::<Account>("1");
        let message = AskOnly {
            id: "t7".into(),
            to: "2".into(),
            amount: 10,
        };
        c.send(2, &one, &message, Waits::default()).unwrap();
        c.settle_holding(|c, s| answers(c, s, 1));
        c.crash(1);
        c.settle();
        c.boot(1);
        c.pass(Duration::from_secs(3_600));
        assert_eq!(seen.responses(), [], "seed {seed}");
        assert_eq!(seen.firings(), 0, "seed {seed}");
        let state = saved(&c, "1");
        assert_eq!(
            state.pending.get("t7"),
            Some(&10),
            "seed {seed}: still waiting"
        );
        assert_eq!(saved(&c, "2").balance, 10, "seed {seed}: it did arrive");
    }
}

/// A14: a timer's handler keeps failing. The timer goes after its retries, the transfer stays pending with its money out of
/// both balances, and nothing else happens. No crate has a metric for this yet, so the count of firings stands in for one.
#[test]
fn a_timer_handler_that_always_fails_goes_after_its_retries() {
    for seed in 0..SEEDS {
        let (mut c, seen) = bank(seed, 2);
        seen.credits_fail.store(true, Ordering::Relaxed);
        seen.firings_fail.store(true, Ordering::Relaxed);
        start_transfer(&mut c, 2);
        c.settle();
        c.pass(RECOVERY);
        assert_eq!(seen.firings(), 4, "seed {seed}: its try and its 3 retries");
        let (one, two) = (saved(&c, "1"), saved(&c, "2"));
        assert_eq!(one.balance, 90, "seed {seed}");
        assert_eq!(two.balance, 0, "seed {seed}");
        assert_eq!(one.pending.get("t7"), Some(&10), "seed {seed}");
        let timers = c.sim().restorable_timers("account/1").unwrap();
        assert!(timers.rows.is_empty(), "seed {seed}: {:?}", timers.rows);
    }
}

/// A `Response` follows a moved actor: account 1 is handed off with its request out, and another node takes it. The node that made
/// the request still holds the request's ending, so the `Response` goes from there.
#[test]
fn a_response_follows_a_moved_actor() {
    for seed in 0..SEEDS {
        let (mut c, seen) = bank(seed, 3);
        start_transfer(&mut c, 2);
        let hold = |c: &temperd_dst::Cluster<temperd_testing::Sim>, s: &Step| carries(c, s, CREDIT);
        c.settle_holding(hold);
        c.shutdown(1);
        c.settle_holding(hold);
        assert!(
            c.sim().activation(1, "account/1").is_none(),
            "seed {seed}: it left"
        );
        // Node 3 asks for it, so node 3 now holds it.
        let one = c.actor::<Account>("1");
        let read = c
            .send(
                3,
                &one,
                &Read {},
                Waits {
                    retrying: true,
                    timeout: None,
                },
            )
            .unwrap();
        c.settle_holding(hold);
        c.pass_holding(Duration::from_secs(1), hold);
        c.ended(&read).unwrap().unwrap();
        assert!(c.sim().activation(3, "account/1").is_some(), "seed {seed}");
        c.settle();
        let (id, response) = c.responses().iter().next().unwrap();
        assert_eq!(
            response.process.node, 1,
            "seed {seed}: sent from where the request left"
        );
        assert_eq!(
            c.sim().audit.call(*id).unwrap().node,
            3,
            "seed {seed}: run where the actor is"
        );
        assert!(
            c.sim()
                .coverage
                .contains("a Response followed a moved actor")
        );
        assert_eq!(seen.responses().len(), 1, "seed {seed}");
        settled_at_90_and_10(&c, seed);
    }
}

/// A `Response` waits out a full mailbox, as the retry helper does.
#[test]
fn a_response_waits_out_a_full_mailbox() {
    let mut reached = 0;
    for seed in 0..SEEDS {
        let (build, seen) = build(seed, 2);
        let mut c = build
            .execution(ExecTuning {
                scanner: true,
                mailbox_limit: 1,
                ..ExecTuning::default()
            })
            .start()
            .unwrap();
        let (one, two) = (c.actor::<Account>("1"), c.actor::<Account>("2"));
        c.call(1, &one, Deposit { amount: 100 }).unwrap();
        c.call(2, &two, Deposit { amount: 0 }).unwrap();
        start_transfer(&mut c, 2);
        // The credit is done and its answer waits, while mail for account 1 piles up on its node.
        c.settle_holding(|c, s| answers(c, s, 1));
        let mail: Vec<_> = (0..4)
            .map(|_| c.send(1, &one, &Read {}, Waits::default()).unwrap())
            .collect();
        for step in c.moving_steps(|c, s| !answers(c, s, 1)) {
            c.apply(step);
        }
        c.settle();
        c.pass(Duration::from_secs(1));
        assert!(mail.iter().all(|m| c.ended(m).is_some()), "seed {seed}");
        assert_eq!(seen.responses().len(), 1, "seed {seed}");
        reached += u64::from(
            c.sim()
                .coverage
                .contains("a Response waited out a full mailbox"),
        );
        settled_at_90_and_10(&c, seed);
    }
    assert!(reached > 0, "none of these seeds filled the mailbox first");
}

/// A cluster whose messages stop at this size, so that these do not have to hold 4 MiB.
fn small_messages(seed: u64) -> (TestCluster, Arc<Seen>) {
    let (build, seen) = build(seed, 2);
    let mut c = build
        .messaging(MessagingTuning {
            max_message_bytes: LIMIT,
            ..MessagingTuning::default()
        })
        .start()
        .unwrap();
    let (one, two) = (c.actor::<Account>("1"), c.actor::<Account>("2"));
    c.call(1, &one, Deposit { amount: 100 }).unwrap();
    c.call(2, &two, Deposit { amount: 0 }).unwrap();
    (c, seen)
}

/// A9: a request over the limit is an error where the handler makes it, so the handler can decide, and nothing leaves.
#[test]
fn an_oversized_request_fails_where_the_handler_makes_it() {
    for seed in 0..SEEDS {
        let (mut c, seen) = small_messages(seed);
        let one = c.actor::<Account>("1");
        let asked = c
            .call(
                1,
                &one,
                AskBig {
                    to: "2".into(),
                    reply_bytes: 0,
                    fill_bytes: 2 * LIMIT as u64,
                    label_bytes: 3,
                },
            )
            .unwrap();
        assert!(asked.refused.contains("over"), "seed {seed}: {asked:?}");
        c.settle();
        assert!(seen.bigs.lock().unwrap().is_empty(), "seed {seed}");
        assert_eq!(
            c.request_counts().responses_sent,
            0,
            "seed {seed}: nothing left"
        );
    }
}

/// A9: a reply over the limit fails its handler, whose changes roll back, because it could not reach whoever asked.
#[test]
fn an_oversized_reply_fails_the_handler_and_rolls_back() {
    for seed in 0..SEEDS {
        let (mut c, seen) = small_messages(seed);
        let two = c.actor::<Account>("2");
        let big = Big {
            reply_bytes: LIMIT as u64,
            fill: vec![],
        };
        let ended = c.call(1, &two, big).unwrap_err();
        assert!(
            matches!(&ended, CallError::Handler(why) if why.contains("reply")),
            "seed {seed}: {ended:?}"
        );
        assert_eq!(c.call(2, &two, Read {}).unwrap().balance, 0, "seed {seed}");
        // The same through a request, so its `Response` says the handler failed.
        let one = c.actor::<Account>("1");
        let asked = AskBig {
            to: "2".into(),
            reply_bytes: LIMIT as u64,
            fill_bytes: 0,
            label_bytes: 3,
        };
        c.call(1, &one, asked).unwrap();
        c.settle();
        let bigs = seen.bigs.lock().unwrap();
        assert!(
            matches!(bigs.as_slice(), [Err(RequestError::Handler(_))]),
            "seed {seed}: {bigs:?}"
        );
    }
}

/// A9: the largest reply a handler can return still fits in its `Response`, name and label and all.
#[test]
fn a_reply_at_the_limit_still_fits_in_its_response() {
    for seed in 0..SEEDS {
        let (mut c, seen) = small_messages(seed);
        let one = c.actor::<Account>("1");
        // A simulated body holds 8 bytes more than a real one, and `BigReply` adds 3 bytes to what it holds.
        let most = LIMIT - 8 - temperd::REPLY_ROOM - 3;
        for (bytes, fits) in [(most, true), (most + 1, false)] {
            let asked = AskBig {
                to: "2".into(),
                reply_bytes: bytes as u64,
                fill_bytes: 0,
                label_bytes: 3,
            };
            c.call(1, &one, asked).unwrap();
            c.settle();
            let bigs = seen.bigs.lock().unwrap();
            let last = bigs.last().unwrap();
            if fits {
                assert_eq!(*last, Ok(most), "seed {seed}");
            } else {
                assert!(
                    matches!(last, Err(RequestError::Handler(_))),
                    "seed {seed}: {last:?}"
                );
            }
        }
        assert_eq!(c.request_counts().replies_too_large, 0, "seed {seed}");
    }
}

/// A9's corner, which step 4 found: a label can be as long as the author likes, and then the room a reply leaves is not enough.
/// The `Response` loses the reply and says so, so the actor hears something true.
#[test]
fn a_long_label_loses_the_reply_and_the_response_says_so() {
    for seed in 0..SEEDS {
        let (mut c, seen) = small_messages(seed);
        let one = c.actor::<Account>("1");
        let asked = AskBig {
            to: "2".into(),
            reply_bytes: (LIMIT - temperd::REPLY_ROOM - 100) as u64,
            fill_bytes: 0,
            label_bytes: 2 * temperd::REPLY_ROOM as u64,
        };
        c.call(1, &one, asked).unwrap();
        c.settle();
        let bigs = seen.bigs.lock().unwrap();
        assert!(
            matches!(bigs.as_slice(), [Err(RequestError::Unknown(why))] if why.contains("too large")),
            "seed {seed}: {bigs:?}"
        );
        assert_eq!(c.request_counts().replies_too_large, 1, "seed {seed}");
    }
}

/// A9: a call over the limit ends at once.
#[test]
fn an_oversized_request_fails_at_the_call_and_nothing_leaves() {
    let (mut c, seen) = bank(0, 2);
    let one = c.actor::<Account>("1");
    let huge = Deposit { amount: 0 };
    assert!(c.call(1, &one, huge).is_ok());
    let mut too_long = t7();
    too_long.id = "x".repeat(5 << 20);
    assert_eq!(
        c.call(2, &one, too_long).unwrap_err(),
        CallError::NeverRan(NeverRan::TooLarge)
    );
    assert_eq!(seen.credit_runs(), 0);
}

/// A11: an address over the limit fails before anything leaves.
#[test]
fn an_address_over_the_limit_fails_at_the_call() {
    let (mut c, _) = bank(0, 2);
    let far = c.actor::<Account>(&"k".repeat(300));
    assert_eq!(
        c.call(1, &far, Read {}).unwrap_err(),
        CallError::NeverRan(NeverRan::TooLarge)
    );
    assert!(c.sim().audit.call(c.sim().trace.len() as u64).is_none());
}

/// A10: a timeout says the message may still run, and it does.
#[test]
fn a_timeout_ends_the_wait_and_the_message_still_runs() {
    for seed in 0..SEEDS {
        let (mut c, _) = bank(seed, 2);
        let one = c.actor::<Account>("1");
        let waits = Waits {
            retrying: false,
            timeout: Some(Duration::from_secs(2)),
        };
        let deposit = c.send(2, &one, &Deposit { amount: 5 }, waits).unwrap();
        // The deposit runs and the answer is held back, past the caller's wait.
        let hold = |c: &temperd_dst::Cluster<temperd_testing::Sim>, s: &Step| answers(c, s, 2);
        c.settle_holding(hold);
        c.pass_holding(Duration::from_secs(4), hold);
        assert_eq!(
            c.ended(&deposit),
            Some(Err(CallError::TimedOut)),
            "seed {seed}"
        );
        assert_eq!(saved(&c, "1").balance, 105, "seed {seed}: it still ran");
        c.settle();
    }
}

/// A10's other stage: with no connection to a peer, no attempt left, so the timeout can say that nothing ran.
#[test]
fn a_timeout_with_no_attempt_out_says_never_ran() {
    for seed in 0..SEEDS {
        let (mut c, _) = bank(seed, 2);
        let one = c.actor::<Account>("1");
        let waits = Waits {
            retrying: false,
            timeout: Some(Duration::from_secs(2)),
        };
        let hold = |_: &temperd_dst::Cluster<temperd_testing::Sim>, s: &Step| {
            matches!(s, Step::NetOpen(..) | Step::NetCarry(_))
        };
        let deposit = c.send(2, &one, &Deposit { amount: 5 }, waits).unwrap();
        c.settle_holding(hold);
        c.pass_holding(Duration::from_secs(4), hold);
        let ended = c.ended(&deposit);
        assert!(
            matches!(ended, Some(Err(CallError::NeverRan(_)))),
            "seed {seed}: {ended:?}"
        );
        c.settle();
        assert_eq!(saved(&c, "1").balance, 100, "seed {seed}: it never ran");
    }
}

/// A10: once a call has left, nobody has to wait for it. Letting go of it, as dropping a polled future does, leaves it running.
#[test]
fn a_call_nobody_waits_for_still_runs() {
    for seed in 0..SEEDS {
        let (mut c, _) = bank(seed, 2);
        let one = c.actor::<Account>("1");
        c.send(2, &one, &Deposit { amount: 5 }, Waits::default())
            .unwrap();
        c.settle();
        assert_eq!(saved(&c, "1").balance, 105, "seed {seed}");
    }
}

/// A10: a call that was never sent sends nothing. `send_step` builds the step, and only applying it sends.
#[test]
fn a_call_not_sent_sends_nothing() {
    let (mut c, _) = bank(0, 2);
    let one = c.actor::<Account>("1");
    let (_, pending) = c
        .send_step(2, &one, &Deposit { amount: 5 }, Waits::default())
        .unwrap();
    c.settle();
    assert_eq!(c.ended(&pending), None);
    assert_eq!(c.sim().sends.sent.get(&pending.id()).map(|_| ()), None);
    assert_eq!(saved(&c, "1").balance, 100);
}
