//! Execution's schedule tests: real handler futures on the real cores, with real SQLite on
//! the simulated disk. One test for each failure in the design, and for each ordering a
//! review or a model said matters. Each one fails if its audit fails.
use temperd_dst::exec::{ExecTuning, HookMode, Op};
use temperd_dst::{Cluster, Schedule, Step, Tuning};
use temperd_execution::core::{Stage, View};
use temperd_ownership::LEASE_MS;

const A: &str = "account-42";
const ONE: u64 = 1;
const TWO: u64 = 2;

/// A cluster whose nodes run an engine, with node `n` up and holding its lease.
fn cluster(tuning: ExecTuning, nodes: &[u64]) -> (Cluster, Schedule) {
    let mut c = Cluster::new();
    let mut rng = Schedule::seeded(1);
    c.step(Step::UseEngine(tuning)).unwrap();
    for &n in nodes {
        c.step(Step::Boot(n)).unwrap();
        c.drain(&mut rng).unwrap();
    }
    (c, rng)
}
fn up() -> (Cluster, Schedule) {
    cluster(ExecTuning::default(), &[ONE])
}
/// Two nodes where each sees the other's lease as gone, so either can claim at any moment.
/// That is what lets a test take an actor from a node that is still running.
fn rivals() -> Cluster {
    let mut c = Cluster::new();
    let mut rng = Schedule::seeded(1);
    c.step(Step::Configure(Tuning::MODEL)).unwrap();
    c.step(Step::UseEngine(ExecTuning::default())).unwrap();
    for n in [ONE, TWO] {
        c.step(Step::Boot(n)).unwrap();
        c.drain(&mut rng).unwrap();
    }
    c
}
/// Time passes with the node running, so its lease stays renewed.
fn pass(c: &mut Cluster, node: u64, ms: u64) {
    let mut left = ms;
    while left > 0 {
        let tick = left.min(1_000);
        c.step(Step::Advance(tick)).unwrap();
        c.step(Step::Timer(node)).unwrap();
        settle(c, node);
        left -= tick;
    }
}
fn send(c: &mut Cluster, node: u64, actor: &str, id: u64, program: &[Op]) {
    c.step(Step::Receive {
        node,
        actor: actor.into(),
        id,
        program: program.to_vec(),
        limit_ms: None,
    })
    .unwrap();
}
fn view(c: &Cluster, node: u64, actor: &str) -> View {
    c.engine(node)
        .and_then(|e| e.execution().view(actor))
        .expect("this actor has a slot")
}
/// Run every step that can run on `node`, including the bucket's, until none is left or
/// `stop` holds. Steps that would wake a hanging future are left out.
fn settle_until(c: &mut Cluster, node: u64, stop: impl Fn(&Cluster) -> bool) {
    for _ in 0..20_000 {
        if stop(c) {
            return;
        }
        let mut steps = c.io_steps();
        steps.extend(c.executor_steps(node).into_iter().filter(|s| match s {
            Step::Unblock(..) => false,
            // A hook waits once, unless it hangs.
            Step::Wake(_, work) => {
                c.task_message(node, *work).is_none() && c.task_polls(node, *work) < 2
            }
            _ => true,
        }));
        let Some(step) = steps.into_iter().next() else {
            return;
        };
        c.step(step).unwrap();
    }
    panic!("the node did not settle");
}
fn settle(c: &mut Cluster, node: u64) {
    settle_until(c, node, |_| false);
}
/// The future running this message.
fn work_of(c: &Cluster, node: u64, id: u64) -> u64 {
    c.outstanding(node)
        .tasks
        .into_iter()
        .find(|w| c.task_message(node, *w) == Some(id))
        .expect("this message is running")
}
fn ended(c: &Cluster, id: u64) -> Option<temperd_dst::Ended> {
    c.audit.call(id).and_then(|call| call.ended())
}
use temperd_dst::Ended;

/// Run until this message's future exists, unpolled.
fn advance_handler(c: &mut Cluster, node: u64, id: u64) {
    settle_until(c, node, |c| {
        let t = c.outstanding(node).tasks;
        t.iter().any(|w| c.task_message(node, *w) == Some(id))
    });
}
/// Poll this message's future if it can run, so it reaches its next outside call.
fn poll_to_wait(c: &mut Cluster, node: u64, id: u64) {
    let w = work_of(c, node, id);
    if c.executor_steps(node).contains(&Step::Poll(node, w)) {
        c.step(Step::Poll(node, w)).unwrap();
    }
}

// ---- The design's walkthrough ----

/// Three messages arrive together: a deposit, a balance read and a second deposit.
#[test]
fn three_messages_step_by_step() {
    let (mut c, _) = up();
    send(&mut c, ONE, A, 1, &[Op::Write]);
    send(&mut c, ONE, A, 2, &[Op::Read]);
    send(&mut c, ONE, A, 3, &[Op::Write]);
    settle(&mut c, ONE);
    for id in [1, 2, 3] {
        assert_eq!(ended(&c, id), Some(Ended::Reply), "message {id}");
    }
    assert_eq!(c.audit.call(1).unwrap().reply(), Some(&[1][..]));
    assert_eq!(c.audit.call(2).unwrap().reply(), Some(&[1][..]));
    assert_eq!(c.audit.call(3).unwrap().reply(), Some(&[1, 3][..]));
    assert_eq!(view(&c, ONE, A).stage, Stage::Ready);
    assert!(c.coverage.contains("a handler started"));
}

// ---- F1 to F3: failed handlers ----

fn fails_and_leaves_the_actor_as_it_was(program: &[Op]) {
    let (mut c, _) = up();
    send(&mut c, ONE, A, 1, &[Op::Write]);
    settle(&mut c, ONE);
    let mut failing = vec![
        Op::Write,
        Op::Send {
            to: "b".into(),
            id: 90,
        },
    ];
    failing.extend_from_slice(program);
    send(&mut c, ONE, A, 2, &failing);
    send(&mut c, ONE, A, 3, &[Op::Read]);
    settle(&mut c, ONE);
    assert_eq!(ended(&c, 2), Some(Ended::HandlerError));
    // The rebuilt instance read saved state, and message 3 compared its memory with it.
    assert_eq!(ended(&c, 3), Some(Ended::Reply));
    assert_eq!(c.audit.call(3).unwrap().reply(), Some(&[1][..]));
    assert!(!c.coverage.contains("a send left with its change"));
}

#[test]
fn f1_a_handler_returns_an_error() {
    fails_and_leaves_the_actor_as_it_was(&[Op::Error]);
}

#[test]
fn f2_a_handler_panics() {
    fails_and_leaves_the_actor_as_it_was(&[Op::Panic]);
}

#[test]
fn f2_a_panic_inside_a_database_call_is_a_failed_handler() {
    fails_and_leaves_the_actor_as_it_was(&[Op::PanicInCall]);
}

#[test]
fn f2_a_panic_leaves_other_actors_running() {
    let (mut c, _) = up();
    send(&mut c, ONE, "other", 1, &[Op::Write, Op::Await]);
    advance_handler(&mut c, ONE, 1);
    send(&mut c, ONE, A, 2, &[Op::Panic]);
    settle(&mut c, ONE);
    assert_eq!(ended(&c, 2), Some(Ended::HandlerError));
    assert_eq!(ended(&c, 1), None, "it still waits on its outside call");
    let w = work_of(&c, ONE, 1);
    c.step(Step::Wake(ONE, w)).unwrap();
    settle(&mut c, ONE);
    assert_eq!(ended(&c, 1), Some(Ended::Reply));
}

#[test]
fn f3_a_handler_past_its_limit_is_cancelled_at_its_next_await() {
    let (mut c, _) = up();
    c.step(Step::Receive {
        node: ONE,
        actor: A.into(),
        id: 1,
        program: vec![Op::WriteBlob, Op::Hang],
        limit_ms: Some(50),
    })
    .unwrap();
    advance_handler(&mut c, ONE, 1);
    let w = work_of(&c, ONE, 1);
    c.step(Step::Poll(ONE, w)).unwrap();
    c.step(Step::Advance(50)).unwrap();
    c.step(Step::Timer(ONE)).unwrap();
    assert!(view(&c, ONE, A).cancelled);
    send(&mut c, ONE, A, 2, &[Op::Write, Op::Read]);
    settle(&mut c, ONE);
    assert_eq!(ended(&c, 1), Some(Ended::HandlerError));
    assert_eq!(ended(&c, 2), Some(Ended::Reply));
    assert_eq!(c.audit.call(2).unwrap().reply(), Some(&[2][..]));
    assert!(c.coverage.contains("a cancel landed at an await"));
}

// ---- F4: two actors send to each other ----

#[test]
fn f4_two_actors_send_each_other_messages_at_the_same_moment() {
    let (mut c, _) = up();
    let to_b = Op::Send {
        to: "b".into(),
        id: 11,
    };
    let to_a = Op::Send {
        to: "a".into(),
        id: 12,
    };
    send(&mut c, ONE, "a", 1, &[Op::Write, to_b, Op::Await]);
    send(&mut c, ONE, "b", 2, &[Op::Write, to_a, Op::Await]);
    advance_handler(&mut c, ONE, 1);
    advance_handler(&mut c, ONE, 2);
    // Each handler waits, and neither waits on the other: the sends leave only afterwards.
    poll_to_wait(&mut c, ONE, 1);
    poll_to_wait(&mut c, ONE, 2);
    assert!(!c.coverage.contains("a send left with its change"));
    for id in [1, 2] {
        let w = work_of(&c, ONE, id);
        c.step(Step::Wake(ONE, w)).unwrap();
    }
    settle(&mut c, ONE);
    assert_eq!(ended(&c, 1), Some(Ended::Reply));
    assert_eq!(ended(&c, 2), Some(Ended::Reply));
    assert!(c.coverage.contains("a send left with its change"));
}

// ---- F5, F6: losing the actor with replies held ----

#[test]
fn f5_a_crash_with_replies_held_lets_none_out() {
    let (mut c, mut rng) = up();
    send(&mut c, ONE, A, 1, &[Op::Write]);
    send(
        &mut c,
        ONE,
        A,
        2,
        &[
            Op::Write,
            Op::Send {
                to: "b".into(),
                id: 90,
            },
        ],
    );
    settle_until(&mut c, ONE, |c| {
        c.engine(ONE)
            .and_then(|e| e.execution().view(A))
            .is_some_and(|v| v.tickets.len() == 2)
    });
    c.step(Step::Crash(ONE)).unwrap();
    assert_eq!(ended(&c, 1), Some(Ended::Unknown));
    assert_eq!(ended(&c, 2), Some(Ended::Unknown));
    assert!(!c.coverage.contains("a send left with its change"));
    // A new process on the same disk serves the actor from what the bucket holds.
    c.step(Step::Boot(ONE)).unwrap();
    c.drain(&mut rng).unwrap();
    send(&mut c, ONE, A, 3, &[Op::Read]);
    settle(&mut c, ONE);
    assert_eq!(ended(&c, 3), Some(Ended::Reply));
    assert_eq!(
        c.audit.call(3).unwrap().reply(),
        Some(&[][..]),
        "nothing was uploaded"
    );
}

#[test]
fn f6_a_failed_check_fails_held_replies_and_drops_held_sends() {
    let mut c = rivals();
    send(&mut c, ONE, A, 1, &[Op::Write]);
    settle(&mut c, ONE);
    // Another node takes the actor while this one holds a reply.
    send(
        &mut c,
        ONE,
        A,
        2,
        &[
            Op::Write,
            Op::Send {
                to: "b".into(),
                id: 90,
            },
        ],
    );
    settle_until(&mut c, ONE, |c| {
        c.engine(ONE)
            .and_then(|e| e.execution().view(A))
            .is_some_and(|v| !v.tickets.is_empty())
    });
    assert_eq!(ended(&c, 2), None);
    c.step(Step::Pause(ONE)).unwrap();
    send(&mut c, TWO, A, 3, &[Op::Read]);
    settle(&mut c, TWO);
    assert_eq!(ended(&c, 3), Some(Ended::Reply));
    assert_eq!(c.audit.call(3).unwrap().reply(), Some(&[1][..]));
    c.step(Step::Resume(ONE)).unwrap();
    settle(&mut c, ONE);
    assert_eq!(ended(&c, 2), Some(Ended::Unknown));
    assert!(!c.coverage.contains("a send left with its change"));
    assert!(c.coverage.contains("check fenced an owner"));
}

/// A node past its lease that has had no timer step, so it has not stopped and still serves what it
/// holds. A peer has taken the actor. A handler that changes nothing has no commit, and it and its
/// send still wait for an ownership check, which fails.
#[test]
fn f6_past_expiry_a_handler_that_changes_nothing_cannot_reply_or_send_after_a_takeover() {
    let (mut c, _) = cluster(ExecTuning::default(), &[ONE, TWO]);
    send(&mut c, ONE, A, 1, &[Op::Write]);
    settle(&mut c, ONE);
    assert_eq!(ended(&c, 1), Some(Ended::Reply));
    // Time passes with only the peer's timers running.
    pass(&mut c, TWO, LEASE_MS + 1);
    assert!(c.live(ONE), "no timer step, so it has not stopped");
    assert_eq!(c.next_wakeup_ms(ONE), Some(0), "its lease has expired");
    send(&mut c, TWO, A, 2, &[Op::Read]);
    settle(&mut c, TWO);
    assert_eq!(c.audit.call(2).unwrap().reply(), Some(&[1][..]));

    let to_b = |id| Op::Send { to: "b".into(), id };
    send(&mut c, ONE, A, 3, &[Op::Read, to_b(90)]);
    settle(&mut c, ONE);
    assert_eq!(ended(&c, 3), Some(Ended::Unknown));
    assert!(c.audit.call(3).unwrap().reply().is_none());
    assert!(!c.coverage.contains("a send left with its change"));
    assert!(c.coverage.contains("check fenced an owner"));
    assert!(c.live(ONE), "the check did this, not the lease");

    // The same program on the node that holds the actor does both, so the program can send.
    send(&mut c, TWO, A, 4, &[Op::Read, to_b(91)]);
    settle(&mut c, TWO);
    assert_eq!(ended(&c, 4), Some(Ended::Reply));
    assert!(c.coverage.contains("a send left with its change"));
}

// ---- F7: a blocked handler ----

#[test]
fn f7_a_handler_that_blocks_its_thread_cannot_be_cancelled_until_it_returns() {
    let (mut c, _) = up();
    c.step(Step::Receive {
        node: ONE,
        actor: A.into(),
        id: 1,
        program: vec![Op::Write],
        limit_ms: Some(50),
    })
    .unwrap();
    send(&mut c, ONE, "other", 2, &[Op::Write]);
    advance_handler(&mut c, ONE, 1);
    let w = work_of(&c, ONE, 1);
    c.step(Step::Block(ONE, w)).unwrap();
    c.step(Step::Advance(50)).unwrap();
    c.step(Step::Timer(ONE)).unwrap();
    assert!(c.step(Step::Poll(ONE, w)).is_err());
    // The other actor keeps running, and so do leases and checks.
    settle(&mut c, ONE);
    assert_eq!(ended(&c, 2), Some(Ended::Reply));
    assert_eq!(ended(&c, 1), None);
    assert!(c.live(ONE));
    c.step(Step::Unblock(ONE, w)).unwrap();
    settle(&mut c, ONE);
    assert_eq!(ended(&c, 1), Some(Ended::HandlerError));
}

// ---- F8: a burst ----

#[test]
fn f8_a_burst_past_the_mailbox_limit_fails_at_once() {
    let tuning = ExecTuning {
        mailbox_limit: 3,
        ..ExecTuning::default()
    };
    let (mut c, _) = cluster(tuning, &[ONE]);
    for id in 1..=4 {
        send(&mut c, ONE, A, id, &[Op::Read]);
    }
    assert_eq!(ended(&c, 4), Some(Ended::Refused));
    assert!(c.coverage.contains("a message refused by a full mailbox"));
    settle(&mut c, ONE);
    for id in 1..=3 {
        assert_eq!(ended(&c, id), Some(Ended::Reply));
    }
}

// ---- Hooks ----

#[test]
fn a_hook_that_fails_on_a_first_load_refuses_the_mail_and_the_next_load_tries_again() {
    let (mut c, _) = up();
    send(&mut c, ONE, A, 1, &[Op::Write, Op::SetHook(HookMode::Fail)]);
    settle(&mut c, ONE);
    pass(&mut c, ONE, 300_000);
    assert!(c.engine(ONE).unwrap().execution().view(A).is_none());
    send(&mut c, ONE, A, 2, &[Op::Read]);
    settle(&mut c, ONE);
    assert_eq!(ended(&c, 2), Some(Ended::Refused));
    assert!(c.coverage.contains("a message refused by a failed hook"));
    assert!(c.engine(ONE).unwrap().execution().view(A).is_none());
}

#[test]
fn a_hook_past_its_limit_is_leftover_work() {
    let tuning = ExecTuning {
        loading_limit: 1,
        ..ExecTuning::default()
    };
    let (mut c, _) = cluster(tuning, &[ONE]);
    send(&mut c, ONE, A, 1, &[Op::Write, Op::SetHook(HookMode::Hang)]);
    settle(&mut c, ONE);
    pass(&mut c, ONE, 300_000);
    send(&mut c, ONE, A, 2, &[Op::Read]);
    send(&mut c, ONE, "other", 3, &[Op::Read]);
    settle(&mut c, ONE);
    // An actor in its activation hook holds no load place (0c7b38b90), so the other actor loads past the hung hook.
    assert_eq!(
        ended(&c, 3),
        Some(Ended::Reply),
        "a hook holds no load place"
    );
    let hook = c.outstanding(ONE).tasks[0];
    c.step(Step::Block(ONE, hook)).unwrap();
    pass(&mut c, ONE, 29_000);
    assert_eq!(ended(&c, 2), None);
    pass(&mut c, ONE, 1_000);
    assert_eq!(ended(&c, 2), Some(Ended::Refused));
    assert!(
        view(&c, ONE, A).in_flight > 0,
        "the blocked hook is still there"
    );
    c.step(Step::Unblock(ONE, hook)).unwrap();
    settle(&mut c, ONE);
    assert!(c.engine(ONE).unwrap().execution().view(A).is_none());
}

#[test]
fn a_failed_rebuild_lets_the_error_out_and_then_closes() {
    let (mut c, _) = up();
    send(&mut c, ONE, A, 1, &[Op::Write, Op::SetHook(HookMode::Fail)]);
    send(&mut c, ONE, A, 2, &[Op::Error]);
    settle(&mut c, ONE);
    assert_eq!(ended(&c, 1), Some(Ended::Reply));
    assert_eq!(ended(&c, 2), Some(Ended::HandlerError));
    assert!(c.engine(ONE).unwrap().execution().view(A).is_none());
}

#[test]
fn a_write_in_the_activation_hook_is_refused() {
    // The test actor's hook always tries one, and the audit fails the run if it lands.
    let (mut c, _) = up();
    send(&mut c, ONE, A, 1, &[Op::Read]);
    settle(&mut c, ONE);
    assert_eq!(ended(&c, 1), Some(Ended::Reply));
}

// ---- Closing and reloads ----

#[test]
fn a_message_during_closing_waits_and_starts_a_reload() {
    let (mut c, _) = up();
    send(&mut c, ONE, A, 1, &[Op::Write]);
    settle(&mut c, ONE);
    pass(&mut c, ONE, 299_000);
    assert_eq!(view(&c, ONE, A).stage, Stage::Ready);
    c.step(Step::Advance(1_000)).unwrap();
    c.step(Step::Timer(ONE)).unwrap();
    assert_eq!(view(&c, ONE, A).stage, Stage::Closing);
    send(&mut c, ONE, A, 2, &[Op::Read]);
    assert_eq!(view(&c, ONE, A).mailbox, [2]);
    settle(&mut c, ONE);
    assert_eq!(ended(&c, 2), Some(Ended::Reply));
    assert_eq!(c.audit.call(2).unwrap().reply(), Some(&[1][..]));
    assert!(c.coverage.contains("reused the local file"));
}

#[test]
fn an_idle_actor_leaves_nothing_behind() {
    let (mut c, _) = up();
    send(&mut c, ONE, A, 1, &[Op::Write]);
    settle(&mut c, ONE);
    pass(&mut c, ONE, 300_000);
    assert!(c.live(ONE));
    assert!(c.engine(ONE).unwrap().execution().view(A).is_none());
    assert_eq!(c.engine(ONE).unwrap().execution().loaded_count(), 0);
}

/// A load with no message may not take the node's last `loading_limit` places (9eab5a92b): with 2 places and 1 for
/// loading, it stops at 1 loaded, on a node that is not full, and closes the idle actor holding that place to load.
#[test]
fn a_load_with_no_message_leaves_the_last_places_to_messages() {
    let tuning = ExecTuning {
        loaded_limit: 2,
        loading_limit: 1,
        ..ExecTuning::default()
    };
    let (mut c, _) = cluster(tuning, &[ONE]);
    send(&mut c, ONE, A, 1, &[Op::Read]);
    settle(&mut c, ONE);
    assert_eq!(c.engine(ONE).unwrap().execution().loaded_count(), 1);
    c.step(Step::Load(ONE, "other".into())).unwrap();
    settle(&mut c, ONE);
    assert!(
        c.coverage
            .contains("execution: loads with no message wait, leaving the last places to messages")
    );
    let execution = c.engine(ONE).unwrap().execution();
    assert!(execution.view(A).is_none(), "the idle actor made room");
    assert!(
        execution.view("other").is_some(),
        "the load with no message took it"
    );
}

#[test]
fn a_reload_waits_for_a_handler_a_fence_left_running() {
    let mut c = rivals();
    send(&mut c, ONE, A, 1, &[Op::Write]);
    send(&mut c, ONE, A, 2, &[Op::Write]);
    // Message 1 is held, message 2 runs, and its thread is blocked.
    advance_handler(&mut c, ONE, 2);
    let w = work_of(&c, ONE, 2);
    c.step(Step::Block(ONE, w)).unwrap();
    // Another node takes the actor, and this node's check fails.
    c.step(Step::Pause(ONE)).unwrap();
    send(&mut c, TWO, A, 3, &[Op::Read]);
    settle(&mut c, TWO);
    c.step(Step::Resume(ONE)).unwrap();
    settle(&mut c, ONE);
    assert_eq!(ended(&c, 1), Some(Ended::Unknown));
    assert_eq!(ended(&c, 2), Some(Ended::Unknown));
    assert_eq!(view(&c, ONE, A).stage, Stage::Waiting);
    // A new message waits behind the handler, which still has the old database open.
    send(&mut c, ONE, A, 4, &[Op::Read]);
    settle(&mut c, ONE);
    assert_eq!(ended(&c, 4), None);
    assert_eq!(view(&c, ONE, A).mailbox, [4]);
    c.step(Step::Unblock(ONE, w)).unwrap();
    settle(&mut c, ONE);
    assert_eq!(ended(&c, 4), Some(Ended::Reply));
}

// ---- What a blocked handler costs ----

/// Node one owns the actor, a handler holds its thread, and a disk error unloads the actor.
fn blocked_behind_a_storage_failure() -> (Cluster, u64) {
    let (mut c, _) = cluster(ExecTuning::default(), &[ONE, TWO]);
    send(&mut c, ONE, A, 1, &[Op::Write]);
    send(&mut c, ONE, A, 2, &[Op::Write]);
    advance_handler(&mut c, ONE, 2);
    let blocked = work_of(&c, ONE, 2);
    c.step(Step::Block(ONE, blocked)).unwrap();
    settle_until(&mut c, ONE, |c| !c.disk_jobs(ONE).is_empty());
    let capture = c.disk_jobs(ONE)[0];
    c.step(Step::FailDisk(ONE, capture)).unwrap();
    settle(&mut c, ONE);
    (c, blocked)
}

/// Review item 6, a limit of the design: after a storage failure the owner record and the live
/// lease stay, so other nodes route back here, and this node waits for the handler. No node
/// can serve the actor until the handler ends.
#[test]
fn a_blocked_handler_behind_a_storage_failure_keeps_every_node_from_the_actor() {
    let (mut c, blocked) = blocked_behind_a_storage_failure();
    assert_eq!(ended(&c, 1), Some(Ended::Unknown));
    assert_eq!(ended(&c, 2), Some(Ended::Unknown));
    assert_eq!(view(&c, ONE, A).stage, Stage::Waiting);
    // This node takes a message and cannot start it. It waits for room, then is refused.
    send(&mut c, ONE, A, 3, &[Op::Read]);
    settle(&mut c, ONE);
    assert_eq!(ended(&c, 3), None);
    pass(&mut c, ONE, 6_000);
    assert_eq!(ended(&c, 3), Some(Ended::Refused));
    // The other node is told to go to the owner, however long it keeps asking.
    let mut next = 4;
    for _ in 0..3 {
        pass(&mut c, ONE, 15_000);
        send(&mut c, TWO, A, next, &[Op::Read]);
        settle(&mut c, TWO);
        settle(&mut c, ONE);
        assert_eq!(ended(&c, next), Some(Ended::Refused));
        next += 1;
    }
    assert!(c.live(ONE));
    // The actor comes back as soon as the handler ends.
    c.step(Step::Unblock(ONE, blocked)).unwrap();
    settle(&mut c, ONE);
    send(&mut c, ONE, A, next, &[Op::Read]);
    settle(&mut c, ONE);
    assert_eq!(ended(&c, next), Some(Ended::Reply));
}

/// The other way out: the node dies, its lease runs out, and another node takes the actor.
#[test]
fn a_blocked_handler_behind_a_storage_failure_ends_with_its_node() {
    let (mut c, _) = blocked_behind_a_storage_failure();
    c.step(Step::Crash(ONE)).unwrap();
    pass(&mut c, TWO, 15_000);
    send(&mut c, TWO, A, 3, &[Op::Read]);
    settle(&mut c, TWO);
    assert_eq!(ended(&c, 3), Some(Ended::Reply));
}

// ---- Planned handoff ----

#[test]
fn shutdown_refuses_new_messages_and_hands_every_actor_off() {
    let (mut c, _) = cluster(ExecTuning::default(), &[ONE, TWO]);
    send(&mut c, ONE, A, 1, &[Op::Write]);
    settle(&mut c, ONE);
    c.step(Step::Shutdown(ONE)).unwrap();
    send(&mut c, ONE, A, 2, &[Op::Read]);
    assert_eq!(ended(&c, 2), Some(Ended::Refused));
    assert!(c.coverage.contains("a message refused at shutdown"));
    settle(&mut c, ONE);
    assert!(c.coverage.contains("handoff"));
    send(&mut c, TWO, A, 3, &[Op::Read]);
    settle(&mut c, TWO);
    assert_eq!(ended(&c, 3), Some(Ended::Reply));
    assert_eq!(c.audit.call(3).unwrap().reply(), Some(&[1][..]));
}

// ---- Orderings a review asked for ----

/// A capture reads a commit before the commit's result reaches the engine, so `Built`
/// comes before `Handled` for the same commit.
#[test]
fn built_before_handled_for_the_same_commit() {
    let (mut c, _) = up();
    send(&mut c, ONE, A, 1, &[Op::Write]);
    settle(&mut c, ONE);
    // A second write's commit lands while a capture is about to start.
    send(&mut c, ONE, A, 2, &[Op::Write]);
    send(&mut c, ONE, A, 3, &[Op::Write]);
    // Run message 2 through its commit, and start its capture.
    settle_until(&mut c, ONE, |c| {
        c.engine(ONE)
            .and_then(|e| e.execution().view(A))
            .is_some_and(|v| v.running == Some(3))
    });
    let w3 = work_of(&c, ONE, 3);
    c.step(Step::Poll(ONE, w3)).unwrap();
    c.step(Step::Report(ONE, w3)).unwrap();
    c.step(Step::Report(ONE, w3)).unwrap();
    // Message 3 has committed on disk, and the engine has not heard.
    c.step(Step::Work(ONE, w3)).unwrap();
    assert!(c.outstanding(ONE).reports.contains(&w3));
    // Every other step, including a capture that reads message 3's commit.
    for _ in 0..500 {
        let mut steps = c.io_steps();
        steps.extend(
            c.executor_steps(ONE)
                .into_iter()
                .filter(|s| !matches!(s, Step::Report(_, w) if *w == w3)),
        );
        let Some(step) = steps.into_iter().next() else {
            break;
        };
        c.step(step).unwrap();
    }
    assert_eq!(ended(&c, 3), None, "the reply still needs its Handled");
    settle(&mut c, ONE);
    assert_eq!(ended(&c, 3), Some(Ended::Reply));
    assert_eq!(c.audit.call(3).unwrap().reply(), Some(&[1, 2, 3][..]));
}

#[test]
fn a_commit_that_lands_after_a_fence_makes_no_second_reply() {
    let (mut c, _) = up();
    send(&mut c, ONE, A, 1, &[Op::Write]);
    advance_handler(&mut c, ONE, 1);
    let w = work_of(&c, ONE, 1);
    c.step(Step::Poll(ONE, w)).unwrap();
    c.step(Step::Report(ONE, w)).unwrap();
    c.step(Step::Report(ONE, w)).unwrap();
    // The commit waits to run, and the lease goes.
    assert!(c.outstanding(ONE).jobs.contains(&w));
    c.step(Step::Advance(11_000)).unwrap();
    c.step(Step::Timer(ONE)).unwrap();
    assert_eq!(ended(&c, 1), Some(Ended::Unknown));
    settle(&mut c, ONE);
    assert_eq!(ended(&c, 1), Some(Ended::Unknown));
    assert!(c.coverage.contains("a commit landed after a fence"));
    assert!(c.engine(ONE).unwrap().execution().view(A).is_none());
}
