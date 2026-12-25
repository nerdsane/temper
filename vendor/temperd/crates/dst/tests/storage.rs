//! Written schedules for actor storage on the whole system: real SQLite, real
//! ownership, a simulated disk and bucket. F1 to F8 are the design's failures.
use temperd_dst::scenarios::{activate, call, leave};
use temperd_dst::{Cluster, IoId, Notice, Schedule, Step, Tuning};
use temperd_ownership::store::Operation;
use temperd_ownership::{Effect, LEASE_MS, REQUEST_MS};
use temperd_storage::failure::FailureKind;

type Result<T = ()> = std::result::Result<T, String>;
const A: &str = "account-42";

fn boot(c: &mut Cluster, n: u64, r: &mut Schedule) -> Result {
    c.step(Step::Boot(n))?;
    c.drain(r)?;
    assert!(c.live(n), "{:?}", c.notices);
    Ok(())
}
/// Node `n` owns the actor, with TXID 1 stored.
fn owner(c: &mut Cluster, n: u64, r: &mut Schedule) -> Result {
    boot(c, n, r)?;
    activate(c, n, A, r)
}
fn takeover(c: &mut Cluster, n: u64, r: &mut Schedule) -> Result {
    c.step(Step::Advance(LEASE_MS + 1))?;
    owner(c, n, r)
}
fn uploads(c: &Cluster, node: u64) -> Vec<(IoId, String)> {
    c.operations()
        .filter(|(id, _, _)| matches!(id, IoId::Storage(_)) && id.process().node == node)
        .filter_map(|(id, op, _)| match op {
            Operation::Put { key, .. } => Some((id, key.clone())),
            _ => None,
        })
        .collect()
}
fn upload(c: &Cluster, node: u64) -> IoId {
    let all = uploads(c, node);
    assert_eq!(all.len(), 1, "{all:?}");
    all[0].0
}
fn roundtrip(c: &mut Cluster, id: IoId) -> Result {
    c.step(Step::Apply(id))?;
    c.step(Step::Deliver(id))
}
/// Node `n`'s one upload reaches the bucket, and the response reaches `n`.
fn store(c: &mut Cluster, n: u64) -> Result {
    let id = upload(c, n);
    roundtrip(c, id)
}
fn reply(c: &Cluster, id: u64) -> Option<Vec<u64>> {
    c.audit
        .call(id)
        .and_then(|c| c.reply())
        .map(<[u64]>::to_vec)
}
fn invoke(c: &mut Cluster, node: u64, id: u64, write: bool) -> Result {
    c.step(Step::Invoke {
        node,
        actor: A.into(),
        id,
        write,
    })
}
fn capture(c: &mut Cluster, n: u64) -> Result {
    c.step(Step::Capture(n, A.into(), false))
}
/// Move time on through node `n`'s timers until it sends an upload.
fn next_timer(c: &mut Cluster, n: u64) -> Result {
    let before = uploads(c, n).len();
    for _ in 0..20 {
        let wait = c.next_wakeup_ms(n).ok_or("no timer")?;
        c.step(Step::Advance(wait))?;
        c.step(Step::Timer(n))?;
        if uploads(c, n).len() > before {
            return Ok(());
        }
    }
    Err("no upload was sent again".into())
}
fn reuses(c: &Cluster) -> usize {
    c.stored
        .iter()
        .filter(|(_, n)| matches!(n, Notice::Installed { reused: true, .. }))
        .count()
}
/// One node's requests, until it has none, leaving other nodes' in flight.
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

#[test]
fn a_reply_waits_for_capture_upload_and_check_and_commits_batch_into_one_file() -> Result {
    let mut c = Cluster::new();
    let mut r = Schedule::seeded(1);
    owner(&mut c, 1, &mut r)?;
    call(&mut c, 1, A, 1, true)?;
    call(&mut c, 1, A, 2, true)?;
    assert!(uploads(&c, 1).is_empty(), "nothing is captured yet");
    assert!(
        !c.stored
            .iter()
            .any(|(_, n)| matches!(n, Notice::Bound { .. })),
        "a reply can only be tied to a file once the file exists"
    );
    capture(&mut c, 1)?;
    let (id, key) = uploads(&c, 1).remove(0);
    assert_eq!(key, "actors/account-42/e1/2");
    assert!(c.coverage.contains("a file batched several commits"));
    // Commits made during the upload go into the next file.
    call(&mut c, 1, A, 3, true)?;
    assert_eq!(reply(&c, 1), None);
    roundtrip(&mut c, id)?;
    assert_eq!(
        reply(&c, 1),
        None,
        "stored, but the ownership check has not passed"
    );
    c.drain(&mut r)?;
    assert_eq!(reply(&c, 1), Some(vec![1]));
    assert_eq!(reply(&c, 2), Some(vec![1, 2]));
    assert_eq!(reply(&c, 3), Some(vec![1, 2, 3]));
    Ok(())
}

#[test]
fn f1_crash_while_a_handler_runs_leaves_no_trace_of_it() -> Result {
    let mut c = Cluster::new();
    let mut r = Schedule::seeded(1);
    owner(&mut c, 1, &mut r)?;
    call(&mut c, 1, A, 1, true)?;
    c.drain(&mut r)?;
    invoke(&mut c, 1, 2, true)?;
    c.step(Step::Begin(2))?;
    c.step(Step::Spill(2))?;
    // A capture during the handler copies none of its spilled pages.
    c.step(Step::Capture(1, A.into(), true))?;
    c.drain(&mut r)?;
    c.step(Step::Crash(1))?;
    takeover(&mut c, 2, &mut r)?;
    assert_eq!(c.view(2, A), Some([1].as_slice()));
    assert_eq!(reply(&c, 2), None);
    Ok(())
}

#[test]
fn f1_a_failed_handler_rolls_back_and_the_caller_gets_an_error() -> Result {
    let mut c = Cluster::new();
    let mut r = Schedule::seeded(1);
    owner(&mut c, 1, &mut r)?;
    invoke(&mut c, 1, 1, true)?;
    c.step(Step::Begin(1))?;
    c.step(Step::Spill(1))?;
    c.step(Step::Abort(1))?;
    assert!(c.audit.call(1).unwrap().failed());
    assert_eq!(c.status(1, A).committed_seq, 0);
    call(&mut c, 1, A, 2, true)?;
    c.drain(&mut r)?;
    assert_eq!(reply(&c, 2), Some(vec![2]));
    Ok(())
}

#[test]
fn f1_a_committed_handler_that_spilled_keeps_all_of_its_changes() -> Result {
    let mut c = Cluster::new();
    let mut r = Schedule::seeded(1);
    owner(&mut c, 1, &mut r)?;
    invoke(&mut c, 1, 1, true)?;
    c.step(Step::Begin(1))?;
    c.step(Step::Spill(1))?;
    capture(&mut c, 1)?;
    c.step(Step::Handle(1))?;
    c.drain(&mut r)?;
    assert_eq!(reply(&c, 1), Some(vec![1]));
    c.step(Step::Crash(1))?;
    takeover(&mut c, 2, &mut r)?;
    assert_eq!(c.view(2, A), Some([1].as_slice()));
    Ok(())
}

#[test]
fn f2_crash_after_commit_before_upload_loses_the_write_and_its_reply_never_left() -> Result {
    let mut c = Cluster::new();
    let mut r = Schedule::seeded(1);
    owner(&mut c, 1, &mut r)?;
    call(&mut c, 1, A, 1, true)?;
    c.drain(&mut r)?;
    call(&mut c, 1, A, 2, true)?;
    c.step(Step::Crash(1))?;
    takeover(&mut c, 2, &mut r)?;
    assert_eq!(c.view(2, A), Some([1].as_slice()));
    assert_eq!(reply(&c, 2), None);
    Ok(())
}

#[test]
fn f2_a_built_file_that_never_lands_is_not_durable() -> Result {
    let mut c = Cluster::new();
    let mut r = Schedule::seeded(1);
    owner(&mut c, 1, &mut r)?;
    call(&mut c, 1, A, 1, true)?;
    capture(&mut c, 1)?;
    let lost = upload(&c, 1);
    c.step(Step::Crash(1))?;
    c.step(Step::Drop(lost))?;
    takeover(&mut c, 2, &mut r)?;
    assert_eq!(c.view(2, A), Some([].as_slice()));
    assert_eq!(reply(&c, 1), None);
    Ok(())
}

#[test]
fn f3_crash_after_upload_before_reply_keeps_the_write_and_sends_no_reply() -> Result {
    let mut c = Cluster::new();
    let mut r = Schedule::seeded(1);
    owner(&mut c, 1, &mut r)?;
    call(&mut c, 1, A, 1, true)?;
    capture(&mut c, 1)?;
    c.step(Step::Apply(upload(&c, 1)))?;
    c.step(Step::Crash(1))?;
    takeover(&mut c, 2, &mut r)?;
    assert_eq!(c.view(2, A), Some([1].as_slice()));
    assert_eq!(reply(&c, 1), None);
    Ok(())
}

#[test]
fn f3_a_file_that_lands_after_its_sender_died_counts_if_it_lands_before_the_listing() -> Result {
    let mut c = Cluster::new();
    let mut r = Schedule::seeded(1);
    owner(&mut c, 1, &mut r)?;
    call(&mut c, 1, A, 1, true)?;
    capture(&mut c, 1)?;
    let late = upload(&c, 1);
    c.step(Step::Crash(1))?;
    c.step(Step::Apply(late))?;
    takeover(&mut c, 2, &mut r)?;
    assert_eq!(c.view(2, A), Some([1].as_slice()));
    Ok(())
}

#[test]
fn f4_a_failed_upload_retries_after_a_backoff_and_the_reply_waits() -> Result {
    let mut c = Cluster::new();
    let mut r = Schedule::seeded(1);
    owner(&mut c, 1, &mut r)?;
    call(&mut c, 1, A, 1, true)?;
    capture(&mut c, 1)?;
    for _ in 0..4 {
        c.step(Step::Drop(upload(&c, 1)))?;
        assert_eq!(reply(&c, 1), None);
        assert!(
            uploads(&c, 1).is_empty(),
            "nothing is sent during a backoff"
        );
        assert_eq!(c.status(1, A).durable_txid, 1);
        next_timer(&mut c, 1)?;
    }
    assert!(c.coverage.contains("failed upload retried"));
    c.drain(&mut r)?;
    assert_eq!(c.status(1, A).durable_txid, 2);
    assert_eq!(reply(&c, 1), Some(vec![1]));
    Ok(())
}

#[test]
fn f5_a_corrupted_upload_leaves_nothing_and_the_retry_sends_the_same_bytes() -> Result {
    let mut c = Cluster::new();
    let mut r = Schedule::seeded(1);
    owner(&mut c, 1, &mut r)?;
    call(&mut c, 1, A, 1, true)?;
    capture(&mut c, 1)?;
    let id = upload(&c, 1);
    c.step(Step::Corrupt(id))?;
    roundtrip(&mut c, id)?;
    assert_eq!(c.epoch_history(A, 1)?, Some(vec![]), "S3 refuses it");
    assert_eq!(reply(&c, 1), None);
    next_timer(&mut c, 1)?;
    c.drain(&mut r)?;
    assert_eq!(c.epoch_history(A, 1)?, Some(vec![1]));
    assert_eq!(reply(&c, 1), Some(vec![1]));
    Ok(())
}

/// The LTX header's timestamp, by its offset in the format.
fn timestamp_of(file: &[u8]) -> u64 {
    u64::from_be_bytes(file[32..40].try_into().unwrap())
}
fn stored_timestamp(c: &Cluster, key: &str) -> u64 {
    let (_, bytes) = c.stored_objects(key).next().unwrap();
    timestamp_of(bytes)
}

#[test]
fn a_file_is_stamped_by_the_nodes_clock_and_a_retry_does_not_stamp_it_again() -> Result {
    let mut c = Cluster::new();
    let mut r = Schedule::seeded(1);
    owner(&mut c, 1, &mut r)?;
    let first = stored_timestamp(&c, "actors/account-42/e1/1.snapshot");

    // Time moves on by exactly this much, and so does the stamp.
    c.step(Step::Advance(1234))?;
    call(&mut c, 1, A, 1, true)?;
    capture(&mut c, 1)?;
    let id = upload(&c, 1);
    let sent = uploads(&c, 1)[0].1.clone();
    c.step(Step::Corrupt(id))?;
    roundtrip(&mut c, id)?;
    assert_eq!(c.epoch_history(A, 1)?, Some(vec![]), "S3 refuses it");

    // The retry happens later, and sends the file as it was built.
    next_timer(&mut c, 1)?;
    c.drain(&mut r)?;
    assert_eq!(stored_timestamp(&c, &sent), first + 1234);

    // A node's own wall clock is the one that counts.
    c.step(Step::SkewWall(1, 5000))?;
    call(&mut c, 1, A, 2, true)?;
    let before = c.stored_objects("actors/").count();
    capture(&mut c, 1)?;
    let sent = uploads(&c, 1)[0].1.clone();
    c.drain(&mut r)?;
    assert!(c.stored_objects("actors/").count() > before);
    assert!(stored_timestamp(&c, &sent) >= first + 1234 + 5000);
    Ok(())
}

#[test]
fn f5_a_lost_response_is_settled_by_reading_the_object_back() -> Result {
    let mut c = Cluster::new();
    let mut r = Schedule::seeded(1);
    owner(&mut c, 1, &mut r)?;
    call(&mut c, 1, A, 1, true)?;
    capture(&mut c, 1)?;
    let id = upload(&c, 1);
    c.step(Step::Apply(id))?;
    c.step(Step::Lose(id))?;
    next_timer(&mut c, 1)?;
    // The retry finds the object there, compares it, and counts it as stored.
    store(&mut c, 1)?;
    assert_eq!(
        c.status(1, A).durable_txid,
        1,
        "a conflict alone proves nothing"
    );
    c.drain(&mut r)?;
    assert!(c.coverage.contains("lost upload response read back"));
    assert_eq!(c.status(1, A).durable_txid, 2);
    assert_eq!(reply(&c, 1), Some(vec![1]));
    Ok(())
}

#[test]
fn an_upload_that_timed_out_can_still_land_and_changes_nothing() -> Result {
    let mut c = Cluster::new();
    let mut r = Schedule::seeded(1);
    owner(&mut c, 1, &mut r)?;
    call(&mut c, 1, A, 1, true)?;
    capture(&mut c, 1)?;
    let first = upload(&c, 1);
    c.step(Step::Advance(REQUEST_MS))?;
    c.step(Step::Timer(1))?;
    // The first attempt is still on its way, and the core has given up on it.
    next_timer(&mut c, 1)?;
    let second = uploads(&c, 1)
        .into_iter()
        .find(|(id, _)| *id != first)
        .ok_or("no retry")?
        .0;
    roundtrip(&mut c, second)?;
    assert_eq!(c.status(1, A).durable_txid, 2);
    roundtrip(&mut c, first)?;
    c.drain(&mut r)?;
    assert_eq!(reply(&c, 1), Some(vec![1]));
    Ok(())
}

#[test]
fn giving_up_on_an_upload_leaves_it_in_the_network_and_a_retry_needs_no_clock_move() -> Result {
    let mut c = Cluster::new();
    let mut r = Schedule::seeded(1);
    c.step(Step::Configure(Tuning::MODEL))?;
    owner(&mut c, 1, &mut r)?;
    call(&mut c, 1, A, 1, true)?;
    capture(&mut c, 1)?;
    let first = upload(&c, 1);
    c.step(Step::Timeout(first))?;
    assert!(c.status(1, A).retry_due);
    c.step(Step::Timer(1))?;
    let all = uploads(&c, 1);
    assert_eq!(all.len(), 2, "both attempts are out: {all:?}");

    c.step(Step::Apply(first))?;
    assert!(c.step(Step::Timeout(first)).is_err(), "it has an answer");
    let second = all.iter().map(|(id, _)| *id).find(|id| *id != first);
    roundtrip(&mut c, second.ok_or("no second attempt")?)?;
    only(&mut c, 1)?;
    assert_eq!(reply(&c, 1), Some(vec![1]));
    Ok(())
}

#[test]
fn a_run_following_a_model_can_claim_from_a_live_owner() -> Result {
    let mut c = Cluster::new();
    let mut r = Schedule::seeded(1);
    c.step(Step::Configure(Tuning::MODEL))?;
    owner(&mut c, 1, &mut r)?;
    boot(&mut c, 2, &mut r)?;
    c.step(Step::Claim(2, A.into()))?;
    only(&mut c, 2)?;
    assert_eq!(c.activation(2, A).map(|a| a.epoch), Some(2));
    assert!(c.live(1), "the old owner has not noticed");
    Ok(())
}

#[test]
fn f6_a_replaced_owner_keeps_writing_and_no_restore_reads_it() -> Result {
    let mut c = Cluster::new();
    let mut r = Schedule::seeded(1);
    owner(&mut c, 1, &mut r)?;
    call(&mut c, 1, A, 1, true)?;
    c.drain(&mut r)?;
    c.step(Step::Pause(1))?;
    takeover(&mut c, 2, &mut r)?;
    assert_eq!(c.view(2, A), Some([1].as_slice()));
    c.step(Step::Resume(1))?;
    // The old owner still thinks it owns the actor, and writes to its old epoch.
    call(&mut c, 1, A, 2, true)?;
    capture(&mut c, 1)?;
    let (late, key) = uploads(&c, 1).remove(0);
    assert_eq!(key, "actors/account-42/e1/3", "it lands in its own epoch");
    roundtrip(&mut c, late)?;
    assert!(c.coverage.contains("upload landed after a newer claim"));
    c.drain(&mut r)?;
    assert_eq!(reply(&c, 2), None, "the ownership check stops its reply");
    assert!(c.view(1, A).is_none());
    // A later restore reads only the new epoch.
    c.step(Step::Crash(2))?;
    takeover(&mut c, 3, &mut r)?;
    assert_eq!(c.view(3, A), Some([1].as_slice()));
    Ok(())
}

#[test]
fn f7_a_new_owner_dies_before_its_snapshot_so_the_next_uses_the_older_epoch() -> Result {
    let mut c = Cluster::new();
    let mut r = Schedule::seeded(1);
    owner(&mut c, 1, &mut r)?;
    call(&mut c, 1, A, 1, true)?;
    c.drain(&mut r)?;
    // Node 2 claims and restores, but its TXID 1 never lands.
    c.step(Step::Pause(1))?;
    c.step(Step::Advance(LEASE_MS + 1))?;
    boot(&mut c, 2, &mut r)?;
    c.step(Step::Claim(2, A.into()))?;
    while c.view(2, A).is_none() {
        let step = c
            .io_steps()
            .into_iter()
            .find(|s| matches!(s, Step::Apply(i) | Step::Deliver(i) if i.process().node == 2))
            .ok_or("restore stalled")?;
        c.step(step)?;
    }
    c.step(Step::Drop(upload(&c, 2)))?;
    c.step(Step::Crash(2))?;
    // Node 1 was only paused. Its file lands after epoch 2 began.
    c.step(Step::Resume(1))?;
    call(&mut c, 1, A, 2, true)?;
    capture(&mut c, 1)?;
    store(&mut c, 1)?;
    // Node 3 uses epoch 1, including that late file. The write's caller never had
    // a reply, and guarantee 3 allows either outcome for it.
    c.step(Step::Pause(1))?;
    takeover(&mut c, 3, &mut r)?;
    assert_eq!(c.view(3, A), Some([1, 2].as_slice()));
    assert!(c.coverage.contains("restore skipped an empty epoch"));
    assert_eq!(reply(&c, 2), None);
    Ok(())
}

#[test]
fn f8_power_loss_never_trusts_local_files() -> Result {
    let mut c = Cluster::new();
    let mut r = Schedule::seeded(1);
    owner(&mut c, 1, &mut r)?;
    call(&mut c, 1, A, 1, true)?;
    c.drain(&mut r)?;
    call(&mut c, 1, A, 2, true)?;
    c.step(Step::PowerLoss(1, 1))?;
    c.step(Step::Advance(LEASE_MS + 1))?;
    boot(&mut c, 1, &mut r)?;
    activate(&mut c, 1, A, &mut r)?;
    assert_eq!(c.view(1, A), Some([1].as_slice()));
    assert_eq!(reuses(&c), 0, "a restart must never reuse the local file");
    assert!(c.coverage.contains("restored after power loss"));
    Ok(())
}

fn evicted(c: &mut Cluster, r: &mut Schedule) -> Result {
    owner(c, 1, r)?;
    call(c, 1, A, 1, true)?;
    c.drain(r)?;
    c.step(Step::Close(1, A.into()))?;
    assert!(c.view(1, A).is_none(), "closing stops new handlers");
    c.drain(r)?;
    c.step(Step::Evict(1, A.into()))?;
    assert!(
        c.notices
            .iter()
            .any(|(_, e)| matches!(e, Effect::Evicted(_)))
    );
    Ok(())
}

#[test]
fn an_evicted_actor_comes_back_from_its_local_file_at_the_next_epoch() -> Result {
    let mut c = Cluster::new();
    let mut r = Schedule::seeded(1);
    evicted(&mut c, &mut r)?;
    // The node stayed the owner, so it needs no lease expiry to claim again.
    c.step(Step::Claim(1, A.into()))?;
    c.drain(&mut r)?;
    assert_eq!(reuses(&c), 1);
    assert_eq!(c.view(1, A), Some([1].as_slice()));
    assert_eq!(c.activation(1, A).unwrap().epoch, 2);
    call(&mut c, 1, A, 2, true)?;
    c.drain(&mut r)?;
    assert_eq!(reply(&c, 2), Some(vec![1, 2]));
    // The next node restores all of it from the bucket.
    c.step(Step::Crash(1))?;
    takeover(&mut c, 2, &mut r)?;
    assert_eq!(c.view(2, A), Some([1, 2].as_slice()));
    Ok(())
}

#[test]
fn another_owner_since_the_eviction_forces_a_restore() -> Result {
    let mut c = Cluster::new();
    let mut r = Schedule::seeded(1);
    evicted(&mut c, &mut r)?;
    c.step(Step::Pause(1))?;
    takeover(&mut c, 2, &mut r)?;
    call(&mut c, 2, A, 2, true)?;
    c.drain(&mut r)?;
    // Node 2 gives the actor up. Node 1 still has its old file and its marker.
    leave(&mut c, 2, A, &mut r)?;
    // Node 1's clock lags, so it stays live and still has its marker when it claims.
    c.step(Step::Resume(1))?;
    c.step(Step::SkewWall(1, -i64::try_from(LEASE_MS + 2).unwrap()))?;
    activate(&mut c, 1, A, &mut r)?;
    assert_eq!(c.activation(1, A).unwrap().epoch, 3);
    assert_eq!(reuses(&c), 0);
    assert_eq!(c.view(1, A), Some([1, 2].as_slice()));
    Ok(())
}

/// A kept local file whose schema changed where it lay is damage when the reuse opens it, as a read that meets it is
/// (v2's own patch, decision 188): the reuse fails as the disk's, which says nothing of what the actor holds, and the
/// next claim restores the actor from the bucket and serves it.
#[test]
fn a_reused_file_whose_schema_reads_corrupt_is_damage_and_restores_from_the_bucket() -> Result {
    let mut c = Cluster::new();
    let mut r = Schedule::seeded(1);
    evicted(&mut c, &mut r)?;
    // The kept file's schema loses the bracket that opens its table's columns, so SQLite reads it as malformed.
    c.step(Step::CorruptDiskBytes(1, b"_temperd_kv(".to_vec()))?;
    assert!(
        c.disk_changed(1),
        "the flip landed in the kept database file"
    );
    c.step(Step::Claim(1, A.into()))?;
    c.drain(&mut r)?;
    let failed: Vec<(FailureKind, String)> = c
        .stored
        .iter()
        .filter_map(|(_, n)| match n {
            Notice::Failed { reason, .. } => Some((reason.kind, reason.said.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(reuses(&c), 0, "the kept file did not open");
    assert!(
        matches!(failed.as_slice(), [(FailureKind::DiskRefused, _)]),
        "the reuse failed once, as damage: {failed:?}"
    );
    activate(&mut c, 1, A, &mut r)?;
    assert_eq!(c.view(1, A), Some([1].as_slice()));
    call(&mut c, 1, A, 2, true)?;
    c.drain(&mut r)?;
    assert_eq!(reply(&c, 2), Some(vec![1, 2]));
    Ok(())
}

#[test]
fn a_restart_after_an_eviction_forces_a_restore() -> Result {
    let mut c = Cluster::new();
    let mut r = Schedule::seeded(1);
    evicted(&mut c, &mut r)?;
    c.step(Step::PowerLoss(1, 0))?;
    c.step(Step::Advance(LEASE_MS + 1))?;
    boot(&mut c, 1, &mut r)?;
    activate(&mut c, 1, A, &mut r)?;
    assert_eq!(reuses(&c), 0);
    assert_eq!(c.view(1, A), Some([1].as_slice()));
    Ok(())
}

#[test]
fn a_handoff_stores_a_final_snapshot_then_gives_up_ownership() -> Result {
    let mut c = Cluster::new();
    let mut r = Schedule::seeded(1);
    owner(&mut c, 1, &mut r)?;
    call(&mut c, 1, A, 1, true)?;
    c.drain(&mut r)?;
    c.step(Step::Close(1, A.into()))?;
    assert!(
        c.step(Step::Handoff(1, A.into())).is_err(),
        "not stored yet"
    );
    c.trace.pop();
    c.drain(&mut r)?;
    c.step(Step::Handoff(1, A.into()))?;
    c.drain(&mut r)?;
    assert!(
        c.notices
            .iter()
            .any(|(_, e)| matches!(e, Effect::HandedOff(_)))
    );
    // The record names nobody, so another node can claim with no wait.
    boot(&mut c, 2, &mut r)?;
    activate(&mut c, 2, A, &mut r)?;
    assert_eq!(c.view(2, A), Some([1].as_slice()));
    Ok(())
}

#[test]
fn an_actor_with_a_reply_held_cannot_close() -> Result {
    let mut c = Cluster::new();
    let mut r = Schedule::seeded(1);
    owner(&mut c, 1, &mut r)?;
    call(&mut c, 1, A, 1, true)?;
    assert!(c.step(Step::Close(1, A.into())).is_err());
    Ok(())
}

#[test]
fn an_older_epoch_with_more_files_does_not_win_the_restore() -> Result {
    let mut c = Cluster::new();
    let mut r = Schedule::seeded(1);
    owner(&mut c, 1, &mut r)?;
    for id in 1..=2 {
        call(&mut c, 1, A, id, true)?;
        c.drain(&mut r)?;
    }
    c.step(Step::Pause(1))?;
    takeover(&mut c, 2, &mut r)?;
    // Epoch 2 has one file. Node 1 wakes and gives epoch 1 a fourth.
    c.step(Step::Resume(1))?;
    call(&mut c, 1, A, 3, true)?;
    capture(&mut c, 1)?;
    store(&mut c, 1)?;
    c.step(Step::Crash(2))?;
    c.step(Step::Pause(1))?;
    takeover(&mut c, 3, &mut r)?;
    assert_eq!(c.view(3, A), Some([1, 2].as_slice()));
    assert_eq!(reply(&c, 3), None);
    let plan = c.stored.iter().rev().find_map(|(_, n)| match n {
        Notice::Installed { plan, .. } => plan.clone(),
        _ => None,
    });
    assert_eq!(plan.unwrap().epoch, 2);
    Ok(())
}

#[test]
fn a_restore_downloads_one_snapshot_and_the_files_after_it() -> Result {
    let mut c = Cluster::new();
    let mut r = Schedule::seeded(1);
    c.step(Step::Configure(Tuning {
        snapshot_files: 2,
        snapshot_bytes: 1 << 20,
        checkpoint_pages: 1000,
        instant_retries: false,
        peers_look_dead: false,
        ..Tuning::MODEL
    }))?;
    owner(&mut c, 1, &mut r)?;
    for id in 1..=5 {
        call(&mut c, 1, A, id, true)?;
        c.drain(&mut r)?;
    }
    let names: Vec<_> = c
        .stored
        .iter()
        .filter_map(|(_, n)| match n {
            Notice::Built { name, .. } => Some((name.txid, name.snapshot)),
            _ => None,
        })
        .collect();
    assert_eq!(
        names,
        [
            (1, true),
            (2, false),
            (3, false),
            (4, true),
            (5, false),
            (6, false)
        ],
        "a snapshot after every 2 change files"
    );
    c.step(Step::Crash(1))?;
    takeover(&mut c, 2, &mut r)?;
    assert_eq!(c.view(2, A), Some([1, 2, 3, 4, 5].as_slice()));
    let plan = c.stored.iter().rev().find_map(|(_, n)| match n {
        Notice::Installed { plan, .. } => plan.clone(),
        _ => None,
    });
    let txids: Vec<u64> = plan.unwrap().objects.iter().map(|n| n.txid).collect();
    assert_eq!(txids, [4, 5, 6]);
    assert!(c.coverage.contains("restored from a later snapshot"));
    Ok(())
}

#[test]
fn a_listing_that_shows_a_later_file_but_not_an_earlier_one_stops_at_the_gap() -> Result {
    let mut c = Cluster::new();
    let mut r = Schedule::seeded(1);
    owner(&mut c, 1, &mut r)?;
    c.step(Step::Pause(1))?;
    c.step(Step::Advance(LEASE_MS + 1))?;
    boot(&mut c, 2, &mut r)?;
    c.step(Step::Claim(2, A.into()))?;
    // Claim and start listing.
    let listing = loop {
        let list = c
            .operations()
            .find(|(id, op, _)| id.process().node == 2 && matches!(op, Operation::List { .. }));
        if let Some((id, _, _)) = list {
            break id;
        }
        let step = c
            .io_steps()
            .into_iter()
            .find(|s| matches!(s, Step::Apply(i) | Step::Deliver(i) if i.process().node == 2))
            .ok_or("the claim stalled")?;
        c.step(step)?;
    };
    // Node 1 wakes and keeps writing while the listing runs. TXIDs 2 and 3 both land,
    // and their replies stay held because the check on node 1 is never delivered.
    c.step(Step::Resume(1))?;
    for id in 1..=2 {
        call(&mut c, 1, A, id, true)?;
        capture(&mut c, 1)?;
        store(&mut c, 1)?;
    }
    // TXID 2 landed just after the page it would have been on, and TXID 3 just before.
    c.step(Step::ApplyHiding(
        listing,
        vec!["actors/account-42/e1/2".into()],
    ))?;
    c.step(Step::Deliver(listing))?;
    only(&mut c, 2)?;
    assert!(c.coverage.contains("listing with a gap"));
    assert_eq!(
        c.view(2, A),
        Some([].as_slice()),
        "TXID 3 was listed, but nothing after a gap may be applied"
    );
    assert_eq!(reply(&c, 1), None);
    assert_eq!(reply(&c, 2), None);
    Ok(())
}

#[test]
fn hiding_an_object_that_landed_before_the_listing_began_is_not_a_real_schedule() -> Result {
    let mut c = Cluster::new();
    let mut r = Schedule::seeded(1);
    owner(&mut c, 1, &mut r)?;
    call(&mut c, 1, A, 1, true)?;
    c.drain(&mut r)?;
    c.step(Step::Advance(LEASE_MS + 1))?;
    boot(&mut c, 2, &mut r)?;
    c.step(Step::Claim(2, A.into()))?;
    let listing = loop {
        let list = c
            .operations()
            .find(|(id, op, _)| id.process().node == 2 && matches!(op, Operation::List { .. }));
        if let Some((id, _, _)) = list {
            break id;
        }
        let step = c
            .io_steps()
            .into_iter()
            .find(|s| matches!(s, Step::Apply(i) | Step::Deliver(i) if i.process().node == 2))
            .ok_or("the claim stalled")?;
        c.step(step)?;
    };
    let hidden = vec!["actors/account-42/e1/2".to_string()];
    assert!(c.step(Step::ApplyHiding(listing, hidden)).is_err());
    Ok(())
}

#[test]
fn checkpoints_and_log_resets_lose_nothing_across_a_long_run() -> Result {
    let mut c = Cluster::new();
    let mut r = Schedule::seeded(1);
    owner(&mut c, 1, &mut r)?;
    for id in 1..=12u64 {
        call(&mut c, 1, A, id, id % 3 != 0)?;
        c.step(Step::CaptureRelease(1, A.into()))?;
        // Fully checkpointed and no reader: the next commit restarts the log.
        call(&mut c, 1, A, id + 100, true)?;
        c.step(Step::CaptureAcquire(1, A.into()))?;
        c.step(Step::CapturePass(1, A.into(), false))?;
        c.step(Step::Checkpoint(1, A.into()))?;
        c.drain(&mut r)?;
    }
    assert!(c.coverage.contains("the log was reset"));
    let local = c.view(1, A).unwrap().to_vec();
    assert_eq!(local.len(), 20);
    c.step(Step::Crash(1))?;
    takeover(&mut c, 2, &mut r)?;
    assert_eq!(c.view(2, A), Some(local.as_slice()));
    Ok(())
}

#[test]
fn two_actors_on_one_node_do_not_share_anything() -> Result {
    let mut c = Cluster::new();
    let mut r = Schedule::seeded(1);
    owner(&mut c, 1, &mut r)?;
    activate(&mut c, 1, "orders/7", &mut r)?;
    call(&mut c, 1, A, 1, true)?;
    call(&mut c, 1, "orders/7", 2, true)?;
    c.drain(&mut r)?;
    assert_eq!(c.view(1, A), Some([1].as_slice()));
    assert_eq!(c.view(1, "orders/7"), Some([2].as_slice()));
    assert_eq!(reply(&c, 2), Some(vec![2]));
    Ok(())
}

#[test]
fn a_handoff_race_serves_the_final_snapshot_with_the_history_in_it() -> Result {
    let mut c = Cluster::new();
    let mut r = Schedule::seeded(3);
    owner(&mut c, 1, &mut r)?;
    call(&mut c, 1, A, 1, true)?;
    c.drain(&mut r)?;
    leave(&mut c, 1, A, &mut r)?;
    boot(&mut c, 2, &mut r)?;
    activate(&mut c, 2, A, &mut r)?;
    assert_eq!(c.view(2, A), Some([1].as_slice()));
    let plan = c.stored.iter().rev().find_map(|(_, n)| match n {
        Notice::Installed { plan, .. } => plan.clone(),
        _ => None,
    });
    assert_eq!(plan.unwrap().objects.len(), 1, "only the final snapshot");
    Ok(())
}

// ---- The audit, on what real storage cannot be made to do by a schedule alone. ----

#[test]
fn a_rolled_back_call_cannot_be_handled_again() -> Result {
    let mut c = Cluster::new();
    let mut r = Schedule::seeded(1);
    owner(&mut c, 1, &mut r)?;
    invoke(&mut c, 1, 1, true)?;
    c.step(Step::Begin(1))?;
    c.step(Step::Abort(1))?;
    assert!(c.step(Step::Handle(1)).is_err());
    Ok(())
}

#[test]
fn only_one_handler_runs_at_a_time() -> Result {
    let mut c = Cluster::new();
    let mut r = Schedule::seeded(1);
    owner(&mut c, 1, &mut r)?;
    invoke(&mut c, 1, 1, true)?;
    invoke(&mut c, 1, 2, true)?;
    c.step(Step::Begin(1))?;
    assert!(c.step(Step::Handle(2)).is_err());
    c.trace.pop();
    assert!(c.step(Step::Begin(2)).is_err());
    c.trace.pop();
    c.step(Step::Handle(1))?;
    c.step(Step::Handle(2))?;
    c.drain(&mut r)?;
    assert_eq!(reply(&c, 2), Some(vec![1, 2]));
    Ok(())
}

#[test]
fn nonstop_writes_report_the_peak_log_size() -> Result {
    // The capturer keeps its read transaction open between passes, and a checkpoint can
    // only copy what it has copied. This measures what that does to the log when a
    // handler commits between every step of the capturer, as fast as the schedule allows.
    let mut c = Cluster::new();
    let mut r = Schedule::seeded(1);
    owner(&mut c, 1, &mut r)?;
    let mut peak = 0;
    let mut pages_at = vec![];
    for id in 1..=40u64 {
        call(&mut c, 1, A, id, true)?;
        c.step(Step::CaptureRelease(1, A.into()))?;
        call(&mut c, 1, A, id + 1000, true)?;
        c.step(Step::CaptureAcquire(1, A.into()))?;
        call(&mut c, 1, A, id + 2000, true)?;
        c.step(Step::CapturePass(1, A.into(), false))?;
        c.step(Step::Checkpoint(1, A.into()))?;
        call(&mut c, 1, A, id + 3000, true)?;
        peak = peak.max(c.log_bytes(1, A));
        if id % 50 == 0 {
            pages_at.push((id, c.log_bytes(1, A)));
        }
        c.drain(&mut r)?;
    }
    println!("peak log size under nonstop writes: {peak} bytes; {pages_at:?}");
    println!("change files: {:?}", c.stored_files()?);
    assert!(peak > 0);
    Ok(())
}

// A handler spills onto a log a checkpoint copied whole, so SQLite resets it, and the capturer reads twice under
// that handler. The writer's count of committed frames is the old log's, so neither read may hold the new log to it
// (storm seed 1499; t-v2-capture-check-false-alarm-after-log-reset).
#[test]
fn reads_under_a_handler_that_spilled_onto_a_reset_log_are_not_damage() -> Result {
    let mut c = Cluster::new();
    temperd_dst::scenarios::spill_onto_a_reset_log(&mut c)
}

// The startup check's stops, which storms never reach now that a failed request is asked again: a refusal for good
// stops the start with what the store said, and so does a store that answers wrongly (storm.rs `NEVER_TAKEN`).
#[test]
fn a_start_stops_when_its_store_refuses_a_check_request_for_good() -> Result {
    temperd_dst::scenarios::startup_refused(&mut Cluster::new())
}

#[test]
fn a_start_stops_on_a_foreign_probe_object_or_lease_record() -> Result {
    temperd_dst::scenarios::startup_foreign(&mut Cluster::new())
}

#[test]
fn a_start_whose_store_fails_a_check_request_then_works_goes_live() -> Result {
    temperd_dst::scenarios::startup_recovers(&mut Cluster::new())
}
