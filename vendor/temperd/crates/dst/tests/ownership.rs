//! Written schedules for specific protocol races.
use temperd_dst::scenarios::{
    activate, call, late_read, late_upload, leave, lost_claim, race, takeover,
};
use temperd_dst::{Cluster, Fault, IoId, MemoryBucket, Schedule, Step, sha256_base64};
use temperd_ownership::store::{Condition, Operation, Response};
use temperd_ownership::{
    Effect, Event, LEASE_MS, Now, Owner, Ownership, Process, RENEW_MS, Request, lease_key,
    owner_key,
};

type Result<T = ()> = std::result::Result<T, String>;
const A: &str = "account/42";

fn boot(c: &mut Cluster, n: u64, r: &mut Schedule) -> Result {
    c.step(Step::Boot(n))?;
    c.drain(r)?;
    assert!(c.live(n), "{:?}", c.notices);
    Ok(())
}
fn io(c: &Cluster, node: u64, key: &str, write: bool) -> IoId {
    c.operations()
        .find(|(id, op, _)| {
            id.process().node == node
                && match op {
                    Operation::Get { key: k } => !write && k == key,
                    Operation::Put { key: k, .. } => write && k == key,
                    Operation::List { .. } | Operation::Delete { .. } => false,
                }
        })
        .expect("expected request")
        .0
}
fn roundtrip(c: &mut Cluster, id: IoId) -> Result {
    c.step(Step::Apply(id))?;
    c.step(Step::Deliver(id))
}
fn only(c: &mut Cluster, node: u64) -> Result {
    while let Some(s) = c
        .io_steps()
        .into_iter()
        .find(|s| matches!(s, Step::Apply(id) | Step::Deliver(id) if id.process().node == node))
    {
        c.step(s)?;
    }
    Ok(())
}
fn reply(c: &Cluster, id: u64) -> Option<&[u64]> {
    c.audit.call(id).and_then(|call| call.reply())
}

#[test]
fn compare_and_swap_race_with_a_lost_winning_response() -> Result {
    let mut c = Cluster::new();
    let mut r = Schedule::seeded(5);
    boot(&mut c, 1, &mut r)?;
    boot(&mut c, 2, &mut r)?;
    activate(&mut c, 1, A, &mut r)?;
    leave(&mut c, 1, A, &mut r)?;
    for n in [1, 2] {
        c.step(Step::Claim(n, A.into()))?;
    }
    let key = owner_key(A);
    for n in [1, 2] {
        let id = io(&c, n, &key, false);
        roundtrip(&mut c, id)?;
    }
    let win = io(&c, 2, &key, true);
    let lose = io(&c, 1, &key, true);
    c.step(Step::Apply(win))?;
    roundtrip(&mut c, lose)?;
    c.step(Step::Lose(win))?;
    c.drain(&mut r)?;
    assert!(c.view(1, A).is_none());
    assert_eq!(c.view(2, A), Some([].as_slice()));
    assert!(
        c.notices
            .iter()
            .any(|(n, e)| *n == 1 && matches!(e, Effect::Route { node: 2, .. }))
    );
    assert!(
        c.notices
            .iter()
            .any(|(n, e)| *n == 2 && matches!(e, Effect::Restore(a) if a.epoch == 2))
    );
    Ok(())
}

#[test]
fn delayed_passing_check_releases_only_the_pre_takeover_read() -> Result {
    let mut c = Cluster::new();
    late_read(&mut c)?;
    assert_eq!(reply(&c, 1), Some([].as_slice()));
    assert_eq!(reply(&c, 2), Some([2].as_slice()));
    assert_eq!(reply(&c, 3), None);
    Ok(())
}

#[test]
fn accepted_write_survives_crash_and_a_late_old_epoch_upload() -> Result {
    let mut c = Cluster::new();
    late_upload(&mut c)?;
    assert!(c.coverage.contains("upload landed after a newer claim"));
    assert_eq!(reply(&c, 1), Some([1].as_slice()));
    assert_eq!(reply(&c, 3), Some([1].as_slice()));
    assert!(reply(&c, 2).is_none());
    Ok(())
}

#[test]
fn blocked_actor_check_does_not_hold_another_actor_or_the_node_lease() -> Result {
    let mut c = Cluster::new();
    let mut r = Schedule::seeded(4);
    boot(&mut c, 1, &mut r)?;
    activate(&mut c, 1, A, &mut r)?;
    activate(&mut c, 1, "B", &mut r)?;
    call(&mut c, 1, A, 1, false)?;
    let held = io(&c, 1, &owner_key(A), false);
    c.step(Step::Apply(held))?;
    call(&mut c, 1, "B", 2, false)?;
    let b = io(&c, 1, &owner_key("B"), false);
    roundtrip(&mut c, b)?;
    assert!(reply(&c, 2).is_some());
    assert!(reply(&c, 1).is_none());
    c.step(Step::Advance(RENEW_MS))?;
    c.step(Step::Timer(1))?;
    let renewal = io(&c, 1, &lease_key(1), true);
    c.step(Step::Apply(renewal))?;
    c.step(Step::Lose(renewal))?;
    let get = io(&c, 1, &lease_key(1), false);
    roundtrip(&mut c, get)?;
    c.step(Step::Advance(LEASE_MS - RENEW_MS + 1))?;
    c.step(Step::Timer(1))?;
    assert!(c.live(1));
    c.drain(&mut r)?;
    c.step(Step::Advance(LEASE_MS))?;
    c.step(Step::SkewWall(1, -9000))?;
    c.step(Step::Timer(1))?;
    assert!(!c.live(1));
    Ok(())
}

#[test]
fn timeout_resolves_an_applied_claim_but_never_trusts_a_late_callback() -> Result {
    for apply_before_timeout in [false, true] {
        let mut c = Cluster::new();
        let mut rng = Schedule::seeded(5);
        boot(&mut c, 1, &mut rng)?;
        c.step(Step::Claim(1, A.into()))?;
        let key = owner_key(A);
        let read = io(&c, 1, &key, false);
        roundtrip(&mut c, read)?;
        let write = io(&c, 1, &key, true);
        if apply_before_timeout {
            c.step(Step::Apply(write))?;
        }
        // Clock expiry and the physical store response are separate events.
        let wait = c.next_wakeup_ms(1).unwrap();
        c.step(Step::Advance(wait))?;
        c.step(Step::Timer(1))?;
        let resolving = io(&c, 1, &key, false);
        roundtrip(&mut c, resolving)?;
        if !apply_before_timeout {
            c.step(Step::Apply(write))?;
        }
        c.step(Step::Deliver(write))?;
        c.drain(&mut rng)?;
        assert_eq!(c.view(1, A).is_some(), apply_before_timeout);
        if !apply_before_timeout {
            activate(&mut c, 1, A, &mut rng)?;
            assert!(
                c.notices
                    .iter()
                    .any(|(_, e)| matches!(e, Effect::Restore(a) if a.epoch == 2))
            );
        }
    }
    Ok(())
}

#[test]
fn handler_can_run_before_initial_snapshot_but_its_reply_must_wait() -> Result {
    let mut c = Cluster::new();
    let mut rng = Schedule::seeded(1);
    boot(&mut c, 1, &mut rng)?;
    c.step(Step::Claim(1, A.into()))?;
    while c.view(1, A).is_none() {
        let s = c
            .io_steps()
            .into_iter()
            .next()
            .ok_or("activation stalled")?;
        c.step(s)?;
    }
    call(&mut c, 1, A, 7, false)?;
    assert!(
        c.operations()
            .all(|(id, _, _)| matches!(id, IoId::Storage(_)))
    );
    assert!(reply(&c, 7).is_none());
    c.drain(&mut rng)?;
    assert_eq!(reply(&c, 7), Some([].as_slice()));
    Ok(())
}

#[test]
fn delayed_success_for_a_superseded_claim_cannot_reply_from_an_obsolete_restore() -> Result {
    let mut c = Cluster::new();
    let mut rng = Schedule::seeded(9);
    boot(&mut c, 1, &mut rng)?;
    c.step(Step::Claim(1, A.into()))?;
    let key = owner_key(A);
    let read = io(&c, 1, &key, false);
    roundtrip(&mut c, read)?;
    let old = io(&c, 1, &key, true);
    c.step(Step::Apply(old))?;
    c.step(Step::Pause(1))?;
    c.step(Step::Advance(LEASE_MS + 1))?;
    boot(&mut c, 2, &mut rng)?;
    activate(&mut c, 2, A, &mut rng)?;
    call(&mut c, 2, A, 1, true)?;
    c.drain(&mut rng)?;
    assert_eq!(reply(&c, 1), Some([1].as_slice()));
    c.step(Step::Resume(1))?;
    c.step(Step::Deliver(old))?;
    c.drain(&mut rng)?;
    // There is no second read of the owner record after a restore, so this one finishes.
    // Its first reply meets the ownership check, which fences it.
    assert_eq!(c.view(1, A), Some([1].as_slice()));
    call(&mut c, 1, A, 2, false)?;
    c.drain(&mut rng)?;
    assert_eq!(reply(&c, 2), None);
    assert!(c.view(1, A).is_none());
    Ok(())
}

#[test]
fn lost_claim_response_is_recovered_by_reading_the_record() -> Result {
    let mut c = Cluster::new();
    lost_claim(&mut c)?;
    assert!(c.coverage.contains("resolved an unknown owner write"));
    Ok(())
}

#[test]
fn planned_handoff_lets_another_node_claim_with_no_lease_wait() -> Result {
    for seed in 0..8 {
        let mut c = Cluster::new();
        race(&mut c, seed)?;
        assert!(c.coverage.contains("handoff"));
        assert!(c.coverage.contains("routed to a live owner"));
    }
    Ok(())
}

// Design doc F8: a restarted process claims at the next epoch, with no wait for
// its own old lease, even though that lease is still live.
#[test]
fn restart_reclaims_at_the_next_epoch_without_waiting_for_the_old_lease() -> Result {
    let mut c = Cluster::new();
    let mut r = Schedule::seeded(3);
    boot(&mut c, 1, &mut r)?;
    activate(&mut c, 1, A, &mut r)?;
    call(&mut c, 1, A, 1, true)?;
    c.drain(&mut r)?;
    c.step(Step::Crash(1))?;
    boot(&mut c, 1, &mut r)?;
    activate(&mut c, 1, A, &mut r)?;
    assert_eq!(c.view(1, A), Some([1].as_slice()));
    assert!(
        c.notices
            .iter()
            .any(|(_, e)| matches!(e, Effect::Restore(a) if a.epoch == 2 && a.holder.boot == 2))
    );
    Ok(())
}

/// Run one process's requests against a shared bucket until it is idle.
fn settle(bucket: &mut MemoryBucket, core: &mut Ownership, now: Now, event: Event) -> Vec<Effect> {
    let mut queue = vec![event];
    let mut notices = vec![];
    while let Some(event) = queue.pop() {
        for effect in core.step(now, event) {
            if let Effect::Send(Request { id, operation }) = effect {
                queue.push(Event::Completed(id, bucket.execute(&operation)));
            } else {
                notices.push(effect);
            }
        }
    }
    notices
}

/// One process's start, claim, handoff and give-up, in which the `nth` PUT of `key` is answered with
/// `answer` and not applied. Returns everything it sent and reported, and whether that PUT came.
fn with_one_answer(key: &str, nth: usize, answer: &Response) -> (Vec<String>, bool) {
    struct Run<'a> {
        bucket: MemoryBucket,
        core: Ownership,
        target: (&'a str, usize),
        answer: &'a Response,
        heard: bool,
        trace: Vec<String>,
    }
    impl Run<'_> {
        fn step(&mut self, event: Event) -> Vec<Effect> {
            let mut queue = vec![event];
            let mut notices = vec![];
            while let Some(event) = queue.pop() {
                for effect in self.core.step(Now::default(), event) {
                    self.trace.push(match &effect {
                        Effect::Send(request) => format!("{:?}", request.operation),
                        other => format!("{other:?}"),
                    });
                    let Effect::Send(Request { id, operation }) = effect else {
                        notices.push(effect);
                        continue;
                    };
                    let aimed = matches!(operation, Operation::Put { .. })
                        && operation.key() == self.target.0;
                    let response = if aimed && self.target.1 == 0 && !self.heard {
                        self.heard = true;
                        self.answer.clone()
                    } else {
                        if aimed && !self.heard {
                            self.target.1 -= 1;
                        }
                        self.bucket.execute(&operation)
                    };
                    queue.push(Event::Completed(id, response));
                }
            }
            notices
        }
    }
    let mut run = Run {
        bucket: MemoryBucket::default(),
        core: Ownership::new(Process { node: 1, boot: 1 }, "a"),
        target: (key, nth),
        answer,
        heard: false,
        trace: vec![],
    };
    run.step(Event::Start { nonce: 1 });
    let notices = run.step(Event::Claim {
        actor: A.into(),
        known: None,
    });
    if let Some(Effect::Restore(activation)) = notices.first().cloned() {
        run.step(Event::Restored {
            activation: activation.clone(),
            txid: 0,
        });
        run.step(Event::Durable {
            activation: activation.clone(),
            txid: 0,
        });
        run.step(Event::Handoff(activation));
    }
    let record = run.bucket.execute(&Operation::get(owner_key(A)));
    if let Ok(Some((owner, etag))) = record.object::<Owner>() {
        run.step(Event::GiveUp {
            actor: A.into(),
            etag,
            epoch: owner.epoch,
        });
    }
    (run.trace, run.heard)
}

// The compiler does not see a `_` arm taking `Contended` where `Conflict` has its own, so this compares
// them on every write of these paths.
#[test]
fn a_409_does_what_a_conflict_does_on_claims_handoffs_give_ups_leases_and_probes() {
    let probes = "probes/1/1";
    let owner = owner_key(A);
    let lease = lease_key(1);
    let places = [
        (probes, 0),
        (probes, 1),
        (probes, 2),
        (probes, 3),
        (lease.as_str(), 0),
        (owner.as_str(), 0),
        (owner.as_str(), 1),
        (owner.as_str(), 2),
    ];
    for (key, nth) in places {
        let conflict = with_one_answer(key, nth, &Response::Conflict);
        assert!(conflict.1, "no PUT {nth} of {key}: {:?}", conflict.0);
        assert_eq!(
            with_one_answer(key, nth, &Response::Contended),
            conflict,
            "PUT {nth} of {key}"
        );
    }
    // A `Failed` takes another path on these, so the comparison above can tell.
    for nth in 0..3 {
        assert_ne!(
            with_one_answer(&owner, nth, &Response::Failed("unknown".into())),
            with_one_answer(&owner, nth, &Response::Contended),
            "PUT {nth} of the owner record"
        );
    }
}

// Execution answers for an actor it holds, so no run reaches this. The core still must not write.
#[test]
fn a_give_up_for_an_actor_this_node_holds_writes_nothing() {
    let mut bucket = MemoryBucket::default();
    let now = Now::default();
    let mut core = Ownership::new(Process { node: 1, boot: 1 }, "a");
    settle(&mut bucket, &mut core, now, Event::Start { nonce: 2 });
    let notices = settle(
        &mut bucket,
        &mut core,
        now,
        Event::Claim {
            actor: A.into(),
            known: None,
        },
    );
    let Some(Effect::Restore(activation)) = notices.first().cloned() else {
        panic!("no restore: {notices:?}");
    };
    let (owner, etag) = bucket
        .execute(&Operation::get(owner_key(A)))
        .object::<Owner>()
        .unwrap()
        .unwrap();
    let give_up = Event::GiveUp {
        actor: A.into(),
        etag,
        epoch: owner.epoch,
    };
    let notices = settle(&mut bucket, &mut core, now, give_up);
    assert!(
        matches!(
            notices.as_slice(),
            [Effect::GaveUp {
                result: temperd_ownership::GiveUpResult::Changed,
                ..
            }]
        ),
        "{notices:?}"
    );
    let holder = bucket.peek::<Owner>(&owner_key(A)).unwrap().holder;
    assert_eq!(holder, Some(activation.holder));
}

// A handoff must not give the actor up while a change is not durable, or while
// a reply has not passed its check. The harness's executor never asks that
// early, so this drives the core directly.
#[test]
fn handoff_waits_for_durability_and_for_held_replies() {
    let mut bucket = MemoryBucket::default();
    let now = Now::default();
    let mut core = Ownership::new(Process { node: 1, boot: 1 }, "a");
    settle(&mut bucket, &mut core, now, Event::Start { nonce: 3 });
    let notices = settle(
        &mut bucket,
        &mut core,
        now,
        Event::Claim {
            actor: A.into(),
            known: None,
        },
    );
    let Some(Effect::Restore(activation)) = notices.first().cloned() else {
        panic!("no restore: {notices:?}");
    };
    let holder = |bucket: &MemoryBucket| bucket.peek::<Owner>(&owner_key(A)).unwrap().holder;
    let durable = |txid| Event::Durable {
        activation: activation.clone(),
        txid,
    };
    let restored = Event::Restored {
        activation: activation.clone(),
        txid: 0,
    };
    settle(&mut bucket, &mut core, now, restored);
    settle(&mut bucket, &mut core, now, durable(0));
    let handled = Event::Handled {
        activation: activation.clone(),
        reply: 1,
        observed_txid: 1,
    };
    assert!(settle(&mut bucket, &mut core, now, handled).is_empty());

    let handoff = Event::Handoff(activation.clone());
    let notices = settle(&mut bucket, &mut core, now, handoff);
    assert!(notices.is_empty(), "gave up too early: {notices:?}");
    assert_eq!(holder(&bucket), Some(activation.holder));
    assert!(!core.may_handle(&activation), "draining stops admission");

    let notices = settle(&mut bucket, &mut core, now, durable(1));
    assert!(
        matches!(notices.as_slice(), [
            Effect::Release { replies, .. },
            Effect::HandedOff(_),
        ] if replies == &[1]),
        "{notices:?}"
    );
    assert_eq!(holder(&bucket), None);
    assert_eq!(bucket.peek::<Owner>(&owner_key(A)).unwrap().epoch, 1);
}

// An eviction gives up nothing in the bucket, and it must not drop a held reply.
#[test]
fn eviction_waits_for_held_replies_and_keeps_the_owner_record() {
    let mut bucket = MemoryBucket::default();
    let now = Now::default();
    let mut core = Ownership::new(Process { node: 1, boot: 1 }, "a");
    settle(&mut bucket, &mut core, now, Event::Start { nonce: 4 });
    let claim = Event::Claim {
        actor: A.into(),
        known: None,
    };
    let notices = settle(&mut bucket, &mut core, now, claim.clone());
    let Some(Effect::Restore(activation)) = notices.first().cloned() else {
        panic!("no restore: {notices:?}");
    };
    let evict = Event::Evict(activation.clone());
    assert!(
        settle(&mut bucket, &mut core, now, evict.clone()).is_empty(),
        "an activation that is still restoring is not idle"
    );
    let restored = Event::Restored {
        activation: activation.clone(),
        txid: 1,
    };
    settle(&mut bucket, &mut core, now, restored);
    let handled = Event::Handled {
        activation: activation.clone(),
        reply: 1,
        observed_txid: 2,
    };
    settle(&mut bucket, &mut core, now, handled);
    assert!(!core.idle(&activation));
    assert!(
        settle(&mut bucket, &mut core, now, evict.clone()).is_empty(),
        "evicted while holding a reply"
    );
    assert!(core.may_handle(&activation));

    let durable = Event::Durable {
        activation: activation.clone(),
        txid: 2,
    };
    let notices = settle(&mut bucket, &mut core, now, durable);
    assert!(
        matches!(notices.as_slice(), [Effect::Release { replies, .. }] if replies == &[1]),
        "{notices:?}"
    );
    assert!(core.idle(&activation));

    let notices = settle(&mut bucket, &mut core, now, evict);
    assert_eq!(notices, [Effect::Evicted(activation.clone())]);
    assert!(!core.may_handle(&activation));
    let owner = bucket.peek::<Owner>(&owner_key(A)).unwrap();
    assert_eq!(owner.holder, Some(activation.holder));
    assert_eq!(owner.epoch, activation.epoch);

    let notices = settle(&mut bucket, &mut core, now, claim);
    assert!(
        matches!(notices.as_slice(), [Effect::Restore(a)] if a.epoch == activation.epoch + 1),
        "the next claim raises the epoch: {notices:?}"
    );
}

// An eviction must not cut across a handoff that is already draining.
#[test]
fn eviction_is_ignored_during_a_handoff() {
    let mut bucket = MemoryBucket::default();
    let now = Now::default();
    let mut core = Ownership::new(Process { node: 1, boot: 1 }, "a");
    settle(&mut bucket, &mut core, now, Event::Start { nonce: 5 });
    let notices = settle(
        &mut bucket,
        &mut core,
        now,
        Event::Claim {
            actor: A.into(),
            known: None,
        },
    );
    let Some(Effect::Restore(activation)) = notices.first().cloned() else {
        panic!("no restore: {notices:?}");
    };
    let restored = Event::Restored {
        activation: activation.clone(),
        txid: 1,
    };
    settle(&mut bucket, &mut core, now, restored);
    settle(
        &mut bucket,
        &mut core,
        now,
        Event::Handoff(activation.clone()),
    );
    assert!(!core.idle(&activation));
    let evict = Event::Evict(activation);
    assert!(settle(&mut bucket, &mut core, now, evict).is_empty());
}

// Design doc F8: two live processes under one name. The newer one takes the
// lease and the actor. The older one fails its next check and its next renewal.
#[test]
fn second_process_under_one_name_stops_the_first() {
    let mut bucket = MemoryBucket::default();
    let at = |ms| Now {
        wall_ms: ms,
        mono_ms: ms,
    };
    let mut old = Ownership::new(Process { node: 1, boot: 1 }, "a");
    let mut new = Ownership::new(Process { node: 1, boot: 2 }, "b");
    settle(&mut bucket, &mut old, at(0), Event::Start { nonce: 6 });
    assert!(old.is_live());
    let claim = Event::Claim {
        actor: A.into(),
        known: None,
    };
    let notices = settle(&mut bucket, &mut old, at(0), claim.clone());
    let Some(Effect::Restore(first)) = notices.first().cloned() else {
        panic!("no restore: {notices:?}");
    };
    settle(
        &mut bucket,
        &mut old,
        at(0),
        Event::Restored {
            activation: first.clone(),
            txid: 0,
        },
    );
    settle(
        &mut bucket,
        &mut old,
        at(0),
        Event::Durable {
            activation: first.clone(),
            txid: 0,
        },
    );

    settle(&mut bucket, &mut new, at(1), Event::Start { nonce: 7 });
    assert!(new.is_live(), "the restart must not wait for the old lease");
    let notices = settle(&mut bucket, &mut new, at(1), claim);
    assert!(
        matches!(notices.first(), Some(Effect::Restore(a)) if a.epoch == 2),
        "{notices:?}"
    );

    let handled = Event::Handled {
        activation: first,
        reply: 7,
        observed_txid: 0,
    };
    let notices = settle(&mut bucket, &mut old, at(2), handled);
    assert!(
        matches!(notices.first(), Some(Effect::Unload { .. })),
        "the old check must fail: {notices:?}"
    );

    let notices = settle(&mut bucket, &mut old, at(RENEW_MS), Event::Timer);
    assert!(
        matches!(notices.first(), Some(Effect::Stopped(_))),
        "the old renewal must be rejected: {notices:?}"
    );
    assert!(!old.is_live());
    assert!(new.is_live());
}

// Design doc F7: a claim with an unknown result that resolves to another node
// forwards to it rather than failing the message.
#[test]
fn unknown_claim_that_another_node_won_forwards_to_the_winner() -> Result {
    let mut c = Cluster::new();
    let mut r = Schedule::seeded(6);
    boot(&mut c, 1, &mut r)?;
    boot(&mut c, 2, &mut r)?;
    let key = owner_key(A);
    for n in [1, 2] {
        c.step(Step::Claim(n, A.into()))?;
        let read = io(&c, n, &key, false);
        roundtrip(&mut c, read)?;
    }
    let lost = io(&c, 1, &key, true);
    let won = io(&c, 2, &key, true);
    roundtrip(&mut c, won)?;
    c.step(Step::Apply(lost))?;
    c.step(Step::Lose(lost))?;
    only(&mut c, 1)?;
    assert!(
        c.notices
            .iter()
            .any(|(n, e)| *n == 1 && matches!(e, Effect::Route { node: 2, .. })),
        "{:?}",
        c.notices
    );
    Ok(())
}

// Design doc F5: a check that cannot reach the store holds its replies. A fresh
// GET releases them, and only the lease timer can give up.
#[test]
fn failed_check_holds_its_replies_and_tries_a_fresh_read() -> Result {
    let mut c = Cluster::new();
    let mut r = Schedule::seeded(8);
    boot(&mut c, 1, &mut r)?;
    activate(&mut c, 1, A, &mut r)?;
    call(&mut c, 1, A, 1, false)?;
    let key = owner_key(A);
    let first = io(&c, 1, &key, false);
    c.step(Step::Drop(first))?;
    assert!(reply(&c, 1).is_none());
    assert!(c.view(1, A).is_some(), "a failed read must not unload");
    assert!(c.operations().next().is_none());

    // A read arriving in the meantime waits behind the held one.
    call(&mut c, 1, A, 2, false)?;
    assert!(
        c.operations().next().is_none(),
        "the retry has not come due"
    );

    let wait = c.next_wakeup_ms(1).unwrap();
    c.step(Step::Advance(wait))?;
    c.step(Step::Timer(1))?;
    let second = io(&c, 1, &key, false);
    assert_ne!(first, second);
    roundtrip(&mut c, second)?;
    assert_eq!(reply(&c, 1), Some([].as_slice()));
    assert_eq!(reply(&c, 2), Some([].as_slice()));
    Ok(())
}

// Design doc F5: an unreachable store does not stop a node before its lease runs out.
#[test]
fn unreachable_store_stops_the_node_only_at_lease_expiry() -> Result {
    let mut c = Cluster::new();
    let mut r = Schedule::seeded(2);
    boot(&mut c, 1, &mut r)?;
    activate(&mut c, 1, A, &mut r)?;
    c.step(Step::Advance(RENEW_MS))?;
    c.step(Step::Timer(1))?;
    let mut elapsed = RENEW_MS;
    while elapsed < LEASE_MS {
        assert!(c.live(1), "stopped early at {elapsed} ms");
        while let Some(s) = c.loss_steps().into_iter().next() {
            c.step(s)?;
            assert!(c.live(1), "stopped early at {elapsed} ms");
        }
        let wait = c.next_wakeup_ms(1).unwrap().max(1);
        c.step(Step::Advance(wait))?;
        elapsed += wait;
        c.step(Step::Timer(1))?;
    }
    assert!(!c.live(1));
    assert!(c.coverage.contains("lease expiry stopped a node"));
    Ok(())
}

/// A node must not ask for another timer straight after one ran. A renewal started with 1 ms
/// of lease left once got a limit of half of that, which rounds to nothing.
#[test]
fn a_renewal_with_one_millisecond_left_does_not_ask_for_a_timer_at_once() -> Result {
    let mut c = Cluster::new();
    let mut r = Schedule::seeded(2);
    boot(&mut c, 1, &mut r)?;
    c.step(Step::Advance(LEASE_MS - 1))?;
    c.step(Step::Timer(1))?;
    assert!(c.live(1), "{:?}", c.notices);
    assert_eq!(c.next_wakeup_ms(1), Some(1));
    Ok(())
}

#[test]
fn a_late_renewal_does_not_stop_the_node_that_abandoned_it() -> Result {
    let mut c = Cluster::new();
    let mut r = Schedule::seeded(2);
    boot(&mut c, 1, &mut r)?;
    c.step(Step::Advance(RENEW_MS))?;
    c.step(Step::Timer(1))?;
    let key = lease_key(1);
    let abandoned = io(&c, 1, &key, true);
    let wait = c.next_wakeup_ms(1).unwrap();
    c.step(Step::Advance(wait))?;
    c.step(Step::Timer(1))?;
    let resolve = io(&c, 1, &key, false);
    roundtrip(&mut c, resolve)?;
    // The abandoned write lands now, so the next renewal's tag is stale.
    c.step(Step::Apply(abandoned))?;
    c.step(Step::Deliver(abandoned))?;
    let wait = c.next_wakeup_ms(1).unwrap();
    c.step(Step::Advance(wait))?;
    c.step(Step::Timer(1))?;
    let retried = io(&c, 1, &key, true);
    roundtrip(&mut c, retried)?;
    let resolve = io(&c, 1, &key, false);
    roundtrip(&mut c, resolve)?;
    assert!(c.live(1), "{:?}", c.notices);
    let wait = c.next_wakeup_ms(1).unwrap();
    c.step(Step::Advance(wait))?;
    c.step(Step::Timer(1))?;
    c.drain(&mut r)?;
    assert!(c.live(1), "{:?}", c.notices);
    Ok(())
}

#[test]
fn a_node_with_an_expired_lease_refuses_new_claims() -> Result {
    let mut c = Cluster::new();
    let mut r = Schedule::seeded(1);
    boot(&mut c, 1, &mut r)?;
    c.step(Step::Advance(LEASE_MS))?;
    c.step(Step::Claim(1, A.into()))?;
    assert!(!c.live(1));
    assert!(c.operations().next().is_none());
    Ok(())
}

#[test]
fn old_process_responses_do_not_reach_its_successor() -> Result {
    let mut c = Cluster::new();
    let mut r = Schedule::seeded(1);
    boot(&mut c, 1, &mut r)?;
    c.step(Step::Claim(1, A.into()))?;
    let read = io(&c, 1, &owner_key(A), false);
    c.step(Step::Apply(read))?;
    c.step(Step::Crash(1))?;
    c.step(Step::Boot(1))?;
    c.step(Step::Deliver(read))?;
    c.drain(&mut r)?;
    assert!(c.live(1));
    assert!(c.view(1, A).is_none());
    assert!(c.operations().next().is_none());
    Ok(())
}

// The design doc's startup test: each node refuses to run on a store that
// ignores conditional writes.
#[test]
fn startup_probe_refuses_a_store_that_ignores_either_condition() -> Result {
    for (absent, matches) in [(true, true), (true, false), (false, true)] {
        let mut c = Cluster::new();
        let mut r = Schedule::seeded(1);
        c.ignore_conditions(absent, matches);
        c.step(Step::Boot(1))?;
        c.drain(&mut r)?;
        assert!(!c.live(1), "accepted absent={absent} matches={matches}");
        assert!(
            c.notices
                .iter()
                .any(|(_, e)| matches!(e, Effect::Stopped(reason) if reason.contains("probe")))
        );
    }
    Ok(())
}

#[test]
fn memory_bucket_applies_conditions_like_s3() {
    let mut bucket = MemoryBucket::default();
    let put = |c, b: &[u8]| Operation::put("k", c, b.to_vec());
    let Response::Stored { etag: first } = bucket.execute(&put(Condition::Absent, b"1")) else {
        panic!("create failed");
    };
    assert_eq!(
        bucket.execute(&put(Condition::Absent, b"2")),
        Response::Conflict
    );
    let Response::Stored { etag: second } =
        bucket.execute(&put(Condition::Matches(first.clone()), b"3"))
    else {
        panic!("replace failed");
    };
    assert_ne!(first, second);
    assert_eq!(
        bucket.execute(&put(Condition::Matches(first), b"4")),
        Response::Conflict
    );
}

#[test]
fn memory_bucket_deletes_like_s3() {
    let mut bucket = MemoryBucket::default();
    let put = Operation::put("k", Condition::Absent, vec![1]);
    let delete = Operation::delete("k");
    assert_eq!(bucket.execute(&delete), Response::Deleted);
    let Response::Stored { etag } = bucket.execute(&put) else {
        panic!("create failed");
    };
    assert!(matches!(bucket.execute(&put), Response::Conflict));
    assert_eq!(bucket.execute(&delete), Response::Deleted);
    assert_eq!(bucket.execute(&Operation::get("k")), Response::Missing);
    assert_eq!(
        bucket.execute(&Operation::put("k", Condition::Matches(etag), vec![2])),
        Response::Conflict
    );
    assert!(matches!(bucket.execute(&put), Response::Stored { .. }));
}

// Negative controls. Each injected defect must make the audit fail, or the
// passing runs above show nothing.
fn expect_audit_failure(run: Result, expected: &str) {
    let err = run.expect_err("the audit accepted an injected defect");
    assert!(err.contains(expected), "unexpected failure: {err}");
}

#[test]
fn audit_rejects_a_forged_ownership_check() {
    let mut c = Cluster::with_fault(Fault::ForgePassingChecks);
    expect_audit_failure(late_read(&mut c), "not eligible");
}

#[test]
fn record_only_audit_keeps_running_and_reports_the_violation() {
    let mut c = Cluster::with_fault(Fault::ForgePassingChecks);
    c.audit.record_only = true;
    late_read(&mut c).expect_err("the scenario should notice the unfenced owner");
    assert_eq!(reply(&c, 3), Some([].as_slice()));
    assert!(
        c.audit.overruled.iter().any(|v| v.contains("not eligible")),
        "{:?}",
        c.audit.overruled
    );
}

#[test]
fn audit_rejects_a_read_that_rides_on_an_earlier_check() {
    let mut c = Cluster::with_fault(Fault::ReleaseUncheckedReads);
    expect_audit_failure(late_read(&mut c), "not eligible");
}

#[test]
fn audit_rejects_a_restore_that_loses_acknowledged_history() {
    let mut c = Cluster::with_fault(Fault::RestoreEmpty);
    let run = (|| {
        let mut r = Schedule::seeded(1);
        boot(&mut c, 1, &mut r)?;
        activate(&mut c, 1, A, &mut r)?;
        call(&mut c, 1, A, 1, true)?;
        c.drain(&mut r)?;
        c.step(Step::Crash(1))?;
        c.step(Step::Advance(LEASE_MS + 1))?;
        boot(&mut c, 2, &mut r)?;
        activate(&mut c, 2, A, &mut r)
    })();
    expect_audit_failure(run, "restore lost acknowledged history");
}

#[test]
fn audit_rejects_two_owners_in_one_epoch() {
    let mut c = Cluster::new();
    let run = (|| {
        let mut r = Schedule::seeded(1);
        boot(&mut c, 1, &mut r)?;
        boot(&mut c, 2, &mut r)?;
        c.ignore_conditions(true, true);
        for n in [1, 2] {
            c.step(Step::Claim(n, A.into()))?;
            let read = io(&c, n, &owner_key(A), false);
            roundtrip(&mut c, read)?;
        }
        for n in [1, 2] {
            let write = io(&c, n, &owner_key(A), true);
            c.step(Step::Apply(write))?;
        }
        Ok(())
    })();
    expect_audit_failure(run, "conflicting owners");
}

#[test]
fn seeded_takeovers_reach_distinct_outcomes_and_keep_the_audit_clean() -> Result {
    let mut outcomes = std::collections::BTreeSet::new();
    let mut fenced = 0;
    for seed in 0..64 {
        let mut c = Cluster::new();
        takeover(&mut c, seed).map_err(|e| {
            format!(
                "seed {seed}: {e}\n{}",
                serde_json::to_string(&c.trace).unwrap()
            )
        })?;
        outcomes.insert((reply(&c, 1).is_some(), reply(&c, 2).map(<[u64]>::to_vec)));
        fenced += usize::from(c.coverage.contains("check fenced an owner"));
    }
    assert!(outcomes.len() >= 3, "{outcomes:?}");
    assert!(fenced >= 5, "only {fenced} takeovers fenced the old owner");
    Ok(())
}

// Listings arrive in key order and in pages, and each page reads the bucket as it
// is at that moment.
#[test]
fn listing_pages_in_key_order_and_sees_later_objects_only_ahead_of_its_place() {
    let mut bucket = MemoryBucket::default();
    let put = |k: &str| Operation::put(k, Condition::Absent, vec![1]);
    for key in ["a/1", "a/10", "a/2", "a/3", "b/1", "a/5"] {
        bucket.execute(&put(key));
    }
    let first = bucket.execute(&Operation::list("a/", None));
    assert_eq!(
        first,
        Response::Listed {
            keys: vec!["a/1".into(), "a/10".into(), "a/2".into()],
            next: Some("a/2".into()),
        }
    );
    bucket.execute(&put("a/0"));
    bucket.execute(&put("a/4"));
    let second = bucket.execute(&Operation::list("a/", Some("a/2".into())));
    assert_eq!(
        second,
        Response::Listed {
            keys: vec!["a/3".into(), "a/4".into(), "a/5".into()],
            next: None,
        }
    );
    assert_eq!(
        bucket.execute(&Operation::list("none/", None)),
        Response::Listed {
            keys: vec![],
            next: None,
        }
    );
}

// A checksum is a claim about the bytes the sender meant. A mismatch stores nothing.
#[test]
fn a_refused_checksum_stores_nothing() {
    let mut bucket = MemoryBucket::default();
    let refused =
        Operation::put_checked("k", Condition::Absent, b"2".to_vec(), sha256_base64(b"1"));
    assert!(matches!(bucket.execute(&refused), Response::Failed(_)));
    assert_eq!(bucket.execute(&Operation::get("k")), Response::Missing);
    let good = Operation::put_checked("k", Condition::Absent, b"1".to_vec(), sha256_base64(b"1"));
    assert!(matches!(bucket.execute(&good), Response::Stored { .. }));
}

/// Seed 1023 of the messaging soak found this. A wall clock that jumps can leave 1 ms of lease at a
/// renewal, and half of that must not round down to a limit that is already due.
#[test]
fn a_renewal_after_a_clock_jump_with_one_millisecond_left_gets_a_limit() -> Result {
    let mut c = Cluster::new();
    let mut r = Schedule::seeded(2);
    boot(&mut c, 1, &mut r)?;
    c.step(Step::Advance(RENEW_MS))?;
    let left = i64::try_from(LEASE_MS - RENEW_MS).unwrap_or(0);
    c.step(Step::SkewWall(1, left - 1))?;
    c.step(Step::Timer(1))?;
    assert!(c.live(1), "{:?}", c.notices);
    assert_eq!(c.next_wakeup_ms(1), Some(1));
    c.step(Step::Advance(1))?;
    c.step(Step::Timer(1))?;
    assert!(!c.live(1), "the lease has run out");
    Ok(())
}

/// A start whose `nth` store request of its startup check (the four probe writes, then the lease read) is told it
/// failed, having been applied or not, and is driven on through its timers: what it reported.
fn start_with_one_check_request_failed(
    nth: usize,
    applied: bool,
    bucket: &mut MemoryBucket,
    mark: u64,
) -> Vec<Effect> {
    let failed = Response::Failed("request timed out".into());
    start_with_one_check_request_answered(nth, applied, &failed, bucket, mark)
}

/// A start whose `nth` store request of its startup check (the four probe writes, the lease read, the lease write)
/// gets `answer`, having been applied or not, driven on through its timers: what it reported.
fn start_with_one_check_request_answered(
    nth: usize,
    applied: bool,
    answer: &Response,
    bucket: &mut MemoryBucket,
    mark: u64,
) -> Vec<Effect> {
    let mut core = Ownership::new(Process { node: 1, boot: 1 }, "a");
    let mut seen = 0;
    let mut notices = vec![];
    let mut now = Now {
        wall_ms: mark,
        mono_ms: 0,
    };
    let mut event = Some(Event::Start {
        nonce: u128::from(mark),
    });
    for _ in 0..20 {
        let mut queue: Vec<Event> = event.take().into_iter().collect();
        while let Some(event) = queue.pop() {
            for effect in core.step(now, event) {
                let Effect::Send(Request { id, operation }) = effect else {
                    notices.push(effect);
                    continue;
                };
                let of_the_check =
                    operation.key().starts_with("probes/") || operation.key() == lease_key(1);
                let response = if of_the_check && seen == nth {
                    seen += 1;
                    if applied {
                        bucket.execute(&operation);
                    }
                    answer.clone()
                } else {
                    if of_the_check {
                        seen += 1;
                    }
                    bucket.execute(&operation)
                };
                queue.push(Event::Completed(id, response));
            }
        }
        if notices
            .iter()
            .any(|e| matches!(e, Effect::LeaseReady | Effect::Stopped(_)))
        {
            break;
        }
        now.mono_ms += 60_000;
        now.wall_ms += 60_000;
        event = Some(Event::Timer);
    }
    notices
}

// t-v2-startup-check-stops-on-one-store-failure: one store request of the startup check told it failed stopped the
// node, which under a store with timeouts boots, checks, and stops again. The check asks again, and goes on from a
// write of its own that landed unseen (models/startup_probe.qnt).
#[test]
fn a_start_rides_out_one_failed_request_of_its_startup_check() {
    for nth in 0..6 {
        for applied in [false, true] {
            let notices = start_with_one_check_request_failed(
                nth,
                applied,
                &mut MemoryBucket::default(),
                1_000,
            );
            assert!(
                notices.iter().any(|e| matches!(e, Effect::LeaseReady)),
                "request {nth} of the check failed (applied: {applied}): {notices:?}"
            );
        }
    }
}

// The check still stops a start under a number that ran before, when its Create's answer is lost: the probe there is
// an earlier start's, with another mark.
#[test]
fn a_start_under_a_used_number_stops_though_its_create_was_lost() {
    let mut bucket = MemoryBucket::default();
    let earlier = start_with_one_check_request_failed(usize::MAX, false, &mut bucket, 1_000);
    assert!(
        earlier.iter().any(|e| matches!(e, Effect::LeaseReady)),
        "{earlier:?}"
    );
    let later = start_with_one_check_request_failed(0, false, &mut bucket, 2_000);
    assert!(
        later.iter().any(
            |e| matches!(e, Effect::Stopped(r) if r == "S3 startup conditional-write probe failed")
        ),
        "{later:?}"
    );
}

// A store that refuses a request of the start for good (AccessDenied, a store without conditional writes) stops it
// with what the store said, and asks nothing again: before, the retry would have asked forever (v2-kernel's ruling on
// the Opus review, a Forum post).
#[test]
fn a_start_stops_when_the_store_refuses_its_check_for_good() {
    let refused = Response::Refused("AccessDenied".into());
    for nth in 0..6 {
        let notices = start_with_one_check_request_answered(
            nth,
            false,
            &refused,
            &mut MemoryBucket::default(),
            1_000,
        );
        assert!(
            notices
                .iter()
                .any(|e| matches!(e, Effect::Stopped(r) if r.contains("AccessDenied"))),
            "request {nth}: {notices:?}"
        );
        assert!(
            !notices
                .iter()
                .any(|e| matches!(e, Effect::CheckAskedAgain { .. } | Effect::LeaseReady)),
            "request {nth} went on: {notices:?}"
        );
    }
}

#[test]
fn delayed_start_cannot_take_a_newer_or_equal_lease() {
    let now = Now {
        wall_ms: 10,
        mono_ms: 0,
    };
    for boot in [1, 2] {
        let mut bucket = MemoryBucket::default();
        let mut newer = Ownership::new(Process { node: 1, boot: 2 }, "new");
        settle(&mut bucket, &mut newer, now, Event::Start { nonce: 101 });
        assert!(newer.is_live());
        // A probe can have been cleaned up independently of the lease.
        bucket.execute(&Operation::Delete {
            key: "probes/1/2".into(),
        });
        let mut late = Ownership::new(Process { node: 1, boot }, "late");
        settle(&mut bucket, &mut late, now, Event::Start { nonce: 102 });
        assert!(!late.is_live(), "boot {boot} replaced boot 2");
    }
}

#[test]
fn only_the_live_holder_can_reacquire_after_adoption() {
    use temperd_ownership::Lease;
    let now = Now {
        wall_ms: 10,
        mono_ms: 0,
    };
    let mut bucket = MemoryBucket::default();
    let holder = Process { node: 1, boot: 9 };
    let mut node = Ownership::new(holder, "here").with_seam();
    settle(&mut bucket, &mut node, now, Event::Start { nonce: 103 });
    let key = lease_key(1);
    let before = bucket.peek::<Lease>(&key).unwrap();
    settle(&mut bucket, &mut node, now, Event::Revoke(1));
    assert!(bucket.peek::<Lease>(&key).unwrap().revoked);
    settle(
        &mut bucket,
        &mut node,
        now,
        Event::Adopt {
            app: "app".into(),
            change: 1,
        },
    );
    let after = bucket.peek::<Lease>(&key).unwrap();
    assert!(node.is_live() && !after.revoked);
    assert_eq!(after.holder, holder);
    assert!(after.revision > before.revision);
}
