//! The real-load shape from `tests/messaging.rs`, through LocalStack: three nodes, 24 actors, a node
//! killed at 5 s. What it checks is safety, as that test does: each handler starts at most once, and what
//! a sender heard agrees. A surviving node losing its lease is a known untraced problem, so here it is a
//! measurement rather than a failure. See `docs/gate-speed-report.md`.
//!
//! Beside the load, a canary makes small requests straight to LocalStack and records how long they took,
//! so that a slow lease write can be told apart from a slow server. Times here are context, and never
//! store latency.
mod common;
mod localstack_support;

use common::Authority;
use localstack_support::{Ask, Cloud, Dir, Logged, Node, STARTS, now_ms, options, spin, starts};
use std::collections::{BTreeMap, BTreeSet};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use temper_sdk::determinism::time;
use temperd_messaging::SendError;
use temperd_ownership::store::{Condition, Operation};
use temperd_ownership::{LEASE_MS, RENEW_MS};
use temperd_runtime::spawn;

// ---- The canary and the machine ----

/// When a request began, what it was, and how long it took.
type Sample = (u128, &'static str, u128);

#[derive(Clone, Default)]
struct Canary {
    samples: Arc<Mutex<Vec<Sample>>>,
    /// When a `docker stats` read was taken, and what it said of the container's CPU.
    cpu: Arc<Mutex<Vec<(u128, String)>>>,
    stop: Arc<AtomicBool>,
}
impl Canary {
    fn start(cloud: &Cloud) -> Self {
        let canary = Self::default();
        let client = cloud.direct();
        let running = canary.clone();
        spawn::task(cloud.threads.handle(), async move {
            let mut i = 0_u64;
            while !running.stop.load(Ordering::SeqCst) {
                i += 1;
                let key = format!("canary/{i}");
                let begun = now_ms();
                let op = Operation::put(&key, Condition::Absent, vec![]);
                let _ = client.execute(&op).await;
                let took = now_ms() - begun;
                running.samples.lock().unwrap().push((begun, "PUT", took));
                let begun = now_ms();
                let _ = client.execute(&Operation::get(&key)).await;
                let took = now_ms() - begun;
                running.samples.lock().unwrap().push((begun, "GET", took));
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        });
        let watching = canary.clone();
        spawn::thread("docker-stats".into(), move || {
            let Some(name) = localstack_support::container_name() else {
                return;
            };
            while !watching.stop.load(Ordering::SeqCst) {
                let at = now_ms();
                let out = Command::new("docker")
                    .args(["stats", "--no-stream", "--format", "{{.CPUPerc}}", name])
                    .output();
                if let Ok(out) = out {
                    let cpu = String::from_utf8_lossy(&out.stdout).trim().to_owned();
                    watching.cpu.lock().unwrap().push((at, cpu));
                }
                spin(Duration::from_secs(1));
            }
        })
        .unwrap();
        canary
    }
    fn end(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }
    fn worst_in(&self, from_ms: u128, to_ms: u128) -> (usize, u128) {
        let samples = self.samples.lock().unwrap();
        let window: Vec<u128> = samples
            .iter()
            .filter(|(at, _, took)| *at + *took >= from_ms && *at <= to_ms)
            .map(|(_, _, took)| *took)
            .collect();
        (window.len(), window.into_iter().max().unwrap_or(0))
    }
}

fn percentiles(mut values: Vec<u128>) -> String {
    if values.is_empty() {
        return "no samples".to_owned();
    }
    values.sort_unstable();
    let at = |p: usize| values[(values.len() - 1) * p / 100];
    format!(
        "n={}, p50 {} ms, p99 {} ms, max {} ms",
        values.len(),
        at(50),
        at(99),
        values[values.len() - 1]
    )
}

// ---- What a run says ----

/// What a run found about one surviving node's lease.
#[derive(Debug)]
struct LeaseLoss {
    node: u64,
    reason: String,
}

fn report(
    cloud: &Cloud,
    canary: &Canary,
    nodes: &BTreeMap<u64, Node>,
    killed: Option<u64>,
    began: u128,
) -> Vec<LeaseLoss> {
    let log = cloud.log();
    let end = now_ms();
    println!(
        "--- requests through the proxies, {} s",
        (end - began) / 1_000
    );
    let mut by_kind: BTreeMap<String, Vec<u128>> = BTreeMap::new();
    let mut statuses: BTreeMap<Option<u16>, u64> = BTreeMap::new();
    let mut per_second: BTreeMap<u128, u64> = BTreeMap::new();
    for r in &log {
        *statuses.entry(r.status).or_insert(0) += 1;
        *per_second.entry(r.at_ms / 1_000).or_insert(0) += 1;
        let kind = if r.key.starts_with("nodes/") {
            "lease"
        } else if r.key.ends_with("owner.json") {
            "owner"
        } else if r.key.starts_with("actors/") {
            "file"
        } else if r.query.contains("list-type") {
            "list"
        } else {
            "other"
        };
        if let Some(took) = r.took_ms {
            by_kind
                .entry(format!("{kind} {}", r.method))
                .or_default()
                .push(took);
        }
    }
    for (kind, took) in by_kind {
        println!("{kind}: {}", percentiles(took));
    }
    println!(
        "statuses {statuses:?}; busiest second {} requests",
        per_second.values().max().unwrap_or(&0)
    );
    let samples: Vec<u128> = canary
        .samples
        .lock()
        .unwrap()
        .iter()
        .map(|(_, _, took)| *took)
        .collect();
    println!("canary straight to LocalStack: {}", percentiles(samples));
    let cpu = canary.cpu.lock().unwrap().clone();
    let shown: Vec<&str> = cpu.iter().map(|(_, c)| c.as_str()).collect();
    println!("container CPU, about once a second: {shown:?}");

    let mut losses = vec![];
    for (id, node) in nodes {
        let key = format!("nodes/{id}.json");
        let lease: Vec<&Logged> = log
            .iter()
            .filter(|r| r.method == "PUT" && r.key == key && r.client == *id)
            .collect();
        let mut longest = 0;
        for pair in lease.windows(2) {
            longest = longest.max(pair[1].at_ms - pair[0].at_ms);
        }
        let took: Vec<u128> = lease.iter().filter_map(|r| r.took_ms).collect();
        let step = node.runtime.as_ref().map(|r| r.longest_step_ms());
        println!(
            "node {id}: {} lease writes, longest gap between them {longest} ms, took {}, longest core step {step:?} ms, stopped {:?}",
            lease.len(),
            percentiles(took),
            node.stopped
        );
        if Some(*id) == killed {
            continue;
        }
        if let Some((at_ms, reason)) = &node.stopped {
            println!(
                "LEASE LOST: node {id}, {} ms into the run: {reason}",
                at_ms - began
            );
            let tail: Vec<String> = lease
                .iter()
                .rev()
                .take(6)
                .rev()
                .map(|r| {
                    format!(
                        "at {} ms, took {:?} ms, status {:?}",
                        r.at_ms - began,
                        r.took_ms,
                        r.status
                    )
                })
                .collect();
            println!("  its last lease writes: {tail:#?}");
            let stalled: Vec<String> = log
                .iter()
                .filter(|r| r.client == *id && r.at_ms <= *at_ms)
                .filter(|r| r.took_ms.is_none_or(|t| r.at_ms + t > *at_ms))
                .take(20)
                .map(|r| format!("{} {} since {} ms", r.method, r.key, r.at_ms - began))
                .collect();
            println!("  requests unanswered when it stopped: {stalled:#?}");
            let before = *at_ms - u128::from(LEASE_MS);
            let (count, worst) = canary.worst_in(before, *at_ms);
            println!(
                "  canary in the lease's last 10 s: {count} requests, slowest {worst} ms. A slowest near 10 s means LocalStack stalled too"
            );
            losses.push(LeaseLoss {
                node: *id,
                reason: reason.clone(),
            });
        }
    }
    losses
}

/// A read of an actor's table that says how it went, and goes on past a used budget.
fn audit_table(auditor: &mut Node, actor: &str) -> BTreeMap<u64, u64> {
    let began = now_ms();
    loop {
        let call = auditor.call_with_budget(actor, &Ask::Table, 45_000);
        match auditor.end_of(call) {
            Ok(bytes) => {
                let rows: Vec<(u64, u64)> = serde_json::from_slice(&bytes).unwrap();
                return rows.into_iter().collect();
            }
            Err(e) => {
                println!(
                    "{actor}: reading its table heard {e:?} after {} ms",
                    now_ms() - began
                );
                assert!(now_ms() - began < 240_000, "{actor} never answered");
            }
        }
    }
}

/// Each actor's owner record, and what its folder holds, by epoch.
fn bucket_summary(cloud: &Cloud, actors: &[String]) -> String {
    let mut out = String::new();
    for actor in actors {
        let segment = temperd_ownership::actor_segment(actor);
        let owner = cloud
            .found(&format!("actors/{segment}/owner.json"))
            .map(|f| String::from_utf8_lossy(&f.1).into_owned());
        let mut epochs: BTreeMap<u64, (u64, u64, u64)> = BTreeMap::new();
        for key in cloud.keys(&format!("actors/{segment}/e")) {
            if let Some(n) = temperd_storage::names::parse_key(actor, &key) {
                let e = epochs.entry(n.epoch).or_insert((0, 0, 0));
                e.0 += 1;
                e.1 = e.1.max(n.txid);
                if n.snapshot {
                    e.2 += 1;
                }
            }
        }
        out.push_str(&format!(
            "{actor}: owner {owner:?}; epoch (files, top txid, snapshots) {epochs:?}\n"
        ));
    }
    out
}

// ---- The load ----

struct Shape {
    /// Sends at each tick, and the wait after them. No wait is the shape in `messaging.rs`, which has no
    /// limit on its rate.
    sends: u64,
    tick: Option<Duration>,
    kill: bool,
}

fn run_load(name: &str, shape: &Shape) -> Option<Vec<LeaseLoss>> {
    let cloud = Cloud::new(name)?;
    let dir = Dir::new(name);
    let authority = Authority::new();
    let canary = Canary::start(&cloud);
    let mut nodes = BTreeMap::new();
    for id in 1..=3_u64 {
        nodes.insert(
            id,
            Node::start_with_messaging(
                &cloud,
                options(id, 1, dir.path(&format!("n{id}"))),
                authority.node(),
            ),
        );
    }
    for (id, node) in &mut nodes {
        node.must(&format!("here/{id}"), &Ask::Table);
    }
    let actors: Vec<String> = (0..24).map(|i| format!("worker/{i}")).collect();
    for (i, actor) in actors.iter().enumerate() {
        nodes
            .get_mut(&(1 + i as u64 % 3))
            .unwrap()
            .must(actor, &Ask::Table);
    }

    let began = now_ms();
    let start = time::monotonic();
    let run_for = Duration::from_millis(LEASE_MS * 2 + 5_000);
    let kill_at = Duration::from_secs(5);
    let mut killed = false;
    let mut sent: BTreeMap<u64, u64> = BTreeMap::new();
    let mut writes: BTreeSet<u64> = BTreeSet::new();
    let mut from_handlers: BTreeSet<u64> = BTreeSet::new();
    let mut next_message = 1_000_u64;
    let mut random = 0x2545_F491_4F6C_DD1D_u64;
    let mut names: BTreeMap<u64, u64> = BTreeMap::new();
    let mut actor_of: BTreeMap<u64, String> = BTreeMap::new();
    while time::monotonic() - start < run_for {
        if shape.kill && !killed && time::monotonic() - start >= kill_at {
            killed = true;
            nodes.get_mut(&3).unwrap().stop();
        }
        for _ in 0..shape.sends {
            random ^= random << 13;
            random ^= random >> 7;
            random ^= random << 17;
            let up = if killed { 2 } else { 3 };
            let from = 1 + random % up;
            let actor = actors[(random >> 8) as usize % actors.len()].clone();
            next_message += 1;
            let node = nodes.get_mut(&from).unwrap();
            if node.stopped.is_some() {
                continue;
            }
            if random >> 40 & 7 == 0 {
                let to = actors[(random >> 16) as usize % actors.len()].clone();
                let onward = next_message;
                next_message += 1;
                let call = node.call(&actor, &Ask::SendOn { to, id: onward });
                sent.insert(call, from);
                from_handlers.insert(onward);
                writes.insert(onward);
            } else {
                let id = next_message;
                let call = node.call(&actor, &Ask::Run { id });
                sent.insert(call, from);
                names.insert(call, id);
                actor_of.insert(id, actor);
                writes.insert(id);
            }
        }
        for node in nodes.values_mut() {
            node.pump(Duration::from_millis(5));
        }
        if let Some(tick) = shape.tick {
            spin(tick);
        }
    }
    println!(
        "{} sends and {} from handlers in {:?}",
        sent.len(),
        from_handlers.len(),
        time::monotonic() - start
    );
    let losses = report(&cloud, &canary, &nodes, shape.kill.then_some(3), began);

    // A handler's message spends up to its budget, and one whose handler died has no end.
    let settled = time::monotonic() + Duration::from_secs(25);
    while time::monotonic() < settled {
        for node in nodes.values_mut() {
            node.pause(Duration::from_millis(50));
        }
    }
    let mut ended: BTreeMap<u64, Result<Vec<u8>, SendError>> = BTreeMap::new();
    let mut never_ended = 0;
    for (call, from) in &sent {
        if shape.kill && *from == 3 {
            continue;
        }
        let node = nodes.get_mut(from).unwrap();
        if let Some(result) = node.ended.remove(call) {
            ended.insert(*call, result);
        } else {
            never_ended += 1;
        }
    }
    let mut ends: BTreeMap<&str, u64> = BTreeMap::new();
    let mut heard_never_ran = vec![];
    let mut heard_reply = vec![];
    let mut never_ran_why: BTreeMap<u64, String> = BTreeMap::new();
    for (call, end) in &ended {
        let kind = match end {
            Ok(_) => "reply",
            Err(SendError::NeverRan(_)) => "never ran",
            Err(SendError::Unknown(_)) => "unknown",
            Err(SendError::Handler(_)) => "handler error",
        };
        *ends.entry(kind).or_insert(0) += 1;
        let Some(id) = names.get(call) else { continue };
        match end {
            Ok(_) => heard_reply.push(*id),
            Err(SendError::NeverRan(why)) => {
                heard_never_ran.push(*id);
                never_ran_why.insert(*id, format!("{why:?}"));
            }
            _ => {}
        }
    }
    println!("ends {ends:?}; {never_ended} calls with no end from a node that lived");
    for (id, node) in &nodes {
        println!("node {id} before the audit: stopped {:?}", node.stopped);
    }
    let before_audit = bucket_summary(&cloud, &actors);

    // A new node reads every actor, whichever nodes still run. It may need to wait out a lease.
    let mut auditor =
        Node::start_with_messaging(&cloud, options(9, 1, dir.path("auditor")), authority.node());
    auditor.pause(Duration::from_secs(1));
    for node in nodes.values_mut() {
        node.stop();
    }
    let audited = now_ms();
    let mut table: BTreeMap<u64, String> = BTreeMap::new();
    let mut ran_twice = vec![];
    let mut per_actor_rows: BTreeMap<String, usize> = BTreeMap::new();
    for actor in &actors {
        let read_from = now_ms();
        let rows = audit_table(&mut auditor, actor);
        per_actor_rows.insert(actor.clone(), rows.len());
        let took = now_ms() - read_from;
        if took > 20_000 {
            println!("{actor}: {} rows took {took} ms to read", rows.len());
        }
        for (id, runs) in rows {
            if runs != 1 {
                ran_twice.push(format!("message {id} ran {runs} times in {actor}"));
            }
            if table.insert(id, actor.clone()).is_some() {
                ran_twice.push(format!("message {id} ran in two actors"));
            }
        }
    }
    println!(
        "{} rows read by a new node in {} ms",
        table.len(),
        now_ms() - audited
    );
    let most = STARTS.lock().unwrap().values().copied().max().unwrap_or(0);
    let replied_with_no_row: Vec<u64> = heard_reply
        .iter()
        .filter(|id| !table.contains_key(id))
        .copied()
        .collect();
    let never_ran_but_did: Vec<u64> = heard_never_ran
        .iter()
        .filter(|id| starts(**id) != 0 || table.contains_key(id))
        .copied()
        .collect();
    println!(
        "most starts of one message {most}; {} replied with no row; {} heard never-ran and ran; lease losses {losses:?}",
        replied_with_no_row.len(),
        never_ran_but_did.len()
    );
    canary.end();
    if !replied_with_no_row.is_empty() || !never_ran_but_did.is_empty() || never_ended > 0 {
        println!("--- what this run got wrong, by actor");
        let count_by_actor = |ids: &[u64]| {
            let mut by: BTreeMap<String, u64> = BTreeMap::new();
            for id in ids {
                *by.entry(actor_of.get(id).cloned().unwrap_or_default())
                    .or_insert(0) += 1;
            }
            by
        };
        println!(
            "replied with no row: {:?}",
            count_by_actor(&replied_with_no_row)
        );
        println!(
            "heard never-ran and ran: {:?}",
            count_by_actor(&never_ran_but_did)
        );
        let mut why: BTreeMap<&str, u64> = BTreeMap::new();
        for id in &never_ran_but_did {
            *why.entry(never_ran_why.get(id).map_or("?", String::as_str))
                .or_insert(0) += 1;
        }
        println!("what those heard: {why:?}");
        let in_starts = never_ran_but_did
            .iter()
            .filter(|id| starts(**id) != 0)
            .count();
        let in_table = never_ran_but_did
            .iter()
            .filter(|id| table.contains_key(id))
            .count();
        println!("of those, {in_starts} started in this process and {in_table} have a row");
        let replied_started = replied_with_no_row
            .iter()
            .filter(|id| starts(**id) != 0)
            .count();
        println!("of the replied with no row, {replied_started} started in this process");
        println!("rows by actor: {per_actor_rows:?}");
        println!("the bucket before the audit:\n{before_audit}");
        println!(
            "the bucket after the audit:\n{}",
            bucket_summary(&cloud, &actors)
        );
        let path = std::env::temp_dir().join(format!("{}.requests.log", cloud.bucket));
        let lines: Vec<String> = cloud
            .log()
            .iter()
            .filter(|r| !r.key.starts_with("canary"))
            .map(|r| {
                format!(
                    "{} node{} {} {} {} {:?} {:?}",
                    r.at_ms, r.client, r.method, r.key, r.query, r.status, r.took_ms
                )
            })
            .collect();
        std::fs::write(&path, lines.join("\n")).unwrap();
        println!("every request is in {}", path.display());
    }
    assert_eq!(ran_twice, Vec::<String>::new(), "a message ran twice");
    assert_eq!(most, 1, "a handler started twice");
    assert_eq!(
        replied_with_no_row,
        Vec::<u64>::new(),
        "an answered write is gone"
    );
    assert_eq!(
        never_ran_but_did,
        Vec::<u64>::new(),
        "a sender heard never-ran, and it ran"
    );
    assert!(ends.get("reply").copied().unwrap_or(0) > 0);
    Some(losses)
}

/// The shape in `messaging.rs`, with no limit on its rate.
#[test]
fn real_load_at_full_rate_with_a_node_killed_keeps_each_start_and_each_answer() {
    let shape = Shape {
        sends: 12,
        tick: None,
        kill: true,
    };
    let _ = run_load("loadfull", &shape);
}

/// The same with no kill, so that any lease lost has no dead node's actors to blame.
#[test]
fn real_load_at_full_rate_with_no_kill_keeps_each_start_and_each_answer() {
    let shape = Shape {
        sends: 12,
        tick: None,
        kill: false,
    };
    let _ = run_load("loadnokill", &shape);
}

/// The shape above paces itself by what comes back, so a slower store sends less. This sends ten times as
/// much at each tick, to reach what the loopback server sees at `opt-level = 1`.
#[test]
fn real_load_as_a_flood_with_a_node_killed_keeps_each_start_and_each_answer() {
    let shape = Shape {
        sends: 120,
        tick: None,
        kill: true,
    };
    let _ = run_load("loadflood", &shape);
}

/// About 100 sends a second, which this server carries without falling behind. No lease should go here,
/// so if one goes, it is not the server's slowness.
#[test]
fn a_paced_load_with_a_node_killed_loses_no_lease_on_a_survivor() {
    let shape = Shape {
        sends: 12,
        tick: Some(Duration::from_millis(100)),
        kill: true,
    };
    if let Some(losses) = run_load("loadpaced", &shape) {
        assert_eq!(
            losses.iter().map(|l| l.node).collect::<Vec<_>>(),
            Vec::<u64>::new(),
            "{losses:?}"
        );
    }
}

/// Control: a message run twice on purpose is what the check on starts must catch. So a `1` from the
/// tests above means something.
#[test]
fn control_a_message_sent_twice_shows_in_the_starts_and_the_table() {
    let Some(cloud) = Cloud::new("loadcontrol") else {
        return;
    };
    let dir = Dir::new("loadcontrol");
    let authority = Authority::new();
    let mut node =
        Node::start_with_messaging(&cloud, options(1, 1, dir.path("n1")), authority.node());
    node.must("here", &Ask::Table);
    node.must("a", &Ask::Run { id: 5 });
    node.must("a", &Ask::Run { id: 5 });
    let most = STARTS.lock().unwrap().values().copied().max().unwrap_or(0);
    let table = node.table("a");
    println!("{most} starts, table {table:?}");
    assert_eq!(most, 2);
    assert_eq!(table.get(&5), Some(&2));
}

/// Control: a lease with its renewals held shows up as a lease loss in the same report, with the writes
/// and the unanswered requests a real one would have, and a canary that says the server is fine.
#[test]
fn control_a_held_renewal_shows_as_a_lost_lease_with_a_healthy_canary() {
    let Some(cloud) = Cloud::new("loadheld") else {
        return;
    };
    let dir = Dir::new("loadheld");
    let authority = Authority::new();
    let canary = Canary::start(&cloud);
    let mut nodes = BTreeMap::new();
    let began = now_ms();
    let mut node =
        Node::start_with_messaging(&cloud, options(1, 1, dir.path("n1")), authority.node());
    node.must("here", &Ask::Table);
    node.recorder.hold("nodes/1.json");
    node.pause(Duration::from_millis(LEASE_MS + RENEW_MS));
    nodes.insert(1, node);
    let losses = report(&cloud, &canary, &nodes, None, began);
    let (count, worst) = canary.worst_in(began, now_ms());
    canary.end();
    nodes.get(&1).unwrap().recorder.lift();
    println!("canary {count} requests, slowest {worst} ms");
    assert_eq!(losses.len(), 1, "{losses:?}");
    assert!(losses[0].reason.contains("lease"), "{losses:?}");
    assert!(worst < 2_000, "the canary was slow too: {worst} ms");
}
