//! Written schedules: the example timer, each failure F1 to F8, the two orders the plan rules
//! out, and the races it names. Each places a crash or a lost request at one exact step.
use temperd_dst::Cluster;
use temperd_dst::Step;
use temperd_dst::exec::{ExecTuning, HookMode, JobKind, Op};
use temperd_dst::timers_scenarios::{
    MINUTE_MS, drop_file_uploads, entry_puts, is_entry_io, is_file_io, is_library_job,
    is_owner_read, job_of, pass, send, set_timer, settle, settle_batching, settle_with, stage,
    start, start_with, two_scanners,
};
use temperd_dst::{Tuning, scenarios::tuning_for};
use temperd_execution::core::Stage;
use temperd_ownership::LEASE_MS;

const A: &str = "account-42";

fn cluster(nodes: &[u64]) -> Cluster {
    let mut c = Cluster::new();
    start(&mut c, nodes).unwrap();
    c
}
fn owned(c: &Cluster, actor: &str) -> Vec<String> {
    c.wake_entries()
        .into_iter()
        .filter(|k| k.contains(&format!("/{actor}/")))
        .collect()
}
fn rows(c: &Cluster, actor: &str) -> usize {
    c.restorable_timers(actor).map_or(0, |t| t.rows.len())
}
fn fired(c: &Cluster, actor: &str, setting: u64) -> bool {
    c.restorable_timers(actor)
        .is_some_and(|t| t.fired.contains(&setting))
}

/// The walk through section 2 of the plan: one timer from setting it to retiring its entry.
#[test]
fn the_example_timer_runs_from_start_to_end() {
    let mut c = cluster(&[1, 2]);
    let deadline = 10 * MINUTE_MS;
    send(
        &mut c,
        1,
        A,
        1,
        vec![set_timer("statement", deadline, 3, 11)],
    )
    .unwrap();
    settle(&mut c).unwrap();
    assert_eq!(
        c.audit.call(1).and_then(temperd_dst::Call::ended),
        Some(temperd_dst::Ended::Reply)
    );
    let entries = owned(&c, A);
    assert_eq!(entries, ["wake/1970-01-01/00/10/account-42/1-1"]);
    assert_eq!(rows(&c, A), 1);
    let image = c.restorable_timers(A).unwrap();
    assert_eq!(image.current.as_deref(), Some(entries[0].as_str()));

    // Five minutes later the actor unloads, and its entry stays.
    pass(&mut c, 6 * MINUTE_MS).unwrap();
    assert!(stage(&c, 1, A).is_none(), "the actor unloaded");
    assert_eq!(owned(&c, A), entries);

    // At the deadline a scan finds the entry and a node loads the actor.
    pass(&mut c, 5 * MINUTE_MS).unwrap();
    assert!(c.coverage.contains("a timer fired"));
    assert!(fired(&c, A, 11), "the firing is saved");
    assert_eq!(rows(&c, A), 0);
    assert!(owned(&c, A).is_empty(), "the entry was retired");
    assert_eq!(c.restorable_timers(A).unwrap().current, None);
}

#[test]
fn f1_a_crash_before_the_file_leaves_the_entry_to_wake_once_and_go() {
    let mut c = cluster(&[1, 2]);
    let deadline = 2 * MINUTE_MS;
    send(&mut c, 1, A, 1, vec![set_timer("t", deadline, 0, 11)]).unwrap();
    // The entry goes out and is stored. No file reaches the bucket.
    settle_with(&mut c, |c, s| !is_file_io(c, s)).unwrap();
    assert_eq!(owned(&c, A).len(), 1, "the entry is stored first");
    assert_eq!(rows(&c, A), 0, "no file holds the timer");
    drop_file_uploads(&mut c).unwrap();
    c.step(Step::Crash(1)).unwrap();
    c.step(Step::Boot(1)).unwrap();
    settle(&mut c).unwrap();
    pass(&mut c, 4 * MINUTE_MS).unwrap();
    assert!(!c.coverage.contains("a timer fired"));
    assert!(c.coverage.contains("a cleanup run started"));
    assert!(owned(&c, A).is_empty(), "the unused entry was retired");
}

#[test]
fn f1_a_crash_after_the_file_leaves_a_timer_that_still_fires() {
    let mut c = cluster(&[1, 2]);
    send(&mut c, 1, A, 9, vec![Op::Read]).unwrap();
    settle(&mut c).unwrap();
    send(&mut c, 1, A, 1, vec![set_timer("t", 2 * MINUTE_MS, 0, 11)]).unwrap();
    // Everything reaches the bucket, and the ownership check is held back.
    settle_with(&mut c, |c, s| !is_owner_read(c, s)).unwrap();
    assert_eq!(rows(&c, A), 1, "the file holds the timer");
    assert_eq!(c.audit.call(1).and_then(temperd_dst::Call::ended), None);
    c.step(Step::Crash(1)).unwrap();
    assert_eq!(owned(&c, A).len(), 1);
    pass(&mut c, 4 * MINUTE_MS).unwrap();
    assert!(fired(&c, A, 11));
    assert!(owned(&c, A).is_empty());
}

fn takeover(owner: u64, other: u64) {
    let mut c = cluster(&[1, 2]);
    send(
        &mut c,
        owner,
        A,
        1,
        vec![set_timer("t", 2 * MINUTE_MS, 0, 11)],
    )
    .unwrap();
    settle(&mut c).unwrap();
    assert_eq!(
        c.audit.call(1).and_then(temperd_dst::Call::ended),
        Some(temperd_dst::Ended::Reply)
    );
    c.step(Step::Crash(owner)).unwrap();
    pass(&mut c, 4 * MINUTE_MS + LEASE_MS).unwrap();
    assert!(fired(&c, A, 11), "node {other} fired it");
    assert!(owned(&c, A).is_empty());
}

#[test]
fn f2_another_node_fires_the_timer_of_a_node_that_died() {
    takeover(2, 1);
}

#[test]
fn f2_the_timer_fires_even_if_the_dead_node_was_the_scanner() {
    takeover(1, 2);
}

#[test]
fn f3_a_failed_firing_spends_a_retry_waits_and_fires_again() {
    let mut c = cluster(&[1]);
    let op = Op::SetTimer {
        name: "t".into(),
        deadline_ms: MINUTE_MS,
        retries: 1,
        setting: 11,
        fail: 1,
        then: vec![],
    };
    send(&mut c, 1, A, 1, vec![op]).unwrap();
    settle(&mut c).unwrap();
    pass(&mut c, MINUTE_MS).unwrap();
    assert!(c.coverage.contains("a retry run ran"));
    assert!(!fired(&c, A, 11), "it is waiting for its backoff");
    let row = c.restorable_timers(A).unwrap().rows.first().cloned();
    let row = row.expect("the row stays through its retry");
    assert_eq!((row.attempt, row.retries_left), (1, 0));
    pass(&mut c, 3_000).unwrap();
    assert!(fired(&c, A, 11));
    assert!(c.coverage.contains("a retry fired"));
    assert!(owned(&c, A).is_empty());
}

#[test]
fn f3_a_last_failure_gives_up_and_retires_the_entry() {
    let mut c = cluster(&[1]);
    let op = Op::SetTimer {
        name: "t".into(),
        deadline_ms: MINUTE_MS,
        retries: 0,
        setting: 11,
        fail: 1,
        then: vec![],
    };
    send(&mut c, 1, A, 1, vec![op]).unwrap();
    settle(&mut c).unwrap();
    pass(&mut c, MINUTE_MS + 3_000).unwrap();
    assert!(!fired(&c, A, 11));
    assert_eq!(rows(&c, A), 0, "the library gave up");
    assert!(owned(&c, A).is_empty());
}

#[test]
fn f3_a_failure_undoes_what_the_handler_wrote() {
    let mut c = cluster(&[1]);
    let op = Op::SetTimer {
        name: "t".into(),
        deadline_ms: MINUTE_MS,
        retries: 2,
        setting: 11,
        fail: 2,
        then: vec![],
    };
    send(&mut c, 1, A, 1, vec![op]).unwrap();
    settle(&mut c).unwrap();
    pass(&mut c, MINUTE_MS + 30_000).unwrap();
    let image = c.restorable_timers(A).unwrap();
    assert!(image.fired.contains(&11));
    assert!(image.undone.is_empty(), "the audit also checks this");
}

#[test]
fn f4_a_crash_during_a_firing_fires_it_again_and_spends_nothing() {
    let mut c = cluster(&[1, 2]);
    let op = Op::SetTimer {
        name: "t".into(),
        deadline_ms: MINUTE_MS,
        retries: 2,
        setting: 11,
        fail: 0,
        then: vec![Op::Await],
    };
    send(&mut c, 1, A, 1, vec![op]).unwrap();
    settle(&mut c).unwrap();
    // Time reaches the deadline, and the handler stops at its outside call.
    pass(&mut c, MINUTE_MS - 1_000).unwrap();
    c.step(Step::Advance(1_000)).unwrap();
    c.step(Step::Timer(1)).unwrap();
    settle_with(&mut c, |_, s| !matches!(s, Step::Wake(..))).unwrap();
    assert!(c.coverage.contains("a timer fired"));
    assert!(!fired(&c, A, 11));
    c.step(Step::Crash(1)).unwrap();
    let row = c.restorable_timers(A).unwrap().rows[0].clone();
    assert_eq!((row.attempt, row.retries_left), (0, 2));
    pass(&mut c, 2 * MINUTE_MS + LEASE_MS).unwrap();
    assert!(fired(&c, A, 11));
    assert!(c.coverage.contains("a firing repeated after a crash"));
}

#[test]
fn f5_after_the_whole_cluster_was_down_overdue_entries_come_first() {
    let mut c = cluster(&[1, 2]);
    send(&mut c, 1, A, 1, vec![set_timer("t", MINUTE_MS, 0, 11)]).unwrap();
    settle(&mut c).unwrap();
    c.step(Step::Crash(1)).unwrap();
    c.step(Step::Crash(2)).unwrap();
    c.step(Step::Advance(30 * MINUTE_MS)).unwrap();
    start(&mut c, &[3, 4]).unwrap();
    pass(&mut c, 3 * MINUTE_MS).unwrap();
    assert!(fired(&c, A, 11), "new nodes found it");
    assert!(owned(&c, A).is_empty());
}

#[test]
fn f6_an_actor_that_moves_keeps_its_entry_and_writes_nothing() {
    let mut c = cluster(&[1, 2]);
    send(&mut c, 1, A, 1, vec![set_timer("t", 30 * MINUTE_MS, 0, 11)]).unwrap();
    settle(&mut c).unwrap();
    let before = owned(&c, A);
    let written = c.entries_written();
    c.step(Step::Shutdown(1)).unwrap();
    settle(&mut c).unwrap();
    send(&mut c, 2, A, 2, vec![Op::Read]).unwrap();
    settle(&mut c).unwrap();
    assert_eq!(stage(&c, 2, A), Some(Stage::Ready));
    assert_eq!(owned(&c, A), before);
    assert_eq!(c.entries_written(), written, "the key names no node");
}

/// Ten thousand at once, as the plan asks: in order, and messages still get their turns.
#[test]
fn f7_ten_thousand_due_at_once_run_in_order_beside_messages() {
    let mut c = cluster(&[1]);
    let due = MINUTE_MS;
    for batch in 0..100_u64 {
        let ops = (0..100_u64)
            .map(|i| {
                let setting = batch * 100 + i + 1;
                set_timer(&format!("t{setting:05}"), due + setting % 7, 0, setting)
            })
            .collect();
        send(&mut c, 1, A, batch + 1, ops).unwrap();
        settle(&mut c).unwrap();
    }
    assert_eq!(rows(&c, A), 10_000);
    assert_eq!(owned(&c, A).len(), 1, "one entry for the earliest deadline");
    pass(&mut c, due - 1_000).unwrap();
    c.step(Step::Advance(1_010)).unwrap();
    // Messages arrive through the burst.
    for id in 1_000..1_020 {
        send(&mut c, 1, A, id, vec![Op::Write]).unwrap();
    }
    c.step(Step::Timer(1)).unwrap();
    settle_batching(&mut c).unwrap();
    assert_eq!(rows(&c, A), 0);
    assert_eq!(c.timers_fired(), 10_000);
    assert!(c.coverage.contains("a message and a timer took turns"));
    assert!(owned(&c, A).is_empty());
    for id in 1_000..1_020 {
        assert_eq!(
            c.audit.call(id).and_then(temperd_dst::Call::ended),
            Some(temperd_dst::Ended::Reply),
            "message {id}"
        );
    }
}

#[test]
fn f8_a_later_deadline_writes_nothing_then_wakes_early_and_moves() {
    let mut c = cluster(&[1]);
    send(&mut c, 1, A, 1, vec![set_timer("t", 2 * MINUTE_MS, 0, 11)]).unwrap();
    settle(&mut c).unwrap();
    let first = owned(&c, A);
    let written = c.entries_written();
    send(&mut c, 1, A, 2, vec![set_timer("t", 8 * MINUTE_MS, 0, 12)]).unwrap();
    settle(&mut c).unwrap();
    assert_eq!(c.entries_written(), written, "nothing is written yet");
    assert_eq!(owned(&c, A), first);
    pass(&mut c, 2 * MINUTE_MS + 1_000).unwrap();
    pass(&mut c, MINUTE_MS).unwrap();
    assert!(c.coverage.contains("a reconcile run started"));
    assert_eq!(c.entries_written(), written + 1, "one moved entry");
    let moved = owned(&c, A);
    assert_eq!(moved, ["wake/1970-01-01/00/08/account-42/1-2"]);
    pass(&mut c, 6 * MINUTE_MS).unwrap();
    assert!(fired(&c, A, 12));
    assert!(owned(&c, A).is_empty());
}

/// `ENTRY_WITH_FILE`, against the code: with the entry's PUT held back, no commit starts at all.
#[test]
fn the_commit_cannot_come_before_its_entry() {
    let mut c = cluster(&[1]);
    send(&mut c, 1, A, 1, vec![set_timer("t", MINUTE_MS, 0, 11)]).unwrap();
    settle_with(&mut c, |c, s| !is_entry_io(c, s)).unwrap();
    assert_eq!(entry_puts(&c, 1).len(), 1);
    assert!(job_of(&c, 1, JobKind::Commit).is_none(), "the commit waits");
    let core = c.engine(1).unwrap().execution();
    assert!(core.view(A).unwrap().holding_entry);
    assert_eq!(rows(&c, A), 0);
}

/// `DELETE_WHEN_SAVED`, against the code: a replaced owner saves a file and deletes nothing.
#[test]
fn a_replaced_owner_saves_its_file_and_deletes_no_entry() {
    // A live lease does not stop this claim, so node 1 runs on and does not know.
    let mut c = Cluster::new();
    c.step(Step::Configure(Tuning {
        peers_look_dead: true,
        ..tuning_for(1)
    }))
    .unwrap();
    start(&mut c, &[1, 2]).unwrap();
    send(&mut c, 1, A, 1, vec![set_timer("t", 500, 0, 11)]).unwrap();
    settle(&mut c).unwrap();
    let entries = owned(&c, A);
    assert_eq!(entries.len(), 1);
    send(&mut c, 2, A, 2, vec![Op::Read]).unwrap();
    settle(&mut c).unwrap();
    assert_eq!(stage(&c, 2, A), Some(Stage::Ready));
    // Node 1 fires the timer from its own copy, and its file reaches the bucket.
    c.step(Step::Advance(1_000)).unwrap();
    c.step(Step::Timer(1)).unwrap();
    settle(&mut c).unwrap();
    assert!(c.coverage.contains("a timer fired"));
    assert_eq!(
        owned(&c, A),
        entries,
        "its check failed, so the entry stays"
    );
    assert_eq!(rows(&c, A), 1, "the new owner's state still has the timer");
}

/// The scan's answer lands while a run holds its entry. The entry must survive.
#[test]
fn a_wake_while_a_run_holds_its_entry_leaves_the_entry() {
    let mut c = cluster(&[1]);
    send(&mut c, 1, A, 1, vec![set_timer("t", 1, 0, 11)]).unwrap();
    settle_with(&mut c, |c, s| !is_entry_io(c, s)).unwrap();
    let put = entry_puts(&c, 1)[0];
    c.step(Step::Apply(put)).unwrap();
    assert_eq!(
        owned(&c, A).len(),
        1,
        "the bucket has it, and the run has not heard"
    );
    c.step(Step::Advance(1)).unwrap();
    c.step(Step::Scan(1)).unwrap();
    settle_with(&mut c, |_, s| !matches!(s, Step::Deliver(id) if *id == put)).unwrap();
    assert!(c.coverage.contains("a commit waited for its entry"));
    settle(&mut c).unwrap();
    assert!(c.coverage.contains("a cleanup run started"));
    // The timer may fire and retire it. Until then the entry stays with what names it.
    pass(&mut c, 2_000).unwrap();
    assert!(fired(&c, A, 11));
}

#[test]
fn a_crash_between_a_rollback_and_its_retry_keeps_the_attempt() {
    let mut c = cluster(&[1, 2]);
    let op = Op::SetTimer {
        name: "t".into(),
        deadline_ms: MINUTE_MS,
        retries: 1,
        setting: 11,
        fail: 1,
        then: vec![],
    };
    send(&mut c, 1, A, 1, vec![op]).unwrap();
    settle(&mut c).unwrap();
    pass(&mut c, MINUTE_MS - 1_000).unwrap();
    c.step(Step::Advance(1_000)).unwrap();
    c.step(Step::Timer(1)).unwrap();
    settle_with(&mut c, |c, s| !is_library_job(c, s)).unwrap();
    assert!(
        job_of(&c, 1, JobKind::Library).is_some(),
        "its retry run is out"
    );
    c.step(Step::Crash(1)).unwrap();
    let row = c.restorable_timers(A).unwrap().rows[0].clone();
    assert_eq!(
        (row.attempt, row.retries_left),
        (0, 1),
        "a crash spends nothing"
    );
    pass(&mut c, 3 * MINUTE_MS + LEASE_MS).unwrap();
    assert!(fired(&c, A, 11));
}

#[test]
fn a_rollback_deletes_the_entry_it_took_and_a_late_put_leaves_an_orphan_that_goes() {
    let mut c = cluster(&[1]);
    send(
        &mut c,
        1,
        A,
        1,
        vec![set_timer("t", MINUTE_MS, 0, 11), Op::Await, Op::Error],
    )
    .unwrap();
    settle(&mut c).unwrap();
    assert!(owned(&c, A).is_empty(), "an error never reaches a plan");
    // A deadline's rollback after the plan, with the PUT out, leaves one.
    send(&mut c, 1, A, 2, vec![set_timer("t", MINUTE_MS, 0, 12)]).unwrap();
    settle_with(&mut c, |c, s| !is_entry_io(c, s)).unwrap();
    let put = entry_puts(&c, 1)[0];
    // The entry's limit runs out with the PUT still in the network.
    c.step(Step::Timeout(put)).unwrap();
    for _ in 0..200 {
        c.step(Step::Advance(250)).unwrap();
        c.step(Step::Timer(1)).unwrap();
        settle_with(&mut c, |c, s| !is_entry_io(c, s)).unwrap();
        for id in entry_puts(&c, 1) {
            if id != put {
                c.step(Step::Drop(id)).unwrap();
            }
        }
        settle_with(&mut c, |c, s| !is_entry_io(c, s)).unwrap();
        if c.audit.call(2).and_then(temperd_dst::Call::ended).is_some() {
            break;
        }
    }
    assert_eq!(
        c.audit.call(2).and_then(temperd_dst::Call::ended),
        Some(temperd_dst::Ended::HandlerError),
        "the caller sees an error"
    );
    assert_eq!(rows(&c, A), 0);
    assert!(c.coverage.contains("a rollback deleted the entry it took"));
    // The first send lands after all. Nothing names it, so a wake retires it.
    c.step(Step::Apply(put)).unwrap();
    assert_eq!(owned(&c, A).len(), 1);
    settle(&mut c).unwrap();
    pass(&mut c, 3 * MINUTE_MS).unwrap();
    assert!(c.coverage.contains("a cleanup run started"));
    assert!(owned(&c, A).is_empty());
}

#[test]
fn a_timer_handler_that_sets_its_own_name_keeps_the_new_row() {
    let mut c = cluster(&[1]);
    let op = Op::SetTimer {
        name: "t".into(),
        deadline_ms: MINUTE_MS,
        retries: 0,
        setting: 11,
        fail: 0,
        then: vec![set_timer("t", 5 * MINUTE_MS, 0, 12)],
    };
    send(&mut c, 1, A, 1, vec![op]).unwrap();
    settle(&mut c).unwrap();
    pass(&mut c, 2 * MINUTE_MS).unwrap();
    let image = c.restorable_timers(A).unwrap();
    assert!(image.fired.contains(&11));
    assert_eq!(image.rows.len(), 1, "the new row stays");
    pass(&mut c, 4 * MINUTE_MS).unwrap();
    assert!(fired(&c, A, 12));
    assert!(owned(&c, A).is_empty());
}

#[test]
fn cancelling_the_last_timer_clears_and_retires_the_entry() {
    let mut c = cluster(&[1]);
    send(&mut c, 1, A, 1, vec![set_timer("t", 5 * MINUTE_MS, 0, 11)]).unwrap();
    settle(&mut c).unwrap();
    assert_eq!(owned(&c, A).len(), 1);
    send(&mut c, 1, A, 2, vec![Op::CancelTimer { name: "t".into() }]).unwrap();
    settle(&mut c).unwrap();
    assert!(owned(&c, A).is_empty());
    assert_eq!(c.restorable_timers(A).unwrap().current, None);
}

#[test]
fn a_rolled_back_set_leaves_nothing_saved() {
    let mut c = cluster(&[1]);
    send(
        &mut c,
        1,
        A,
        1,
        vec![set_timer("t", MINUTE_MS, 0, 11), Op::Error],
    )
    .unwrap();
    settle(&mut c).unwrap();
    pass(&mut c, 2 * MINUTE_MS).unwrap();
    assert!(!c.coverage.contains("a timer fired"));
    assert!(owned(&c, A).is_empty());
}

/// A file upload is held back in the first F1 test, so the commit stays only on the node.
#[test]
fn the_helpers_see_a_file_upload() {
    let mut c = cluster(&[1]);
    send(&mut c, 1, A, 1, vec![Op::Write]).unwrap();
    let mut seen = false;
    for _ in 0..200 {
        let steps = c.io_steps();
        seen |= steps.iter().any(|s| is_file_io(&c, s));
        let _ = steps.iter().any(|s| is_owner_read(&c, s));
        let mut all = steps;
        all.extend(c.executor_steps(1));
        let Some(step) = all.into_iter().next() else {
            break;
        };
        c.step(step).unwrap();
    }
    assert!(seen);
}

/// A scanner that cannot reach its record and a node whose clock runs ahead both believe they
/// are the elected scanner for a while. Both send wakes, and that does no harm.
#[test]
fn two_scanners_at_once_send_duplicate_wakes_and_do_no_harm() {
    let mut c = cluster(&[1, 2]);
    send(&mut c, 1, A, 1, vec![set_timer("t", 2 * MINUTE_MS, 0, 11)]).unwrap();
    settle(&mut c).unwrap();
    two_scanners(&mut c).unwrap();
    assert!(c.coverage.contains("two scanners at once"));
    pass(&mut c, 4 * MINUTE_MS).unwrap();
    assert!(fired(&c, A, 11));
    assert!(owned(&c, A).is_empty());
}

/// More entries than one listing page holds, more than one scan may wake, and all of them fire.
#[test]
fn a_burst_of_actors_is_woken_over_several_scans() {
    let mut c = Cluster::new();
    start_with(
        &mut c,
        &[1],
        ExecTuning {
            wake_limit: Some(2),
            idle_ms: 5_000,
            ..ExecTuning::default()
        },
    )
    .unwrap();
    for i in 0..7_u64 {
        let actor = format!("burst-{i}");
        send(
            &mut c,
            1,
            &actor,
            i + 1,
            vec![set_timer("t", 3 * MINUTE_MS, 0, i + 100)],
        )
        .unwrap();
        settle(&mut c).unwrap();
    }
    pass(&mut c, 20_000).unwrap();
    assert_eq!(c.wake_entries().len(), 7);
    pass(&mut c, 3 * MINUTE_MS).unwrap();
    let after_one: u64 = c.timers_fired();
    assert!(after_one < 7, "a scan wakes at most 2: {after_one}");
    assert!(c.coverage.contains("a listing longer than one page"));
    pass(&mut c, 3 * MINUTE_MS).unwrap();
    assert_eq!(c.timers_fired(), 7);
    assert!(c.wake_entries().is_empty());
}

/// A full node refuses a wake. The entry stays, and a later scan tries again.
#[test]
fn a_refused_wake_is_tried_again_by_a_later_scan() {
    let mut c = Cluster::new();
    start_with(
        &mut c,
        &[1],
        ExecTuning {
            loaded_limit: 1,
            room_waiters: 0,
            ..ExecTuning::default()
        },
    )
    .unwrap();
    send(&mut c, 1, "busy", 1, vec![Op::Read]).unwrap();
    settle(&mut c).unwrap();
    // Set on a node with room, so that the wake finds a full one.
    c.step(Step::Crash(1)).unwrap();
    start_with(
        &mut c,
        &[2],
        ExecTuning {
            idle_ms: 300_000,
            ..ExecTuning::default()
        },
    )
    .unwrap();
    send(&mut c, 2, A, 2, vec![set_timer("t", 2 * MINUTE_MS, 0, 11)]).unwrap();
    settle(&mut c).unwrap();
    c.step(Step::Crash(2)).unwrap();
    start_with(
        &mut c,
        &[3],
        ExecTuning {
            loaded_limit: 1,
            room_waiters: 0,
            idle_ms: 300_000,
            ..ExecTuning::default()
        },
    )
    .unwrap();
    pass(&mut c, LEASE_MS + 1_000).unwrap();
    send(&mut c, 3, "busy", 3, vec![Op::Read]).unwrap();
    settle(&mut c).unwrap();
    pass(&mut c, 3 * MINUTE_MS).unwrap();
    assert!(c.coverage.contains("a wake was refused"));
    assert!(!fired(&c, A, 11), "no room yet");
    // The full node's other actor goes idle, and a later scan's wake gets room.
    pass(&mut c, 10 * MINUTE_MS).unwrap();
    assert!(fired(&c, A, 11));
}

/// A poison actor's hook always fails, so its timer stays and its entry keeps waking it. The
/// plan asks what that costs: one load each time the wake's backoff ends, doubling to 10 min.
#[test]
fn a_poison_actor_reloads_only_as_often_as_its_backoff_allows() {
    let mut c = Cluster::new();
    start_with(
        &mut c,
        &[1],
        ExecTuning {
            idle_ms: 5_000,
            ..ExecTuning::default()
        },
    )
    .unwrap();
    send(
        &mut c,
        1,
        "poison",
        1,
        vec![
            set_timer("t", 2 * MINUTE_MS, 0, 11),
            Op::SetHook(HookMode::Fail),
        ],
    )
    .unwrap();
    settle(&mut c).unwrap();
    let before = wakes(&c);
    pass(&mut c, 60 * MINUTE_MS).unwrap();
    let in_an_hour = wakes(&c) - before;
    println!("a poison actor took {in_an_hour} wakes in an hour");
    assert!(!fired(&c, "poison", 11));
    assert_eq!(c.wake_entries().len(), 1, "its entry stays");
    // 60 s doubling to 600 s from the 2nd minute: 1, 2, 4, 8, 16, 26, 36, 46 and 56 min on.
    assert!(
        (2..=12).contains(&in_an_hour),
        "{in_an_hour} wakes in an hour"
    );
}

/// An actor's run fails at its database's size cap, and while the actor waits its timer comes due. The look at the
/// timers that ends that wait is also the one in which the node finds its lease gone and stops. The stop reaches the
/// core before the core's own look, so the slot the wait gave the timer starts no run on a node that has stopped: the
/// harness fails any step that starts a run after its node's `Stopped` (t-v2-at-cap-start-after-stop).
#[test]
fn a_cap_wait_that_ends_in_the_look_that_stops_the_node_starts_no_run() {
    // The cap holds for the nodes booted after it is set.
    let mut c = Cluster::new();
    c.cap_actor_databases(64 * 4096);
    start(&mut c, &[1]).unwrap();
    send(&mut c, 1, A, 1, vec![set_timer("t", MINUTE_MS, 2, 11)]).unwrap();
    settle(&mut c).unwrap();
    pass(&mut c, MINUTE_MS - 1_000).unwrap();
    // Half a megabyte in one handler is past the cap, so the run rolls back and the actor waits 2 s.
    send(&mut c, 1, A, 2, vec![Op::Spill]).unwrap();
    settle(&mut c).unwrap();
    assert!(c.coverage.contains("an actor waited at its size cap"));
    // Its timer comes due inside the wait, and waits for it.
    c.step(Step::Advance(1_000)).unwrap();
    c.step(Step::Timer(1)).unwrap();
    settle(&mut c).unwrap();
    let view = c.engine(1).and_then(|e| e.execution().view(A)).unwrap();
    assert_eq!(view.stage, Stage::Ready);
    assert!(view.timer_due, "its timer is due");
    assert!(!view.run_open, "the wait holds it back");
    // No look at the timers until both the wait and the lease have run out.
    c.step(Step::Advance(LEASE_MS + 1)).unwrap();
    let looked = c.step(Step::Timer(1));
    assert!(looked.is_ok(), "{looked:?}");
    assert!(c.coverage.contains("lease expiry stopped a node"));
}

fn wakes(c: &Cluster) -> usize {
    c.trace
        .iter()
        .filter(|s| matches!(s, Step::DeliverWake { .. }))
        .count()
}
