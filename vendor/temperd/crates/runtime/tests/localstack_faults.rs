//! Store faults through Docker: does a node stop serving when its lease cannot renew, does it recover,
//! and is any answered write lost? See `scripts/localstack_tests.py`.
//!
//! The stalls and losses are of a local container, so the times here are context, not store latency.
mod localstack_support;

use localstack_support::{
    ANSWER, Answer, Ask, Cloud, Dir, Node, Paused, Unplugged, now_ms, options, postgres_ctl,
    postgres_only, put, spin,
};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use temper_sdk::determinism::time;
use temperd_execution::Outcome;
use temperd_ownership::store::{Condition, ObjectStore, Operation, Response};
use temperd_ownership::{LEASE_MS, Owner, owner_key};
use temperd_runtime::spawn;

const ACTORS: u64 = 8;

/// Writes sent to a node, and what each one heard.
#[derive(Default)]
struct Ledger {
    pending: BTreeMap<u64, (String, String, Vec<u8>)>,
    answered: Vec<(String, String, Vec<u8>)>,
    answered_at: Vec<u128>,
    unknown: Vec<String>,
    refused: BTreeMap<String, u64>,
    next: u64,
}
impl Ledger {
    /// One write a tick for this long, taking what comes back.
    fn drive(&mut self, node: &mut Node, how_long: Duration) {
        let until = time::monotonic() + how_long;
        while time::monotonic() < until {
            self.next += 1;
            let actor = format!("w{}", self.next % ACTORS);
            let key = format!("k{}", self.next);
            let value = self.next.to_be_bytes().to_vec();
            let id = node.send(&actor, &put(key.clone(), &value));
            self.pending.insert(id, (actor, key, value));
            node.pause(Duration::from_millis(10));
            self.collect(node);
        }
    }
    fn collect(&mut self, node: &mut Node) {
        let ids: Vec<u64> = self.pending.keys().copied().collect();
        for id in ids {
            if let Some(answer) = node.answers.remove(&id) {
                let write = self.pending.remove(&id).unwrap();
                match answer {
                    Answer::Reply(Outcome::Ok(_)) => {
                        self.answered.push(write);
                        self.answered_at.push(now_ms());
                    }
                    Answer::Reply(other) => self.unknown.push(format!("{other:?}")),
                    Answer::Refused(reason) => {
                        let key = format!("{reason:?}");
                        *self.refused.entry(key).or_insert(0) += 1;
                    }
                }
            }
        }
    }
    /// Wait for what is still out, or until this long has passed.
    fn settle(&mut self, node: &mut Node, within: Duration) {
        let until = time::monotonic() + within;
        while !self.pending.is_empty() && time::monotonic() < until {
            node.pause(Duration::from_millis(50));
            self.collect(node);
        }
    }
    fn answered_since(&self, ms: u128) -> usize {
        self.answered_at.iter().filter(|t| **t >= ms).count()
    }
    fn summary(&self) -> String {
        format!(
            "{} sent, {} answered Ok, {} unknown, {} never answered, refused {:?}",
            self.next,
            self.answered.len(),
            self.unknown.len(),
            self.pending.len(),
            self.refused
        )
    }
    /// Answered writes a node cannot find, read from the actors in the bucket.
    fn missing_on(&self, node: &mut Node) -> Vec<String> {
        let mut missing = vec![];
        for (actor, key, value) in &self.answered {
            if node.get(actor, key) != *value {
                missing.push(format!("{actor}/{key}"));
            }
        }
        missing
    }
}

/// The store comes back when the fault ends, after however long a paused or unplugged container takes.
fn wait_for_the_store(cloud: &Cloud) -> u128 {
    let start = now_ms();
    let deadline = time::monotonic() + ANSWER;
    loop {
        let response = cloud.threads.block_on(async {
            tokio::time::timeout(
                Duration::from_secs(2),
                cloud.direct().execute(&Operation::get("nothing-here")),
            )
            .await
        });
        if matches!(response, Ok(Response::Missing)) {
            return now_ms() - start;
        }
        assert!(time::monotonic() < deadline, "the store never came back");
        spin(Duration::from_millis(100));
    }
}

fn ready(cloud: &Cloud, dir: &Dir, node: u64, boot: u64) -> Node {
    let mut n = Node::start(
        cloud,
        options(node, boot, dir.path(&format!("n{node}b{boot}"))),
    );
    n.wait_for_lease();
    n
}

// ---- A stall ----

/// What one fault of this length did to one node that kept getting writes.
struct Run {
    ledger: Ledger,
    node: Node,
    fault_at: u128,
    fault_ended: u128,
    answered_during_late_part: usize,
}

fn run_with_fault(cloud: &Cloud, dir: &Dir, fault: Option<&str>, length: Duration) -> Run {
    let mut node = ready(cloud, dir, 1, 1);
    let mut ledger = Ledger::default();
    ledger.drive(&mut node, Duration::from_secs(3));
    let fault_at = now_ms();
    let paused = (fault == Some("pause")).then(Paused::start);
    let unplugged = (fault == Some("unplug")).then(Unplugged::start);
    ledger.drive(&mut node, Duration::from_secs(1));
    let late_part = now_ms();
    ledger.drive(&mut node, length.saturating_sub(Duration::from_secs(1)));
    let answered_during_late_part = ledger.answered_since(late_part);
    if let Some(p) = paused {
        p.end();
    }
    if let Some(u) = unplugged {
        u.end();
    }
    let fault_ended = now_ms();
    let back = wait_for_the_store(cloud);
    println!("the store answered {back} ms after the fault ended");
    Run {
        ledger,
        node,
        fault_at,
        fault_ended,
        answered_during_late_part,
    }
}

/// A short fault. The lease outlasts it, so the node keeps its lease, goes on serving, and loses nothing.
fn survives(fault: &str, name: &str, length: Duration) {
    let Some(cloud) = Cloud::new(name) else {
        return;
    };
    let dir = Dir::new(name);
    let mut run = run_with_fault(&cloud, &dir, Some(fault), length);
    let before = now_ms();
    run.ledger.drive(&mut run.node, Duration::from_secs(12));
    run.ledger.settle(&mut run.node, ANSWER);
    println!(
        "{} after a {fault} of {length:?}; node stopped: {:?}; longest core step {} ms; {} answered after the fault",
        run.ledger.summary(),
        run.node.stopped,
        run.node.runtime().longest_step_ms(),
        run.ledger.answered_since(before),
    );
    assert!(run.node.stopped.is_none(), "{:?}", run.node.stopped);
    assert!(
        run.ledger.answered_since(before) > 100,
        "it did not go back to serving"
    );
    let actors: Vec<String> = (0..ACTORS).map(|a| format!("w{a}")).collect();
    let mut node = run.node;
    let ledger = run.ledger;
    node.runtime().shutdown();
    let deadline = time::monotonic() + ANSWER * 3;
    while !actors.iter().all(|a| node.handed_off.contains(a)) {
        assert!(
            time::monotonic() < deadline,
            "no handoff: {:?}",
            node.stopped
        );
        node.pause(Duration::from_millis(100));
    }
    node.stop();
    let mut next = ready(&cloud, &dir, 2, 1);
    let missing = ledger.missing_on(&mut next);
    println!(
        "checked {} answered writes, {} missing",
        ledger.answered.len(),
        missing.len()
    );
    assert_eq!(missing, Vec::<String>::new());
}

/// A fault longer than a lease. The node stops serving about when the lease ends, and does not come back
/// by itself. A restart serves again with every answered write.
fn stops_and_restarts(fault: &str, name: &str) {
    let Some(cloud) = Cloud::new(name) else {
        return;
    };
    let dir = Dir::new(name);
    let length = Duration::from_millis(LEASE_MS + 5_000);
    let mut run = run_with_fault(&cloud, &dir, Some(fault), length);
    let stopped = run.node.stopped.clone();
    println!(
        "{} during a {fault} of {length:?}; stopped {:?} ms into it: {stopped:?}; answered Ok in its last {} s: {}",
        run.ledger.summary(),
        stopped.as_ref().map(|s| s.0 - run.fault_at),
        length.as_secs() - 1,
        run.answered_during_late_part,
    );
    let (at, why) = stopped.expect("a node whose lease cannot renew must stop");
    assert!(why.contains("lease"), "{why}");
    // The last renewal may have come just before the fault, or up to one period before it.
    let into = at - run.fault_at;
    assert!(
        (5_000..=u128::from(LEASE_MS) + 2_000).contains(&into),
        "stopped {into} ms into the fault"
    );
    assert_eq!(
        run.answered_during_late_part, 0,
        "a node without the store answered a write"
    );

    // A stopped node stays stopped, and refuses what it is asked with the store back.
    run.ledger.settle(&mut run.node, Duration::from_secs(5));
    let id = run.node.send("w0", &Ask::Get { key: "k1".into() });
    let answer = run.node.answer_within(id, Duration::from_secs(5));
    println!(
        "{} ms after the fault ended, the old process heard {answer:?}",
        now_ms() - run.fault_ended
    );
    assert!(
        !matches!(answer, Some(Answer::Reply(Outcome::Ok(_)))),
        "a stopped node answered: {answer:?}"
    );
    run.node.stop();

    // Writes it never answered may land in either state, and only answered ones must be there.
    let start = now_ms();
    let mut restarted = ready(&cloud, &dir, 1, 2);
    let missing = run.ledger.missing_on(&mut restarted);
    println!(
        "a restart served again, and {} answered writes read back in {} ms, {} missing: {missing:?}",
        run.ledger.answered.len(),
        now_ms() - start,
        missing.len()
    );
    assert_eq!(missing, Vec::<String>::new());
    assert!(restarted.stopped.is_none(), "{:?}", restarted.stopped);
}

#[test]
fn a_short_pause_leaves_the_node_serving_and_loses_nothing() {
    survives("pause", "shortpause", Duration::from_secs(4));
}

#[test]
fn a_long_pause_stops_the_node_and_a_restart_loses_nothing() {
    stops_and_restarts("pause", "longpause");
}

#[test]
fn a_short_connection_loss_leaves_the_node_serving_and_loses_nothing() {
    survives("unplug", "shortunplug", Duration::from_secs(4));
}

#[test]
fn a_long_connection_loss_stops_the_node_and_a_restart_loses_nothing() {
    stops_and_restarts("unplug", "longunplug");
}

/// Control for the faults above: with no fault, the same run answers in the window the long fault must
/// not, and the node does not stop. So the zero that test asserts means something.
#[test]
fn control_with_no_fault_the_same_run_answers_and_does_not_stop() {
    let Some(cloud) = Cloud::new("nofault") else {
        return;
    };
    let dir = Dir::new("nofault");
    let length = Duration::from_millis(LEASE_MS + 5_000);
    let run = run_with_fault(&cloud, &dir, None, length);
    println!(
        "{}; answered in the late part {}",
        run.ledger.summary(),
        run.answered_during_late_part
    );
    assert!(run.node.stopped.is_none(), "{:?}", run.node.stopped);
    assert!(run.answered_during_late_part > 100);
}

/// Control for the loss check: take a stored file away, and the same check reports the rows it held. So
/// the empty list the tests above assert means something.
#[test]
fn control_the_loss_check_sees_a_file_taken_from_the_bucket() {
    let Some(cloud) = Cloud::new("losscontrol") else {
        return;
    };
    let dir = Dir::new("losscontrol");
    let mut node = ready(&cloud, &dir, 1, 1);
    let mut ledger = Ledger::default();
    ledger.drive(&mut node, Duration::from_secs(2));
    ledger.settle(&mut node, ANSWER);
    let actors: Vec<String> = (0..ACTORS).map(|a| format!("w{a}")).collect();
    node.shut_down(&actors);
    // Keep each actor's first snapshot and take away the rest of the epoch.
    let mut taken = 0;
    for actor in &actors {
        for key in cloud.keys(&format!("actors/{actor}/e1/")) {
            if !key.ends_with("/1.snapshot") {
                assert_eq!(cloud.execute(&Operation::delete(&key)), Response::Deleted);
                taken += 1;
            }
        }
    }
    let mut next = ready(&cloud, &dir, 2, 1);
    let missing = ledger.missing_on(&mut next);
    println!(
        "took {taken} files, and {} of {} answered writes are missing",
        missing.len(),
        ledger.answered.len()
    );
    assert!(!missing.is_empty(), "the loss check saw nothing");
}

// ---- Faults with more going on ----

/// Claims in flight when the store stalls. They land late, after their sender gave up on them. Each actor
/// still answers when the stall ends, on this node, and none is left stuck.
#[test]
fn claims_caught_in_a_short_pause_leave_no_actor_stuck() {
    let Some(cloud) = Cloud::new("claimpause") else {
        return;
    };
    let dir = Dir::new("claimpause");
    let mut node = ready(&cloud, &dir, 1, 1);
    let paused = Paused::start();
    let mut first_answers = vec![];
    let ids: Vec<(String, u64)> = (0..16)
        .map(|i| {
            let actor = format!("new{i}");
            let id = node.send(&actor, &put("k", b"1"));
            (actor, id)
        })
        .collect();
    node.pause(Duration::from_secs(4));
    paused.end();
    for (actor, id) in &ids {
        first_answers.push((actor.clone(), node.answer(*id)));
    }
    println!("first answers: {first_answers:?}");
    let start = now_ms();
    let mut records = vec![];
    for (actor, _) in &ids {
        // A write that heard Ok must be there, and a refused one can be sent again.
        node.ok(actor, &put("again", b"2"));
        assert_eq!(node.get(actor, "again"), b"2".to_vec());
        let (_, bytes) = cloud.found(&owner_key(actor)).unwrap();
        let owner: Owner = serde_json::from_slice(&bytes).unwrap();
        records.push(owner.epoch);
    }
    println!(
        "all 16 answered within {} ms of the stall ending, epochs {records:?}; stopped {:?}",
        now_ms() - start,
        node.stopped
    );
    assert!(node.stopped.is_none(), "{:?}", node.stopped);
    for (actor, answer) in first_answers {
        if matches!(answer, Answer::Reply(Outcome::Ok(_))) {
            assert_eq!(node.get(&actor, "k"), b"1".to_vec(), "{actor} lost a write");
        }
    }
}

/// Two nodes, and one loses the store while the other keeps it. The other takes the actors over, and a
/// write the cut-off node answered is still there, and one it could not answer is not reported as Ok.
#[test]
fn a_node_cut_off_from_the_store_loses_its_actors_to_one_that_is_not() {
    let Some(cloud) = Cloud::new("cutoff") else {
        return;
    };
    let dir = Dir::new("cutoff");
    let mut one = ready(&cloud, &dir, 1, 1);
    let mut two = ready(&cloud, &dir, 2, 1);
    let mut ledger = Ledger::default();
    ledger.drive(&mut one, Duration::from_secs(3));
    let cut = now_ms();
    one.recorder.set_down(true);
    ledger.drive(&mut one, Duration::from_secs(3));

    let start = now_ms();
    let taken = two.ok("w0", &put("taken", b"yes"));
    println!("the other node took w0 {} ms after the cut", now_ms() - cut);
    assert!(taken.is_empty());
    assert!(
        now_ms() - start < ANSWER.as_millis(),
        "the takeover took too long"
    );
    ledger.drive(&mut one, Duration::from_secs(6));
    println!(
        "{}; the cut-off node stopped {:?} ms after the cut: {:?}",
        ledger.summary(),
        one.stopped.as_ref().map(|s| s.0 - cut),
        one.stopped
    );
    let (at, why) = one.stopped.clone().expect("the cut-off node must stop");
    assert!(why.contains("lease"), "{why}");
    let oks_after_stop = ledger.answered_since(at);
    assert_eq!(oks_after_stop, 0, "it answered Ok after it stopped");
    let lost = cloud
        .log()
        .iter()
        .filter(|r| r.client == 1 && r.lost)
        .count();
    println!("{lost} operations of the cut-off node were carried out with their answers lost");
    one.recorder.set_down(false);
    one.stop();

    let missing = ledger.missing_on(&mut two);
    println!(
        "checked {} answered writes on the survivor, {} missing: {missing:?}",
        ledger.answered.len(),
        missing.len()
    );
    assert_eq!(missing, Vec::<String>::new());
    assert!(two.stopped.is_none(), "{:?}", two.stopped);
}

// ---- With nothing between the node and LocalStack ----

/// The same long faults on a client with no proxy in front of it, so that what the client sees is what
/// the container does, and not what a proxy makes of it.
fn direct_fault_stops_and_restart_loses_nothing(fault: &str, name: &str) {
    let Some(cloud) = Cloud::new(name) else {
        return;
    };
    let dir = Dir::new(name);
    let mut node = Node::start_direct(&cloud, options(1, 1, dir.path("one")));
    node.wait_for_lease();
    let mut ledger = Ledger::default();
    ledger.drive(&mut node, Duration::from_secs(3));
    let fault_at = now_ms();
    let paused = (fault == "pause").then(Paused::start);
    let unplugged = (fault == "unplug").then(Unplugged::start);
    ledger.drive(&mut node, Duration::from_secs(1));
    let late = now_ms();
    ledger.drive(&mut node, Duration::from_millis(LEASE_MS + 4_000));
    let answered_late = ledger.answered_since(late);
    if let Some(p) = paused {
        p.end();
    }
    if let Some(u) = unplugged {
        u.end();
    }
    wait_for_the_store(&cloud);
    ledger.settle(&mut node, Duration::from_secs(5));
    println!(
        "direct, {fault}: {}; stopped {:?} ms in: {:?}; answered late {answered_late}",
        ledger.summary(),
        node.stopped.as_ref().map(|s| s.0 - fault_at),
        node.stopped
    );
    let (_, why) = node.stopped.clone().expect("the node must stop");
    assert!(why.contains("lease"), "{why}");
    assert_eq!(answered_late, 0);
    node.stop();
    let mut restarted = Node::start_direct(&cloud, options(1, 2, dir.path("two")));
    restarted.wait_for_lease();
    let missing = ledger.missing_on(&mut restarted);
    println!(
        "{} answered, {} missing",
        ledger.answered.len(),
        missing.len()
    );
    assert_eq!(missing, Vec::<String>::new());
}

#[test]
fn direct_a_long_pause_stops_the_node_and_a_restart_loses_nothing() {
    direct_fault_stops_and_restart_loses_nothing("pause", "directpause");
}

#[test]
fn direct_a_long_connection_loss_stops_the_node_and_a_restart_loses_nothing() {
    direct_fault_stops_and_restart_loses_nothing("unplug", "directunplug");
}

// ---- Repeated stalls and a whole cluster ----

/// Pauses of several lengths at several points in the renewal period, so that a renewal lands late, in
/// each state it can be in. A gap stays under the lease, so the node has no reason to stop.
#[test]
fn repeated_pauses_shorter_than_the_lease_leave_the_node_serving() {
    let Some(cloud) = Cloud::new("repeated") else {
        return;
    };
    let dir = Dir::new("repeated");
    let mut node = ready(&cloud, &dir, 1, 1);
    let mut ledger = Ledger::default();
    ledger.drive(&mut node, Duration::from_secs(1));
    let mut rounds = vec![];
    for length_ms in [
        500, 1_900, 2_100, 2_500, 3_000, 3_500, 4_000, 5_000, 2_100, 2_100,
    ] {
        let paused = Paused::start();
        ledger.drive(&mut node, Duration::from_millis(length_ms));
        paused.end();
        // Long enough for a renewal to finish, at a phase that moves with each round.
        ledger.drive(&mut node, Duration::from_millis(4_100));
        rounds.push((length_ms, node.stopped.is_some()));
        if node.stopped.is_some() {
            break;
        }
    }
    ledger.settle(&mut node, ANSWER);
    println!(
        "rounds {rounds:?}: {}; stopped {:?}",
        ledger.summary(),
        node.stopped
    );
    let log = cloud.log();
    let lease: Vec<_> = log
        .iter()
        .filter(|r| r.method == "PUT" && r.key == "nodes/1.json")
        .map(|r| (r.status, r.took_ms))
        .collect();
    println!("lease writes (status, took ms): {lease:?}");
    let stopped = node.stopped.clone();
    node.stop();
    let mut next = ready(&cloud, &dir, 1, 2);
    let missing = ledger.missing_on(&mut next);
    println!(
        "{} answered, {} missing",
        ledger.answered.len(),
        missing.len()
    );
    assert_eq!(missing, Vec::<String>::new());
    assert_eq!(stopped, None, "a pause under the lease stopped the node");
}

/// A stall of the only store stops every node, since every lease lives there. No node comes back alone,
/// and both restart with every answered write, whichever node had the actor.
#[test]
fn a_long_pause_stops_the_whole_cluster_and_both_nodes_restart() {
    let Some(cloud) = Cloud::new("cluster") else {
        return;
    };
    let dir = Dir::new("cluster");
    let mut one = ready(&cloud, &dir, 1, 1);
    let mut two = ready(&cloud, &dir, 2, 1);
    let mut ledger = Ledger::default();
    for i in 0..ACTORS {
        one.ok(&format!("x{i}"), &put("one", b"1"));
        two.ok(&format!("y{i}"), &put("two", b"2"));
    }
    ledger.drive(&mut one, Duration::from_secs(1));
    let paused = Paused::start();
    let start = now_ms();
    while now_ms() - start < u128::from(LEASE_MS) + 4_000 {
        one.pause(Duration::from_millis(100));
        two.pause(Duration::from_millis(100));
    }
    paused.end();
    wait_for_the_store(&cloud);
    one.pause(Duration::from_secs(2));
    two.pause(Duration::from_secs(2));
    println!("stopped: one {:?}, two {:?}", one.stopped, two.stopped);
    assert!(one.stopped.is_some() && two.stopped.is_some());
    ledger.settle(&mut one, Duration::from_secs(2));
    one.stop();
    two.stop();

    let back = now_ms();
    let mut one = ready(&cloud, &dir, 1, 2);
    let mut two = ready(&cloud, &dir, 2, 2);
    for i in 0..ACTORS {
        assert_eq!(one.get(&format!("x{i}"), "one"), b"1".to_vec());
        assert_eq!(two.get(&format!("y{i}"), "two"), b"2".to_vec());
    }
    let missing = ledger.missing_on(&mut one);
    println!(
        "both served again in {} ms, {} of {} answered missing",
        now_ms() - back,
        missing.len(),
        ledger.answered.len()
    );
    assert_eq!(missing, Vec::<String>::new());
}

// ---- Postgres killed under writers ----

const WRITERS: u64 = 8;

/// Writes the store answered `Stored`, with their bytes and tags, and how many answered otherwise.
#[derive(Default)]
struct Answered {
    stored: Vec<(String, Vec<u8>, String)>,
    failed: u64,
    other: Vec<String>,
}

/// Eight writers, each on a store of its own at `local`, writing new keys until told to stop.
struct Writers {
    answered: Arc<Mutex<Answered>>,
    stop: Arc<AtomicBool>,
    tasks: Vec<tokio::task::JoinHandle<()>>,
}
impl Writers {
    fn start(cloud: &Cloud) -> Self {
        let answered = Arc::new(Mutex::new(Answered::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let tasks = (0..WRITERS)
            .map(|w| {
                let store = cloud.direct();
                let answered = answered.clone();
                let stop = stop.clone();
                spawn::task(cloud.threads.handle(), async move {
                    let mut i = 0_u64;
                    while !stop.load(Ordering::SeqCst) {
                        i += 1;
                        let key = format!("kill/{w}/{i}");
                        let bytes = format!("{w}-{i}").into_bytes();
                        let op = Operation::put(&key, Condition::Absent, bytes.clone());
                        let response =
                            tokio::time::timeout(Duration::from_secs(10), store.execute(&op))
                                .await
                                .unwrap_or_else(|_| Response::Failed("no answer in 10 s".into()));
                        let failed = matches!(response, Response::Failed(_));
                        {
                            let mut answered = answered.lock().unwrap();
                            match response {
                                Response::Stored { etag } => {
                                    answered.stored.push((key, bytes, etag));
                                }
                                Response::Failed(_) => answered.failed += 1,
                                other => answered.other.push(format!("{key}: {other:?}")),
                            }
                        }
                        if failed {
                            tokio::time::sleep(Duration::from_millis(20)).await;
                        }
                    }
                })
            })
            .collect();
        Self {
            answered,
            stop,
            tasks,
        }
    }
    fn stored(&self) -> usize {
        self.answered.lock().unwrap().stored.len()
    }
    fn end(self, cloud: &Cloud) -> Answered {
        self.stop.store(true, Ordering::SeqCst);
        for task in self.tasks {
            cloud.threads.block_on(task).unwrap();
        }
        Arc::try_unwrap(self.answered)
            .ok()
            .unwrap()
            .into_inner()
            .unwrap()
    }
}

/// Every write answered `Stored` that a fresh client does not read back with its bytes and tag.
fn not_read_back(cloud: &Cloud, stored: &[(String, Vec<u8>, String)]) -> Vec<String> {
    let store = cloud.direct();
    let mut missing = vec![];
    for (key, bytes, etag) in stored {
        let found = cloud.threads.block_on(store.execute(&Operation::get(key)));
        let good =
            matches!(&found, Response::Found { etag: e, bytes: b } if e == etag && b == bytes);
        if !good {
            missing.push(format!("{key}: {found:?}"));
        }
    }
    missing
}

/// Writers run, Postgres is killed with no clean shutdown, writers keep trying, it starts again and
/// writers go on. Each answered write is read back by a client that was not there before.
fn writes_through_a_kill(cloud: &Cloud) -> Answered {
    let writers = Writers::start(cloud);
    spin(Duration::from_secs(3));
    let before = writers.stored();
    let killed = now_ms();
    postgres_ctl("stop");
    println!(
        "killed Postgres after {before} writes answered Stored, in {} ms",
        now_ms() - killed
    );
    spin(Duration::from_secs(2));
    let restart = now_ms();
    postgres_ctl("restart");
    println!(
        "Postgres answered again {} ms after its restart began",
        now_ms() - restart
    );
    let back = writers.stored();
    spin(Duration::from_secs(3));
    let answered = writers.end(cloud);
    println!(
        "{} writes answered Stored ({before} before the kill, {} after the restart), {} failed, other answers {:?}",
        answered.stored.len(),
        answered.stored.len() - back,
        answered.failed,
        answered.other
    );
    assert!(before > 0, "no write was answered before the kill");
    assert!(
        answered.stored.len() > back,
        "no write was answered after the restart"
    );
    assert!(
        answered.failed > 0,
        "no write failed while Postgres was down"
    );
    assert_eq!(answered.other, Vec::<String>::new());
    answered
}

/// Postgres is killed and started again while 8 writers run at `local`, and every write it answered
/// `Stored` is read back afterwards. This checks the store crate: it answers only once Postgres has
/// committed.
#[test]
fn a_killed_postgres_keeps_every_write_it_answered_stored() {
    if !postgres_only("it kills the store, and LocalStack keeps its objects in memory") {
        return;
    }
    let Some(cloud) = Cloud::new("pgkill") else {
        return;
    };
    let answered = writes_through_a_kill(&cloud);
    let missing = not_read_back(&cloud, &answered.stored);
    println!(
        "read back {} answered writes, {} missing: {missing:?}",
        answered.stored.len(),
        missing.len()
    );
    assert_eq!(missing, Vec::<String>::new());
}

/// Control for the kill: take one answered row away, and the same check reports it. So the empty
/// list the test above asserts means something.
#[test]
fn control_the_kill_check_sees_a_row_taken_away() {
    if !postgres_only("it is the control of a test that needs Postgres") {
        return;
    }
    let Some(cloud) = Cloud::new("pgkillcontrol") else {
        return;
    };
    let answered = writes_through_a_kill(&cloud);
    let (key, _, _) = &answered.stored[answered.stored.len() / 2];
    assert_eq!(cloud.execute(&Operation::delete(key)), Response::Deleted);
    let missing = not_read_back(&cloud, &answered.stored);
    println!("took {key} away, and the check found missing: {missing:?}");
    assert_eq!(
        missing.len(),
        1,
        "the check did not see exactly the row taken away"
    );
}
