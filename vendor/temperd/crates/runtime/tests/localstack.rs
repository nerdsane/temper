//! The whole stack on real threads, through the real `Bucket` adapter and the AWS SDK, against
//! LocalStack. Each section covers what one layer does against the store, and has a control that shows
//! its checks can fail. See `scripts/localstack_tests.py` for how to run these.
//!
//! LocalStack imitates S3, so a pass says nothing certain about AWS.
mod localstack_support;

use localstack_support::{
    ANSWER, Answer, Ask, Cloud, Dir, Kind, Node, now_ms, options, put, spin, starts,
};
use std::time::Duration;
use temper_sdk::determinism::time;
use temperd_execution::{Outcome, RefuseReason};
use temperd_messaging::{NeverRan, SendError};
use temperd_ownership::store::{Condition, Operation, Response};
use temperd_ownership::{Lease, Owner, Process, RENEW_MS, lease_key, owner_key};
use temperd_runtime::Options;
use temperd_storage::ltx::ChangeFile;
use temperd_storage::names::parse_key;

mod common;
use common::Authority;

fn record<T: serde::de::DeserializeOwned>(cloud: &Cloud, key: &str) -> (T, String) {
    let (etag, bytes) = cloud
        .found(key)
        .unwrap_or_else(|| panic!("{key} is missing"));
    (serde_json::from_slice(&bytes).unwrap(), etag)
}

fn owner(cloud: &Cloud, actor: &str) -> Owner {
    record(cloud, &owner_key(actor)).0
}

// ---- Ownership ----

/// A claim stores an owner record, and a start stores the probe's object and a lease, in the forms the
/// core wrote them.
#[test]
fn ownership_a_claim_stores_the_owner_record_and_the_lease() {
    let Some(cloud) = Cloud::new("claim") else {
        return;
    };
    let dir = Dir::new("claim");
    let mut node = Node::start(&cloud, options(1, 1, dir.path("root")));
    node.wait_for_lease();
    node.ok("a", &put("k", b"1"));
    let found = owner(&cloud, "a");
    assert_eq!(
        found,
        Owner {
            holder: Some(Process { node: 1, boot: 1 }),
            epoch: 1
        }
    );
    let (lease, _): (Lease, _) = record(&cloud, &lease_key(1));
    assert_eq!(lease.holder, Process { node: 1, boot: 1 });
    assert_eq!(lease.address, "node-1");
    assert!(cloud.found("probes/1/1").is_some(), "no probe object");
    // A boot number used twice fails the probe's first write: this is what the probe is for.
    node.stop();
    let mut again = Node::start(&cloud, options(1, 1, dir.path("again")));
    again.pause(Duration::from_secs(3));
    let stopped = again
        .stopped
        .clone()
        .expect("a reused boot should stop the node");
    assert!(stopped.1.contains("probe"), "{stopped:?}");
}

/// The lease moves on through conditional writes on the store.
#[test]
fn ownership_the_lease_renews_on_the_store() {
    let Some(cloud) = Cloud::new("renew") else {
        return;
    };
    let dir = Dir::new("renew");
    let mut node = Node::start(&cloud, options(1, 1, dir.path("root")));
    node.wait_for_lease();
    let (first, first_tag): (Lease, _) = record(&cloud, &lease_key(1));
    let start = now_ms();
    node.pause(Duration::from_millis(2 * RENEW_MS + 2_000));
    let end = now_ms();
    let (later, later_tag): (Lease, _) = record(&cloud, &lease_key(1));
    let gap = cloud.longest_renewal_gap(1, start, end);
    println!(
        "revision {} to {}, longest gap {gap} ms, etag {first_tag} to {later_tag}",
        first.revision, later.revision
    );
    assert!(later.revision >= first.revision + 2, "{later:?}");
    assert!(later.expires_ms > first.expires_ms);
    assert_ne!(first_tag, later_tag);
    assert!(gap < u128::from(RENEW_MS) + 2_000, "{gap} ms");
    assert!(node.stopped.is_none(), "{:?}", node.stopped);
}

/// Control: a lease whose renewals never get an answer stops the node, and the check above would see
/// the gap.
#[test]
fn ownership_control_a_held_renewal_stops_the_node() {
    let Some(cloud) = Cloud::new("heldrenew") else {
        return;
    };
    let dir = Dir::new("heldrenew");
    let mut node = Node::start(&cloud, options(1, 1, dir.path("root")));
    node.wait_for_lease();
    let start = now_ms();
    node.recorder.hold("nodes/1.json");
    node.pause(Duration::from_secs(13));
    let end = now_ms();
    let gap = cloud.longest_renewal_gap(1, start, end);
    node.recorder.lift();
    let stopped = node.stopped.clone().expect("the node should have stopped");
    println!(
        "stopped {} ms after the hold: {}",
        stopped.0 - start,
        stopped.1
    );
    assert!(stopped.1.contains("lease"), "{stopped:?}");
    assert!(end - start > 10_000 && gap >= 2_000, "{gap}");
}

/// While the owner lives, another node hears `Moved`. When it dies, the other takes over at the next
/// epoch, once the lease has run out, and finds the answered write.
#[test]
fn ownership_a_second_node_is_routed_then_takes_over_a_dead_owner() {
    let Some(cloud) = Cloud::new("takeover") else {
        return;
    };
    let dir = Dir::new("takeover");
    let mut first = Node::start(&cloud, options(1, 1, dir.path("one")));
    let mut second = Node::start(&cloud, options(2, 1, dir.path("two")));
    first.wait_for_lease();
    second.wait_for_lease();
    first.ok("a", &put("k", b"1"));
    let id = second.send("a", &Ask::Get { key: "k".into() });
    assert_eq!(
        second.answer(id),
        Answer::Refused(RefuseReason::Moved {
            node: 1,
            address: "node-1".into()
        })
    );
    first.stop();
    let killed = now_ms();
    let (lease, _): (Lease, _) = record(&cloud, &lease_key(1));
    assert_eq!(second.get("a", "k"), b"1".to_vec());
    let took = now_ms() - killed;
    println!(
        "taken over {took} ms after the kill, with the old lease having {} ms left in its record",
        lease.expires_ms as i128 - i128::from(temperd_ownership::Now::sample().wall_ms)
    );
    assert_eq!(
        owner(&cloud, "a"),
        Owner {
            holder: Some(Process { node: 2, boot: 1 }),
            epoch: 2
        }
    );
    // Taking over sooner than the lease allows would be the bug: a lease lasts 10 s from its last
    // renewal, and renewals come every 3.3 s.
    assert!(took >= 5_000, "taken over after only {took} ms");
    assert!(second.stopped.is_none());
}

/// The check on a reply reads the owner record. A rival's record means the reply never says Ok, and with
/// no rival the same write says Ok.
#[test]
fn ownership_a_replaced_owner_gets_no_ok_for_a_later_write() {
    let Some(cloud) = Cloud::new("replaced") else {
        return;
    };
    let dir = Dir::new("replaced");
    let mut node = Node::start(&cloud, options(1, 1, dir.path("one")));
    node.wait_for_lease();
    node.ok("a", &put("k", b"1"));
    // The control: with no rival the write says Ok.
    assert_eq!(node.ask("a", &put("k", b"2")), Outcome::Ok(vec![]));

    let (found, tag): (Owner, _) = record(&cloud, &owner_key("a"));
    let rival = Owner {
        holder: Some(Process { node: 2, boot: 1 }),
        epoch: found.epoch + 1,
    };
    let write = Operation::put(
        owner_key("a"),
        Condition::Matches(tag),
        serde_json::to_vec(&rival).unwrap(),
    );
    assert!(matches!(cloud.execute(&write), Response::Stored { .. }));
    let id = node.send("a", &put("k", b"3"));
    let answer = node.answer(id);
    println!("after a rival's record: {answer:?}");
    assert!(
        matches!(answer, Answer::Reply(Outcome::Unknown(_))),
        "{answer:?}"
    );
    assert_eq!(
        owner(&cloud, "a"),
        rival,
        "the fenced node changed the record"
    );
}

/// A real takeover of a node that cannot reach the store: its upload is held, its lease runs out, and
/// another node takes the actor. The late upload lands in the old epoch's folder and changes nothing.
#[test]
fn ownership_a_stale_owners_reply_is_blocked_and_its_late_upload_changes_nothing() {
    let Some(cloud) = Cloud::new("stale") else {
        return;
    };
    let dir = Dir::new("stale");
    let mut first = Node::start(&cloud, options(1, 1, dir.path("one")));
    let mut second = Node::start(&cloud, options(2, 1, dir.path("two")));
    first.wait_for_lease();
    second.wait_for_lease();
    first.ok("a", &put("kept", b"1"));

    first.recorder.hold("PUT ");
    first.recorder.hold("GET ");
    let blocked = first.send("a", &put("blocked", b"never answered"));
    assert_eq!(second.get("a", "kept"), b"1".to_vec());
    second.ok("a", &put("second", b"2"));
    let answer = first.answer_within(blocked, Duration::from_secs(5));
    println!(
        "the stale owner's message heard {answer:?}, its node: {:?}",
        first.stopped
    );
    assert!(
        !matches!(answer, Some(Answer::Reply(Outcome::Ok(_)))),
        "the stale owner answered Ok: {answer:?}"
    );

    // Everything the old node sent now lands.
    let before = cloud.keys("actors/a/");
    first.recorder.lift();
    first.pause(Duration::from_secs(3));
    let after = cloud.keys("actors/a/");
    let late: Vec<_> = after.iter().filter(|k| !before.contains(k)).collect();
    println!("late objects: {late:?}");
    assert_eq!(owner(&cloud, "a").epoch, 2);

    // A third node restores from the newest epoch.
    let actor = ["a".to_owned()];
    second.shut_down(&actor);
    let mut third = Node::start(&cloud, options(3, 1, dir.path("three")));
    assert_eq!(third.get("a", "second"), b"2".to_vec());
    assert_eq!(third.get("a", "kept"), b"1".to_vec());
    assert_eq!(third.get("a", "blocked"), Vec::<u8>::new());
}

// ---- Storage ----

/// A reply waits for its upload. What landed decodes as a change file with the bytes the commit made.
#[test]
fn storage_a_reply_waits_for_its_upload_and_the_file_decodes() {
    let Some(cloud) = Cloud::new("upload") else {
        return;
    };
    let dir = Dir::new("upload");
    let mut node = Node::start(&cloud, options(1, 1, dir.path("root")));
    node.wait_for_lease();
    node.ok("a", &put("first", b"1"));
    node.recorder.hold("PUT actors/a/e");
    let id = node.send("a", &put("second", b"2"));
    // The control: this is what a store that held the file would give, and the reply must wait.
    assert_eq!(
        node.answer_within(id, Duration::from_secs(3)),
        None,
        "a reply left before its file was stored"
    );
    node.recorder.lift();
    assert_eq!(node.answer(id), Answer::Reply(Outcome::Ok(vec![])));

    let keys = cloud.keys("actors/a/e");
    println!("{keys:?}");
    assert!(
        keys.contains(&"actors/a/e1/1.snapshot".to_owned()),
        "{keys:?}"
    );
    assert!(keys.len() >= 2, "{keys:?}");
    for key in keys {
        let (etag, bytes) = cloud.found(&key).unwrap();
        ChangeFile::decode(&bytes).unwrap_or_else(|e| panic!("{key}: {e}"));
        if cloud.kind == Kind::S3 {
            assert!(etag.starts_with('"') && etag.ends_with('"'), "{etag}");
        }
    }
    if cloud.kind == Kind::Postgres {
        println!(
            "ONE CHECK NOT CARRIED OVER to Postgres: that each tag is quoted, as S3 writes it"
        );
    }
    assert!(
        cloud.log().iter().all(|r| r.status != Some(500)),
        "the server failed a request"
    );
}

fn write_rows(node: &mut Node, actor: &str, rows: u64) {
    let mut batch = vec![];
    for i in 0..rows {
        batch.push(node.send(actor, &put(format!("k{i}"), &i.to_be_bytes())));
        if batch.len() == 32 {
            for id in batch.drain(..) {
                assert_eq!(node.answer(id), Answer::Reply(Outcome::Ok(vec![])));
            }
        }
    }
    for id in batch {
        assert_eq!(node.answer(id), Answer::Reply(Outcome::Ok(vec![])));
    }
}

fn read_rows(node: &mut Node, actor: &str, rows: u64) {
    for i in 0..rows {
        assert_eq!(
            node.get(actor, &format!("k{i}")),
            i.to_be_bytes().to_vec(),
            "row {i} of {actor}"
        );
    }
}

/// A handoff, then a restore on another node. The new owner's snapshot lands before its first reply.
#[test]
fn storage_restore_on_another_node_with_a_snapshot_before_the_first_reply() {
    let Some(cloud) = Cloud::new("restore") else {
        return;
    };
    let dir = Dir::new("restore");
    let mut first = Node::start(&cloud, options(1, 1, dir.path("one")));
    first.wait_for_lease();
    write_rows(&mut first, "a", 400);
    let files_before = cloud.keys("actors/a/e1/").len();
    first.shut_down(&["a".to_owned()]);
    assert_eq!(owner(&cloud, "a").holder, None);

    let mut second = Node::start(&cloud, options(2, 1, dir.path("two")));
    second.wait_for_lease();
    // The control: with its snapshot held, the first reply must not leave.
    second.recorder.hold("PUT actors/a/e2/1.snapshot");
    let id = second.send("a", &Ask::Get { key: "k399".into() });
    assert_eq!(
        second.answer_within(id, Duration::from_secs(3)),
        None,
        "a reply left before the new owner's snapshot was stored"
    );
    assert_eq!(cloud.found("actors/a/e2/1.snapshot"), None);
    second.recorder.lift();
    assert_eq!(
        second.answer(id),
        Answer::Reply(Outcome::Ok(399_u64.to_be_bytes().to_vec()))
    );
    assert!(cloud.found("actors/a/e2/1.snapshot").is_some());
    read_rows(&mut second, "a", 400);
    println!("{files_before} files in epoch 1, restored all 400 rows");
}

/// A kill, with no handoff. The same answered writes are there on another node.
#[test]
fn storage_restore_after_a_kill_keeps_every_answered_write() {
    let Some(cloud) = Cloud::new("killrestore") else {
        return;
    };
    let dir = Dir::new("killrestore");
    let mut first = Node::start(&cloud, options(1, 1, dir.path("one")));
    first.wait_for_lease();
    write_rows(&mut first, "a", 300);
    first.stop();
    let mut second = Node::start(&cloud, options(2, 1, dir.path("two")));
    second.wait_for_lease();
    read_rows(&mut second, "a", 300);
    assert_eq!(owner(&cloud, "a").epoch, 2);
}

/// Control for restores: a stored file with a flipped byte is not applied quietly. The check above would
/// see a row go wrong if it were.
#[test]
fn storage_control_a_damaged_file_is_not_restored() {
    let Some(cloud) = Cloud::new("damaged") else {
        return;
    };
    let dir = Dir::new("damaged");
    let mut first = Node::start(&cloud, options(1, 1, dir.path("one")));
    first.wait_for_lease();
    write_rows(&mut first, "a", 8);
    first.shut_down(&["a".to_owned()]);
    let keys = cloud.keys("actors/a/e1/");
    let newest = keys
        .iter()
        .max_by_key(|k| parse_key("a", k).unwrap().txid)
        .unwrap()
        .clone();
    let (etag, mut bytes) = cloud.found(&newest).unwrap();
    let middle = bytes.len() / 2;
    bytes[middle] ^= 0xFF;
    let damage = Operation::put(&newest, Condition::Matches(etag), bytes);
    assert!(matches!(cloud.execute(&damage), Response::Stored { .. }));

    let mut second = Node::start(&cloud, options(2, 1, dir.path("two")));
    second.wait_for_lease();
    let id = second.send("a", &Ask::Get { key: "k7".into() });
    let answer = second.answer(id);
    println!("damaged {newest}: {answer:?}, node: {:?}", second.stopped);
    assert!(
        !matches!(answer, Answer::Reply(Outcome::Ok(_))),
        "a damaged file restored: {answer:?}"
    );
}

// ---- Execution ----

/// Failures leave the actor whole, in the bucket as well: a new node restores no failed write.
#[test]
fn execution_failures_roll_back_in_the_bucket_too() {
    let Some(cloud) = Cloud::new("failures") else {
        return;
    };
    let dir = Dir::new("failures");
    let mut first = Node::start(&cloud, options(1, 1, dir.path("one")));
    first.wait_for_lease();
    first.ok("a", &put("kept", b"1"));
    let built = u64::from_be_bytes(first.ok("a", &Ask::Builds).try_into().unwrap());

    let failed = first.ask("a", &Ask::WriteThenFail { key: "f".into() });
    assert!(matches!(failed, Outcome::HandlerError(_)), "{failed:?}");
    assert_eq!(first.get("a", "f"), Vec::<u8>::new());
    let panicked = first.ask("a", &Ask::WriteThenPanic { key: "p".into() });
    assert!(matches!(panicked, Outcome::HandlerError(_)), "{panicked:?}");
    assert_eq!(first.get("a", "p"), Vec::<u8>::new());
    let cancel = first.send_limited("a", &Ask::WriteThenHang { key: "c".into() }, Some(100));
    let cancelled = first.answer(cancel);
    assert!(
        matches!(cancelled, Answer::Reply(Outcome::HandlerError(_))),
        "{cancelled:?}"
    );
    assert_eq!(first.get("a", "c"), Vec::<u8>::new());
    let now = u64::from_be_bytes(first.ok("a", &Ask::Builds).try_into().unwrap());
    assert!(now > built, "each failure should rebuild the instance");

    // A failed handler's message never leaves, and a successful one's does.
    first.ok(
        "a",
        &Ask::PutAndSend {
            key: "s".into(),
            to: "b".into(),
            id: 77,
        },
    );
    first.pause(Duration::from_millis(50));
    assert_eq!(first.delivered, vec![("b".to_owned(), 77)]);
    first.shut_down(&["a".to_owned()]);

    let mut second = Node::start(&cloud, options(2, 1, dir.path("two")));
    second.wait_for_lease();
    assert_eq!(second.get("a", "kept"), b"1".to_vec());
    assert_eq!(second.get("a", "s"), b"sent".to_vec());
    for lost in ["f", "p", "c"] {
        assert_eq!(second.get("a", lost), Vec::<u8>::new(), "{lost} survived");
    }
}

/// An idle actor stores a final snapshot and goes. A new message reloads it at the next epoch from the
/// local file, with its data.
#[test]
fn execution_eviction_stores_a_final_snapshot_and_a_reload_reuses_the_file() {
    let Some(cloud) = Cloud::new("eviction") else {
        return;
    };
    let dir = Dir::new("eviction");
    let mut o = options(1, 1, dir.path("root"));
    o.execution.idle_ms = 1_000;
    let mut node = Node::start(&cloud, o);
    node.wait_for_lease();
    node.ok("a", &put("k", b"1"));
    let built = u64::from_be_bytes(node.ok("a", &Ask::Builds).try_into().unwrap());
    let before = cloud.keys("actors/a/e1/").len();
    // An eviction keeps the owner record, so its mark in the bucket is a final snapshot.
    let deadline = time::monotonic() + Duration::from_secs(20);
    while cloud.keys("actors/a/e1/").len() == before {
        assert!(time::monotonic() < deadline, "the actor was never evicted");
        node.pause(Duration::from_millis(200));
    }
    node.pause(Duration::from_secs(1));
    let files = cloud.keys("actors/a/e1/");
    println!("{before} files, then {files:?} after eviction");
    let newest = files
        .iter()
        .max_by_key(|k| parse_key("a", k).unwrap().txid)
        .unwrap();
    assert!(newest.ends_with(".snapshot"), "the final file is {newest}");
    assert_eq!(owner(&cloud, "a").epoch, 1);

    let gets_before = cloud.count("GET", "actors/a/e");
    assert_eq!(node.get("a", "k"), b"1".to_vec());
    assert_eq!(owner(&cloud, "a").epoch, 2);
    let now = u64::from_be_bytes(node.ok("a", &Ask::Builds).try_into().unwrap());
    assert!(now > built, "the reload should build a new instance");
    assert_eq!(
        cloud.count("GET", "actors/a/e"),
        gets_before,
        "a reload on the same process should not download"
    );
    assert!(cloud.found("actors/a/e2/1.snapshot").is_some());
}

// ---- Timers ----

fn entries(cloud: &Cloud) -> Vec<String> {
    cloud
        .keys("wake/")
        .into_iter()
        .filter(|k| k != "wake/scanner.json")
        .collect()
}

fn quick_timers(o: &mut Options) {
    o.execution.timers.scan_ms = 200;
    o.execution.timers.scanner_renew_ms = 200;
    o.execution.timers.scanner_expiry_ms = 1_000;
}

/// A timer in a loaded actor: the entry is stored before the reply, and retired after it fires.
#[test]
fn timers_a_loaded_actors_timer_fires_and_its_entry_is_retired() {
    let Some(cloud) = Cloud::new("timerloaded") else {
        return;
    };
    let dir = Dir::new("timerloaded");
    let mut node = Node::start(&cloud, options(1, 1, dir.path("root")));
    node.wait_for_lease();
    let start = now_ms();
    node.ok(
        "a",
        &Ask::SetTimer {
            after_ms: 500,
            to: "witness".into(),
            id: 7,
        },
    );
    let stored = entries(&cloud);
    println!("after the reply: {stored:?}");
    assert_eq!(
        stored.len(),
        1,
        "the reply left before the entry was stored"
    );
    assert!(stored[0].contains("/a/"), "{stored:?}");
    assert!(cloud.found(&stored[0]).unwrap().1.is_empty());
    assert!(
        node.wait_for_delivery("witness", 7, ANSWER),
        "it never fired"
    );
    println!("fired after {} ms", now_ms() - start);
    let deadline = time::monotonic() + ANSWER;
    while !entries(&cloud).is_empty() {
        assert!(time::monotonic() < deadline, "the entry stayed");
        node.pause(Duration::from_millis(100));
    }
    node.pause(Duration::from_secs(1));
    let fired = node.delivered.iter().filter(|(_, id)| *id == 7).count();
    assert_eq!(fired, 1, "it fired {fired} times");
    assert!(cloud.count("DELETE", "wake/") > 0);
}

/// Control: with the entry's write held, the reply waits. This is why the check above can fail.
#[test]
fn timers_control_a_held_entry_holds_the_reply() {
    let Some(cloud) = Cloud::new("timerheld") else {
        return;
    };
    let dir = Dir::new("timerheld");
    let mut node = Node::start(&cloud, options(1, 1, dir.path("root")));
    node.wait_for_lease();
    node.ok("a", &put("k", b"1"));
    node.recorder.hold("PUT wake/2");
    let id = node.send(
        "a",
        &Ask::SetTimer {
            after_ms: 300_000,
            to: "witness".into(),
            id: 7,
        },
    );
    assert_eq!(node.answer_within(id, Duration::from_secs(3)), None);
    node.recorder.lift();
    assert_eq!(node.answer(id), Answer::Reply(Outcome::Ok(vec![])));
    assert_eq!(entries(&cloud).len(), 1);
}

/// A restart with no messages: only a scan of the bucket can bring the actor back.
#[test]
fn timers_a_restart_wakes_the_actor_by_scanning_the_bucket() {
    let Some(cloud) = Cloud::new("timerrestart") else {
        return;
    };
    let dir = Dir::new("timerrestart");
    let quick = |boot| {
        let mut o = options(1, boot, dir.path("root"));
        quick_timers(&mut o);
        o
    };
    let mut node = Node::start(&cloud, quick(1));
    node.wait_for_lease();
    node.ok(
        "sleeper",
        &Ask::SetTimer {
            after_ms: 3_000,
            to: "witness".into(),
            id: 8,
        },
    );
    node.shut_down(&["sleeper".to_owned()]);
    let start = now_ms();
    let mut node = Node::start(&cloud, quick(2));
    assert!(
        node.wait_for_delivery("witness", 8, ANSWER),
        "the timer never fired"
    );
    println!("fired {} ms after the restart", now_ms() - start);
    assert!(cloud.count("GET", "wake/") + cloud.count("GET", "") > 0);
    let lists = cloud
        .log()
        .iter()
        .filter(|r| r.query.contains("list-type") && r.query.contains("wake"))
        .count();
    assert!(lists > 0, "the wake came from something other than a scan");
}

/// Control for the restart: a node that never scans does not wake the actor.
#[test]
fn timers_control_with_no_scanner_the_timer_does_not_fire() {
    let Some(cloud) = Cloud::new("timernoscan") else {
        return;
    };
    let dir = Dir::new("timernoscan");
    let mut o = options(1, 1, dir.path("root"));
    quick_timers(&mut o);
    let mut node = Node::start(&cloud, o);
    node.wait_for_lease();
    node.ok(
        "sleeper",
        &Ask::SetTimer {
            after_ms: 500,
            to: "witness".into(),
            id: 8,
        },
    );
    node.shut_down(&["sleeper".to_owned()]);
    let mut o = options(1, 2, dir.path("root"));
    quick_timers(&mut o);
    o.execution.timers.elect = false;
    let mut node = Node::start(&cloud, o);
    assert!(
        !node.wait_for_delivery("witness", 8, Duration::from_secs(5)),
        "something other than a scan woke it"
    );
}

/// One node wins the election through a conditional write, and the other takes over when it dies. A
/// timer set on the dead node then fires on the survivor.
#[test]
fn timers_a_scanner_is_elected_and_replaced() {
    let Some(cloud) = Cloud::new("election") else {
        return;
    };
    let dir = Dir::new("election");
    let quick = |node: u64| {
        let mut o = options(node, 1, dir.path(&format!("n{node}")));
        quick_timers(&mut o);
        o
    };
    let mut one = Node::start(&cloud, quick(1));
    one.wait_for_lease();
    let deadline = time::monotonic() + ANSWER;
    let holder = |cloud: &Cloud| -> Option<serde_json::Value> {
        cloud
            .found("wake/scanner.json")
            .map(|(_, bytes)| serde_json::from_slice(&bytes).unwrap())
    };
    while holder(&cloud).is_none() {
        assert!(time::monotonic() < deadline, "nobody was elected");
        one.pause(Duration::from_millis(100));
    }
    let first = holder(&cloud).unwrap();
    println!("first scanner record: {first}");
    let mut two = Node::start(&cloud, quick(2));
    two.wait_for_lease();
    // The live scanner stays as it is while it renews.
    one.pause(Duration::from_secs(2));
    assert!(
        holder(&cloud).unwrap().to_string().contains("\"node\":1"),
        "{:?}",
        holder(&cloud)
    );

    one.ok(
        "sleeper",
        &Ask::SetTimer {
            after_ms: 500,
            to: "witness".into(),
            id: 9,
        },
    );
    one.stop();
    let killed = now_ms();
    let deadline = time::monotonic() + ANSWER;
    while !holder(&cloud).unwrap().to_string().contains("\"node\":2") {
        assert!(time::monotonic() < deadline, "the scanner was not replaced");
        two.pause(Duration::from_millis(100));
    }
    println!(
        "replaced after {} ms: {:?}",
        now_ms() - killed,
        holder(&cloud)
    );
    assert!(
        two.wait_for_delivery("witness", 9, ANSWER),
        "the survivor did not fire the dead node's timer"
    );
    println!(
        "the dead node's timer fired {} ms after the kill",
        now_ms() - killed
    );
}

// ---- Messaging ----

fn messaging_nodes(cloud: &Cloud, dir: &Dir, authority: &Authority, count: u64) -> Vec<Node> {
    let mut nodes = vec![];
    for node in 1..=count {
        nodes.push(Node::start_with_messaging(
            cloud,
            options(node, 1, dir.path(&format!("n{node}"))),
            authority.node(),
        ));
    }
    for (i, node) in nodes.iter_mut().enumerate() {
        node.must(&format!("here/{i}"), &Ask::Table);
    }
    nodes
}

/// A message crosses between nodes over gRPC with mutual TLS, finding the owner through the bucket.
#[test]
fn messaging_a_send_crosses_two_nodes_over_mutual_tls() {
    let Some(cloud) = Cloud::new("cross") else {
        return;
    };
    let dir = Dir::new("cross");
    let authority = Authority::new();
    let mut nodes = messaging_nodes(&cloud, &dir, &authority, 2);
    nodes[1].must("a", &Ask::Run { id: 1 });
    let call = nodes[0].call("a", &Ask::Run { id: 2 });
    assert_eq!(nodes[0].end_of(call), Ok(vec![]));
    assert_eq!(starts(2), 1, "the handler did not run");
    assert_eq!(owner(&cloud, "a").holder.map(|p| p.node), Some(2));
    assert_eq!(nodes[0].table("a").get(&2), Some(&1));
    let counts = nodes[0].runtime().messaging_counts().unwrap();
    println!("{counts:?}");

    // Control: a node from another authority hears no connection, and the handler does not run.
    let stranger = Authority::new();
    let mut outsider =
        Node::start_with_messaging(&cloud, options(3, 1, dir.path("n3")), stranger.node());
    outsider.pause(Duration::from_secs(1));
    let call = outsider.call("a", &Ask::Run { id: 30 });
    assert_eq!(
        outsider.end_of(call),
        Err(SendError::NeverRan(NeverRan::NoConnection))
    );
    assert_eq!(starts(30), 0);
}

/// An actor moves between nodes. A node with a route to the old owner gets there in one send, by way of
/// the refusal, and the handler runs once.
#[test]
fn messaging_a_moved_actor_is_followed() {
    let Some(cloud) = Cloud::new("moved") else {
        return;
    };
    let dir = Dir::new("moved");
    let authority = Authority::new();
    let mut nodes = messaging_nodes(&cloud, &dir, &authority, 3);
    nodes[1].must("a", &Ask::Run { id: 1 });
    let call = nodes[0].call("a", &Ask::Run { id: 2 });
    assert_eq!(nodes[0].end_of(call), Ok(vec![]), "the route is set");

    // A hand-off from node 2, and node 3 takes the actor.
    let mut old = nodes.remove(1);
    old.runtime().shutdown();
    let deadline = time::monotonic() + ANSWER;
    while !old.handed_off.contains(&"a".to_owned()) {
        assert!(
            time::monotonic() < deadline,
            "no handoff: {:?}",
            old.stopped
        );
        old.pause(Duration::from_millis(50));
    }
    nodes[1].must("a", &Ask::Run { id: 3 });
    assert_eq!(owner(&cloud, "a").holder.map(|p| p.node), Some(3));
    // Node 2 keeps refusing as it shuts down, or is gone by the time node 1 tries it.
    let call = nodes[0].call_with_budget("a", &Ask::Run { id: 4 }, 45_000);
    assert_eq!(nodes[0].end_of(call), Ok(vec![]));
    assert_eq!(starts(4), 1);
    let counts = nodes[0].runtime().messaging_counts().unwrap();
    println!("{counts:?}");
    let table = nodes[1].table("a");
    println!("{table:?}");
    for id in [1, 2, 3, 4] {
        assert_eq!(table.get(&id), Some(&1), "message {id}");
    }
}

/// With its owner dead, a send with no budget hears a refusal or no connection, and no handler runs. A
/// send with a budget gets through once the lease has run out and another node has the actor.
#[test]
fn messaging_a_refusal_ends_a_send_and_a_budget_retries_it() {
    let Some(cloud) = Cloud::new("refusal") else {
        return;
    };
    let dir = Dir::new("refusal");
    let authority = Authority::new();
    let mut nodes = messaging_nodes(&cloud, &dir, &authority, 2);
    nodes[1].must("a", &Ask::Run { id: 1 });
    nodes[1].stop();
    spin(Duration::from_millis(200));

    let call = nodes[0].call("a", &Ask::Run { id: 2 });
    let heard = nodes[0].end_of(call);
    println!("no budget: {heard:?}");
    assert!(matches!(heard, Err(SendError::NeverRan(_))), "{heard:?}");
    assert_eq!(starts(2), 0, "a send that never ran ran");

    let start = now_ms();
    let call = nodes[0].call_with_budget("a", &Ask::Run { id: 3 }, 45_000);
    let heard = nodes[0].end_of(call);
    println!("budget: {heard:?}, after {} ms", now_ms() - start);
    assert_eq!(heard, Ok(vec![]));
    assert_eq!(starts(3), 1);
    assert_eq!(owner(&cloud, "a").holder.map(|p| p.node), Some(1));
    let table = nodes[0].table("a");
    assert_eq!(
        (table.get(&1), table.get(&3)),
        (Some(&1), Some(&1)),
        "{table:?}"
    );
    assert_eq!(table.get(&2), None, "{table:?}");
}

/// A timer's wake crosses Messaging: the actor is unloaded, and the scanner's wake loads it on a node. A
/// handler's message then crosses nodes after the timer fires.
#[test]
fn messaging_a_timer_set_before_a_handoff_fires_across_nodes() {
    let Some(cloud) = Cloud::new("wakecross") else {
        return;
    };
    let dir = Dir::new("wakecross");
    let authority = Authority::new();
    let start = |cloud: &Cloud, node: u64| {
        let mut o = options(node, 1, dir.path(&format!("n{node}")));
        quick_timers(&mut o);
        Node::start_with_messaging(cloud, o, authority.node())
    };
    let mut one = start(&cloud, 1);
    let mut two = start(&cloud, 2);
    one.must("here/1", &Ask::Table);
    two.must("here/2", &Ask::Table);
    two.must(
        "sleeper",
        &Ask::SetTimer {
            after_ms: 2_000,
            to: "witness".into(),
            id: 11,
        },
    );
    assert_eq!(entries(&cloud).len(), 1, "{:?}", entries(&cloud));
    two.runtime().shutdown();
    let deadline = time::monotonic() + ANSWER;
    while !two.handed_off.contains(&"sleeper".to_owned()) {
        assert!(time::monotonic() < deadline, "no handoff");
        two.pause(Duration::from_millis(50));
    }
    two.stop();
    let began = now_ms();
    while starts(11) == 0 {
        assert!(
            now_ms() - began < ANSWER.as_millis(),
            "the wake never fired"
        );
        one.pause(Duration::from_millis(100));
    }
    println!(
        "fired {} ms after the handoff; witness owner {:?}",
        now_ms() - began,
        cloud
            .found(&owner_key("witness"))
            .map(|f| String::from_utf8_lossy(&f.1).into_owned())
    );
    one.pause(Duration::from_secs(1));
    assert_eq!(starts(11), 1, "it fired twice");
}
