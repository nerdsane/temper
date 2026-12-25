//! The storage core alone: events in, effects out, no database and no bucket.
use temperd_ownership::store::{Condition, Operation, Response};
use temperd_ownership::{Activation, Now, Process, REQUEST_MS, Request, RequestId};
use temperd_storage::Config;
use temperd_storage::core::{Built, Effect, Event, Storage};
use temperd_storage::names::{Name, Plan, object_key};

const A: &str = "account-42";
const AT: Now = at(1_000);

const fn at(ms: u64) -> Now {
    Now {
        wall_ms: ms,
        mono_ms: ms,
    }
}
fn activation(epoch: u64) -> Activation {
    Activation {
        actor: A.into(),
        holder: Process { node: 1, boot: 1 },
        epoch,
    }
}
fn core() -> Storage {
    Storage::new(Process { node: 1, boot: 1 }, Config::default())
}
fn file(txid: u64, snapshot: bool, seq: u64) -> Built {
    Built {
        txid,
        snapshot,
        seq,
        bytes: format!("file {txid}").into_bytes(),
        checksum: format!("sum {txid}"),
    }
}
fn only_send(effects: &[Effect]) -> (RequestId, Operation) {
    match effects {
        [Effect::Send(Request { id, operation })] => (*id, operation.clone()),
        other => panic!("expected one request: {other:?}"),
    }
}
fn stored() -> Response {
    Response::Stored { etag: "x".into() }
}
fn listed(keys: &[String], next: Option<&str>) -> Response {
    Response::Listed {
        keys: keys.to_vec(),
        next: next.map(String::from),
    }
}
fn found(bytes: &[u8]) -> Response {
    Response::Found {
        etag: "x".into(),
        bytes: bytes.to_vec(),
    }
}
/// A new actor at this epoch: active, with TXID 1 being uploaded. Returns the PUT's ID.
fn active(s: &mut Storage, a: &Activation) -> RequestId {
    let (id, _) = only_send(&s.step(AT, Event::Activate(a.clone())));
    let mut installed = s.step(AT, Event::Completed(id, listed(&[], None)));
    if a.epoch > 1 {
        // The epoch before stored nothing, so every epoch is listed.
        let (whole, _) = only_send(&installed);
        installed = s.step(AT, Event::Completed(whole, listed(&[], None)));
    }
    assert_eq!(
        installed,
        [Effect::Install {
            activation: a.clone(),
            plan: None,
            objects: vec![],
        }]
    );
    let effects = s.step(
        AT,
        Event::Installed {
            activation: a.clone(),
            file: file(1, true, 0),
        },
    );
    let [
        Effect::Restored { txid: 1, .. },
        Effect::Send(Request { id, .. }),
    ] = effects.as_slice()
    else {
        panic!("{effects:?}");
    };
    *id
}
/// As `active`, with TXID 1 confirmed.
fn settled(s: &mut Storage, a: &Activation) {
    let id = active(s, a);
    let effects = s.step(AT, Event::Completed(id, stored()));
    assert_eq!(
        effects,
        [Effect::Durable {
            activation: a.clone(),
            txid: 1,
            seq: 0,
        }]
    );
}

fn sends(effects: &[Effect]) -> Vec<(RequestId, Operation)> {
    effects
        .iter()
        .map(|e| match e {
            Effect::Send(Request { id, operation }) => (*id, operation.clone()),
            other => panic!("expected only requests: {other:?}"),
        })
        .collect()
}

#[test]
fn a_restore_lists_every_page_of_the_epoch_before_then_gets_the_chosen_objects_together() {
    let mut s = core();
    let a = activation(3);
    let name = |epoch, txid, snapshot| Name {
        epoch,
        txid,
        snapshot,
    };
    let key = |n| object_key(A, n);
    let (first, op) = only_send(&s.step(AT, Event::Activate(a.clone())));
    assert_eq!(op, Operation::list("actors/account-42/e2/", None));

    let page = [key(name(2, 1, true))];
    let (second, op) = only_send(&s.step(AT, Event::Completed(first, listed(&page, Some("t")))));
    assert_eq!(
        op,
        Operation::list("actors/account-42/e2/", Some("t".into()))
    );

    let page = [
        key(name(2, 2, false)),
        key(name(2, 3, true)),
        key(name(2, 4, false)),
    ];
    let gets = sends(&s.step(AT, Event::Completed(second, listed(&page, None))));
    let ops: Vec<_> = gets.iter().map(|(_, op)| op.clone()).collect();
    assert_eq!(
        ops,
        [
            Operation::get(key(name(2, 3, true))),
            Operation::get(key(name(2, 4, false))),
        ],
        "both objects are asked for at once"
    );
    let [(get3, _), (get4, _)] = gets[..] else {
        unreachable!()
    };
    assert_eq!(s.step(AT, Event::Completed(get4, found(b"four"))), []);
    assert!(!s.may_handle(&a), "no handler before the database is ready");

    assert_eq!(
        s.step(AT, Event::Completed(get3, found(b"three"))),
        [Effect::Install {
            activation: a.clone(),
            plan: Some(Plan {
                epoch: 2,
                objects: vec![name(2, 3, true), name(2, 4, false)],
            }),
            objects: vec![b"three".to_vec(), b"four".to_vec()],
        }],
        "objects install in plan order whatever order they came back in"
    );
}

#[test]
fn a_restore_whose_epoch_before_stored_nothing_lists_every_epoch() {
    let mut s = core();
    let a = activation(3);
    let snapshot = object_key(
        A,
        Name {
            epoch: 1,
            txid: 1,
            snapshot: true,
        },
    );
    let (narrow, op) = only_send(&s.step(AT, Event::Activate(a.clone())));
    assert_eq!(op, Operation::list("actors/account-42/e2/", None));
    let (whole, op) = only_send(&s.step(AT, Event::Completed(narrow, listed(&[], None))));
    assert_eq!(op, Operation::list("actors/account-42/e", None));
    let (get, op) = only_send(&s.step(
        AT,
        Event::Completed(whole, listed(std::slice::from_ref(&snapshot), None)),
    ));
    assert_eq!(op, Operation::get(snapshot));
    assert!(matches!(
        s.step(AT, Event::Completed(get, found(b"one"))).as_slice(),
        [Effect::Install { plan: Some(_), .. }]
    ));
}

#[test]
fn a_listed_object_that_has_gone_fails_the_activation() {
    let mut s = core();
    let a = activation(2);
    let (list, _) = only_send(&s.step(AT, Event::Activate(a.clone())));
    let key = object_key(
        A,
        Name {
            epoch: 1,
            txid: 1,
            snapshot: true,
        },
    );
    let (get, _) = only_send(&s.step(AT, Event::Completed(list, listed(&[key], None))));
    let effects = s.step(AT, Event::Completed(get, Response::Missing));
    assert!(
        matches!(effects.as_slice(), [Effect::Failed { .. }]),
        "{effects:?}"
    );
}

#[test]
fn an_object_with_an_unknown_name_fails_the_activation() {
    let mut s = core();
    let a = activation(2);
    let (list, _) = only_send(&s.step(AT, Event::Activate(a)));
    let effects = s.step(
        AT,
        Event::Completed(list, listed(&["actors/account-42/e1/x".into()], None)),
    );
    assert!(
        matches!(effects.as_slice(), [Effect::Failed { .. }]),
        "{effects:?}"
    );
}

#[test]
fn uploads_go_one_at_a_time_in_order_and_durable_waits_for_the_bucket() {
    let mut s = core();
    let a = activation(1);
    let first = active(&mut s, &a);
    assert!(
        s.status(A).durable_seq == 0 && s.status(A).durable_txid == 0,
        "nothing durable before TXID 1 is stored"
    );
    let built = |txid, seq| Event::Built {
        activation: a.clone(),
        file: file(txid, false, seq),
    };
    assert_eq!(s.step(AT, built(2, 1)), [], "TXID 1 is still in flight");
    assert_eq!(s.step(AT, built(3, 2)), []);

    let effects = s.step(AT, Event::Completed(first, stored()));
    let [
        Effect::Durable { txid: 1, .. },
        Effect::Send(Request { id, operation }),
    ] = effects.as_slice()
    else {
        panic!("{effects:?}");
    };
    let Operation::Put {
        key,
        condition,
        bytes,
        checksum,
    } = operation
    else {
        panic!("{operation:?}");
    };
    assert_eq!(key, "actors/account-42/e1/2");
    assert_eq!(*condition, Condition::Absent);
    assert_eq!(bytes, b"file 2");
    assert_eq!(checksum.as_deref(), Some("sum 2"));

    let effects = s.step(AT, Event::Completed(*id, stored()));
    let [Effect::Durable { txid: 2, .. }, Effect::Send(_)] = effects.as_slice() else {
        panic!("{effects:?}");
    };
}

#[test]
fn a_conflict_reads_back_and_identical_bytes_count_as_stored() {
    let mut s = core();
    let a = activation(1);
    let put = active(&mut s, &a);
    let (get, op) = only_send(&s.step(AT, Event::Completed(put, Response::Conflict)));
    assert_eq!(op, Operation::get("actors/account-42/e1/1.snapshot"));
    let effects = s.step(AT, Event::Completed(get, found(b"file 1")));
    assert!(
        matches!(effects.as_slice(), [Effect::Durable { txid: 1, .. }]),
        "{effects:?}"
    );
}

#[test]
fn a_409_reads_back_as_a_conflict_does() {
    let mut s = core();
    let a = activation(1);
    let put = active(&mut s, &a);
    let (get, op) = only_send(&s.step(AT, Event::Completed(put, Response::Contended)));
    assert_eq!(op, Operation::get("actors/account-42/e1/1.snapshot"));
    let effects = s.step(AT, Event::Completed(get, found(b"file 1")));
    assert!(
        matches!(effects.as_slice(), [Effect::Durable { txid: 1, .. }]),
        "{effects:?}"
    );
}

#[test]
fn a_conflict_with_different_bytes_fails_the_activation() {
    let mut s = core();
    let a = activation(1);
    let put = active(&mut s, &a);
    let (get, _) = only_send(&s.step(AT, Event::Completed(put, Response::Conflict)));
    let effects = s.step(AT, Event::Completed(get, found(b"other")));
    assert!(
        matches!(effects.as_slice(), [Effect::Failed { .. }]),
        "{effects:?}"
    );
}

#[test]
fn a_failed_upload_retries_the_same_bytes_with_growing_backoff_up_to_the_limit() {
    let mut s = core();
    let a = activation(1);
    let mut put = active(&mut s, &a);
    let mut now = 1_000;
    let mut delays = vec![];
    for _ in 0..8 {
        let effects = s.step(
            at(now),
            Event::Completed(put, Response::Failed("no".into())),
        );
        assert_eq!(effects, []);
        let delay = s.next_wakeup_ms(at(now)).expect("a retry is scheduled");
        delays.push(delay);
        assert_eq!(
            s.step(at(now + delay - 1), Event::Timer),
            [],
            "too early by 1 ms"
        );
        now += delay;
        let (id, op) = only_send(&s.step(at(now), Event::Timer));
        let Operation::Put { bytes, .. } = op else {
            panic!("{op:?}");
        };
        assert_eq!(bytes, b"file 1");
        put = id;
    }
    assert_eq!(delays, [100, 200, 400, 800, 1600, 3200, 5000, 5000]);
    let effects = s.step(at(now), Event::Completed(put, stored()));
    assert!(matches!(effects.as_slice(), [Effect::Durable { .. }]));
    assert_eq!(s.next_wakeup_ms(at(now)), None);
}

#[test]
fn a_request_with_no_answer_times_out_and_its_late_answer_is_ignored() {
    let mut s = core();
    let a = activation(1);
    let first = active(&mut s, &a);
    assert_eq!(s.next_wakeup_ms(AT), Some(REQUEST_MS));
    let later = at(AT.mono_ms + REQUEST_MS);
    assert_eq!(s.step(later, Event::Timer), [], "now backing off");
    assert_eq!(s.step(later, Event::Completed(first, stored())), []);
    assert_eq!(s.status(A).durable_txid, 0, "that attempt was given up on");
    let retry = at(later.mono_ms + 100);
    let (second, _) = only_send(&s.step(retry, Event::Timer));
    assert_ne!(second, first);
}

/// A fixed limit would retry a large file forever, with its replies held behind it.
#[test]
fn a_large_upload_gets_time_to_move_its_bytes() {
    let mut s = core();
    let a = activation(1);
    active(&mut s, &a);
    settled(&mut s, &a);
    let mut large = file(2, false, 1);
    large.bytes = vec![0; 32 << 20];
    only_send(&s.step(
        AT,
        Event::Built {
            activation: a,
            file: large,
        },
    ));
    let allowed = s.next_wakeup_ms(AT).unwrap();
    assert_eq!(allowed, REQUEST_MS + 8_192);
    assert!(s.step(at(AT.mono_ms + REQUEST_MS), Event::Timer).is_empty());
}

#[test]
fn a_reply_stays_unbound_until_a_file_covers_its_commit() {
    let mut s = core();
    let a = activation(1);
    settled(&mut s, &a);
    let handled = |reply, seq| Event::Handled {
        activation: a.clone(),
        reply,
        seq,
    };
    assert_eq!(s.step(AT, handled(7, 1)), []);
    assert!(!s.may_close(&a), "a reply has no file yet");
    assert_eq!(s.step(AT, handled(8, 2)), []);
    let effects = s.step(
        AT,
        Event::Built {
            activation: a.clone(),
            file: file(2, false, 1),
        },
    );
    assert!(
        matches!(
            effects.as_slice(),
            [
                Effect::Bound {
                    reply: 7,
                    txid: 2,
                    ..
                },
                Effect::Send(_),
            ]
        ),
        "reply 8's commit is not in this file: {effects:?}"
    );
}

#[test]
fn a_read_binds_at_once_to_a_file_that_already_holds_what_it_saw() {
    let mut s = core();
    let a = activation(1);
    settled(&mut s, &a);
    assert_eq!(
        s.step(
            AT,
            Event::Handled {
                activation: a.clone(),
                reply: 9,
                seq: 0,
            }
        ),
        [Effect::Bound {
            activation: a,
            reply: 9,
            txid: 1,
        }],
        "TXID 1 is confirmed and still counted as covering seq 0"
    );
}

#[test]
fn capture_waits_while_a_file_is_waiting_so_commits_batch() {
    let mut s = core();
    let a = activation(1);
    let put = active(&mut s, &a);
    let handled = Event::Handled {
        activation: a.clone(),
        reply: 1,
        seq: 1,
    };
    s.step(AT, handled);
    assert!(!s.wants_capture(A), "TXID 1 is still uploading");
    s.step(AT, Event::Completed(put, stored()));
    assert!(s.wants_capture(A));
    s.step(
        AT,
        Event::Built {
            activation: a,
            file: file(2, false, 1),
        },
    );
    assert!(!s.wants_capture(A), "nothing is left to capture");
}

#[test]
fn a_snapshot_is_due_after_enough_files_or_bytes_and_it_resets_both() {
    let config = Config {
        snapshot_files: 2,
        snapshot_bytes: 100,
        ..Config::default()
    };
    let mut s = Storage::new(Process { node: 1, boot: 1 }, config);
    let a = activation(1);
    settled(&mut s, &a);
    let build = |s: &mut Storage, txid, snapshot, len: usize| {
        s.step(
            AT,
            Event::Built {
                activation: a.clone(),
                file: Built {
                    txid,
                    snapshot,
                    seq: txid,
                    bytes: vec![0; len],
                    checksum: String::new(),
                },
            },
        );
    };
    assert_eq!(s.next_file(&a, false), Some((2, false)));
    assert_eq!(s.next_file(&a, true), Some((2, true)));
    build(&mut s, 2, false, 1);
    assert_eq!(s.next_file(&a, false), Some((3, false)));
    build(&mut s, 3, false, 1);
    assert_eq!(s.next_file(&a, false), Some((4, true)), "two files");
    build(&mut s, 4, true, 1);
    assert_eq!(s.next_file(&a, false), Some((5, false)));
    build(&mut s, 5, false, 100);
    assert_eq!(s.next_file(&a, false), Some((6, true)), "100 bytes");
}

#[test]
fn reuse_needs_a_marker_exactly_one_epoch_behind() {
    let mut s = core();
    let a = activation(1);
    settled(&mut s, &a);
    s.step(AT, Event::Evicted(a));
    let next = activation(2);
    assert_eq!(
        s.step(AT, Event::Activate(next.clone())),
        [Effect::Reuse(next.clone())]
    );

    settled_after_reuse(&mut s, &next);
    s.step(AT, Event::Evicted(next));
    let skipped = activation(4);
    let (_, op) = only_send(&s.step(AT, Event::Activate(skipped)));
    assert!(
        matches!(op, Operation::List { .. }),
        "another node claimed epoch 3, so the disk is out of date"
    );
}

fn settled_after_reuse(s: &mut Storage, a: &Activation) {
    s.step(
        AT,
        Event::Installed {
            activation: a.clone(),
            file: file(1, true, 0),
        },
    );
}

#[test]
fn stopping_clears_the_reuse_marker() {
    let mut s = core();
    let a = activation(1);
    settled(&mut s, &a);
    s.step(AT, Event::Evicted(a));
    s.step(AT, Event::Stopped);
    let (_, op) = only_send(&s.step(AT, Event::Activate(activation(2))));
    assert!(matches!(op, Operation::List { .. }));
}

#[test]
fn a_marker_is_used_once() {
    let mut s = core();
    let a = activation(1);
    settled(&mut s, &a);
    s.step(AT, Event::Evicted(a));
    s.step(AT, Event::Activate(activation(2)));
    s.step(AT, Event::Discard(A.into()));
    let (_, op) = only_send(&s.step(AT, Event::Activate(activation(2))));
    assert!(matches!(op, Operation::List { .. }));
}

#[test]
fn closing_stops_handlers_and_reports_when_the_final_snapshot_is_stored() {
    let mut s = core();
    let a = activation(1);
    settled(&mut s, &a);
    let effects = s.step(
        AT,
        Event::Built {
            activation: a.clone(),
            file: file(2, false, 1),
        },
    );
    let (put, _) = only_send(&effects);
    s.step(AT, Event::Completed(put, stored()));
    assert!(s.may_close(&a));
    assert_eq!(s.step(AT, Event::Closing(a.clone())), []);
    assert!(!s.may_handle(&a));
    assert!(!s.may_finish_closing(&a));
    let effects = s.step(
        AT,
        Event::Built {
            activation: a.clone(),
            file: file(3, true, 1),
        },
    );
    let (put, op) = only_send(&effects);
    assert_eq!(op.key(), "actors/account-42/e1/3.snapshot");
    assert_eq!(
        s.step(AT, Event::Completed(put, stored())),
        [
            Effect::Durable {
                activation: a.clone(),
                txid: 3,
                seq: 1,
            },
            Effect::FinalStored(a.clone()),
        ]
    );
    assert!(s.may_finish_closing(&a));
}

#[test]
fn closing_on_a_stored_snapshot_of_every_commit_stores_no_other() {
    let mut s = core();
    let a = activation(1);
    settled(&mut s, &a);
    assert_eq!(
        s.step(AT, Event::Closing(a.clone())),
        [Effect::FinalStored(a.clone())]
    );
    assert!(!s.may_handle(&a));
    assert!(s.may_finish_closing(&a));
}

#[test]
fn closing_before_the_database_is_installed_reports_no_final_snapshot() {
    let a = activation(2);
    let key = object_key(
        A,
        Name {
            epoch: 1,
            txid: 1,
            snapshot: true,
        },
    );

    let mut listing = core();
    listing.step(AT, Event::Activate(a.clone()));
    assert_eq!(listing.step(AT, Event::Closing(a.clone())), []);
    assert!(!listing.may_finish_closing(&a));

    let mut fetching = core();
    let (list, _) = only_send(&fetching.step(AT, Event::Activate(a.clone())));
    only_send(&fetching.step(AT, Event::Completed(list, listed(&[key], None))));
    assert_eq!(fetching.step(AT, Event::Closing(a.clone())), []);
    assert!(!fetching.may_finish_closing(&a));

    let mut installing = core();
    let (narrow, _) = only_send(&installing.step(AT, Event::Activate(a.clone())));
    let (list, _) = only_send(&installing.step(AT, Event::Completed(narrow, listed(&[], None))));
    let effects = installing.step(AT, Event::Completed(list, listed(&[], None)));
    assert!(
        matches!(effects.as_slice(), [Effect::Install { .. }]),
        "{effects:?}"
    );
    assert_eq!(installing.step(AT, Event::Closing(a.clone())), []);
    assert!(!installing.may_finish_closing(&a));
}

#[test]
fn a_second_closing_reports_no_second_final_snapshot() {
    let mut s = core();
    let a = activation(1);
    settled(&mut s, &a);
    assert_eq!(
        s.step(AT, Event::Closing(a.clone())),
        [Effect::FinalStored(a.clone())]
    );
    assert_eq!(s.step(AT, Event::Closing(a.clone())), []);
    assert!(s.may_finish_closing(&a));
}

#[test]
fn events_for_another_activation_change_nothing() {
    let mut s = core();
    let a = activation(2);
    settled(&mut s, &a);
    let old = activation(1);
    let effects = s.step(
        AT,
        Event::Handled {
            activation: old.clone(),
            reply: 1,
            seq: 0,
        },
    );
    assert_eq!(effects, []);
    s.step(AT, Event::Closing(old.clone()));
    assert!(s.may_handle(&a));
    s.step(AT, Event::Evicted(old));
    assert!(s.may_handle(&a));
}

#[test]
fn discarding_forgets_the_requests_of_that_actor() {
    let mut s = core();
    let a = activation(1);
    let put = active(&mut s, &a);
    s.step(AT, Event::Discard(A.into()));
    assert_eq!(s.step(AT, Event::Completed(put, stored())), []);
    assert_eq!(s.next_wakeup_ms(AT), None);
}

/// A holder at a later epoch deletes no file of the epochs below it, nor lists them to: until a durable copy holds what
/// they hold, they are the only copy of the history its checkpoints took out (S-LOG-10; online pruning, 8979ee96c, is
/// held back). Its first file, a change file, a snapshot and another change file asks the bucket for uploads alone.
#[test]
fn a_holder_above_old_epochs_deletes_none_of_their_files() {
    let mut s = core();
    let a = activation(5);
    let first = active(&mut s, &a);
    let mut effects = s.step(AT, Event::Completed(first, stored()));
    for (txid, snapshot) in [(2, false), (3, true), (4, false)] {
        let built = Event::Built {
            activation: a.clone(),
            file: file(txid, snapshot, txid),
        };
        let mut step = s.step(AT, built);
        loop {
            let put = step.iter().find_map(|effect| match effect {
                Effect::Send(Request {
                    id,
                    operation: Operation::Put { .. },
                }) => Some(*id),
                _ => None,
            });
            effects.append(&mut step);
            let Some(put) = put else { break };
            step = s.step(AT, Event::Completed(put, stored()));
        }
    }
    let asked: Vec<&Operation> = effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::Send(Request { operation, .. }) => Some(operation),
            _ => None,
        })
        .collect();
    assert!(!asked.is_empty(), "the files after the first are uploaded");
    assert!(
        asked
            .iter()
            .all(|operation| matches!(operation, Operation::Put { .. })),
        "uploads alone, no listing and no delete: {asked:?}"
    );
    assert_eq!(s.next_wakeup_ms(AT), None);
}
