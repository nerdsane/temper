//! Durable timers across real processes: each node is its own operating-system process, on real
//! threads and real files, and the nodes talk over gRPC with mutual TLS on loopback. The bucket is a
//! loopback server in the test's process. Nothing carries a wake but the Router, and a `kill` here is
//! SIGKILL.
//!
//! This file sits inside the `messaging` test binary, so its tests run in the real-time lane. The
//! tests marked ignored are the child process and the measurements. Run those by hand, in release,
//! with nothing beside them:
//!
//!     cargo test --release -p temperd-runtime --test messaging -- --ignored --nocapture \
//!         --test-threads=1 --exact timer_workload::measure_entry_stall
use crate::common::{Authority, scratch_dir};
use crate::{Bucket, spin};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use temper_sdk::determinism::time;
use temperd_execution::Config;
use temperd_execution::actor::{Actor, Ctx, Timer};
use temperd_loopback::client;
use temperd_messaging::retry::send_with_budget;
use temperd_ownership::store::{Answer, Condition, ObjectStore, Operation};
use temperd_ownership::{Now, Process};
use temperd_postgres::{Commit, PostgresStore};
use temperd_runtime::{Event, MessagingOptions, Options, Runtime, Threads, Tls, spawn};

const PLAN: &str = "timer-node-plan.json";
const MINUTE_MS: u64 = 60_000;
const DAY_MS: u64 = 24 * 60 * MINUTE_MS;
/// The whole of what a call may spend retrying what can clear up.
const CALL_BUDGET_MS: u64 = 120_000;

// ---- The actor ----

#[derive(Debug, Serialize, Deserialize)]
enum Ask {
    /// One row, in the handler's transaction.
    Write,
    /// One row and a timer called `t`, replacing any earlier one.
    Set { at_ms: u64, id: u64 },
}

/// `timer_at` and `past_deadline` count the messages that start once a timer is due and before it
/// fires, so a check of the turn rule does not depend on how fast the machine is.
#[derive(Debug, Default)]
struct Worker {
    timer_at: Option<u64>,
    past_deadline: u64,
}
impl Actor for Worker {
    type Given = ();
    async fn activate(_given: &(), ctx: &mut Ctx) -> Result<Self, String> {
        ctx.get(b"hook")?;
        say(&Say::Loaded {
            actor: ctx.actor().to_owned(),
        });
        Ok(Self::default())
    }
    async fn handle(&mut self, _: &(), message: Vec<u8>, ctx: &mut Ctx) -> Result<Vec<u8>, String> {
        if self.timer_at.is_some_and(|at| Now::sample().wall_ms >= at) {
            self.past_deadline += 1;
        }
        ctx.put(b"row", b"0123456789abcdef")?;
        match serde_json::from_slice(&message).map_err(|e| e.to_string())? {
            Ask::Write => {}
            Ask::Set { at_ms, id } => {
                self.timer_at = Some(at_ms);
                ctx.set_timer("t", at_ms, &id.to_be_bytes(), 0)?;
            }
        }
        Ok(vec![])
    }
    async fn on_timer(&mut self, _: &(), ctx: &mut Ctx, timer: Timer) -> Result<(), String> {
        let id = u64::from_be_bytes(timer.payload.try_into().map_err(|_| "a bad payload")?);
        say(&Say::Fired {
            id,
            actor: ctx.actor().to_owned(),
            wall_ms: Now::sample().wall_ms,
            past_deadline: std::mem::take(&mut self.past_deadline),
        });
        self.timer_at = None;
        Ok(())
    }
}

// ---- What the parent and a node say to each other, a line of JSON each ----

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
struct Settings {
    idle_ms: u64,
    loading_limit: usize,
    elect: bool,
    scan_ms: u64,
    scanner_renew_ms: u64,
    scanner_expiry_ms: u64,
    rewake_ms: u64,
    rewake_cap_ms: u64,
    entry_limit_ms: u64,
    wake_limit: usize,
    peer_waiting_limit: usize,
}
impl Settings {
    /// Production's values, but for how soon an actor goes idle, which sets how long a test takes.
    fn real() -> Self {
        let execution = Config::default();
        let timers = execution.timers;
        Self {
            idle_ms: 5_000,
            loading_limit: execution.loading_limit,
            elect: timers.elect,
            scan_ms: timers.scan_ms,
            scanner_renew_ms: timers.scanner_renew_ms,
            scanner_expiry_ms: timers.scanner_expiry_ms,
            rewake_ms: timers.rewake_ms,
            rewake_cap_ms: timers.rewake_cap_ms,
            entry_limit_ms: timers.entry_limit_ms,
            wake_limit: timers.wake_limit,
            peer_waiting_limit: temperd_messaging::Config::default().peer_waiting_limit,
        }
    }
    /// Scans fast enough for a test in the real-time lane.
    fn quick() -> Self {
        Self {
            idle_ms: 300,
            scan_ms: 300,
            scanner_renew_ms: 300,
            scanner_expiry_ms: 3_000,
            rewake_ms: 1_000,
            rewake_cap_ms: 1_000,
            ..Self::real()
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct NodePlan {
    node: u64,
    boot: u64,
    endpoint: String,
    /// A Postgres database to keep everything in, in place of the server at `endpoint`.
    postgres: Option<PostgresPlan>,
    root: String,
    authority: Vec<u8>,
    certificate: Vec<u8>,
    key: Vec<u8>,
    settings: Settings,
}

#[derive(Debug, Serialize, Deserialize)]
struct PostgresPlan {
    url: String,
    commit: String,
}

/// What a load sends, one message for each number below its count.
#[derive(Clone, Debug, Serialize, Deserialize)]
enum Work {
    /// A new actor for each message, each setting a timer for this time, with a payload of its number.
    Populate {
        prefix: String,
        first_id: u64,
        at_ms: u64,
    },
    /// A row and no timer.
    Plain { actor: String },
    /// A timer each time, in a later minute than the entry the first one stored, so no more PUTs.
    Covered { actor: String },
    /// A timer each time, a minute earlier than the last, so each needs a new entry.
    NewEntry { actor: String },
    /// A timer each time, due at once, as an API server would set them. Each fires, which clears
    /// the entry, so the next one needs a new entry.
    DueAtOnce { actor: String, first_id: u64 },
    /// One timer on one actor.
    Timer { actor: String, at_ms: u64, id: u64 },
}
impl Work {
    fn message(&self, i: u64, began_wall_ms: u64, count: u64) -> (String, Ask) {
        let far = began_wall_ms + DAY_MS;
        match self {
            Self::Populate {
                prefix,
                first_id,
                at_ms,
            } => (
                format!("{prefix}-{i}"),
                Ask::Set {
                    at_ms: *at_ms,
                    id: first_id + i,
                },
            ),
            Self::Plain { actor } => (actor.clone(), Ask::Write),
            Self::Timer { actor, at_ms, id } => (
                actor.clone(),
                Ask::Set {
                    at_ms: *at_ms,
                    id: *id,
                },
            ),
            Self::Covered { actor } => (
                actor.clone(),
                Ask::Set {
                    at_ms: far + i,
                    id: i,
                },
            ),
            Self::NewEntry { actor } => (
                actor.clone(),
                Ask::Set {
                    at_ms: far + (count - i) * MINUTE_MS,
                    id: i,
                },
            ),
            Self::DueAtOnce { actor, first_id } => (
                actor.clone(),
                Ask::Set {
                    at_ms: Now::sample().wall_ms,
                    id: first_id + i,
                },
            ),
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
enum Order {
    Load {
        label: String,
        work: Work,
        count: u64,
        window: u64,
    },
    Report,
    /// Say how long the store calls took, and with `clear` forget them, so the next ask covers what follows.
    StoreTimes {
        clear: bool,
    },
    Exit,
}

/// How a load went, with latencies from the call to its end.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct LoadResult {
    label: String,
    ended_ok: u64,
    failed: u64,
    first_error: Option<String>,
    elapsed_ms: u64,
    p50_ms: f64,
    p99_ms: f64,
    max_ms: f64,
}
impl LoadResult {
    fn per_second(&self) -> f64 {
        (self.ended_ok + self.failed) as f64 * 1000.0 / self.elapsed_ms.max(1) as f64
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Report {
    highest_peer_waiting: usize,
    highest_arrivals_held: usize,
    over_peer_limit: u64,
    over_arrival_limit: u64,
    wakes_taken: u64,
    wakes_too_many: u64,
    wakes_dropped: u64,
    longest_step_ms: u64,
}

#[derive(Debug, Serialize, Deserialize)]
enum Say {
    Up,
    Loaded {
        actor: String,
    },
    Fired {
        id: u64,
        actor: String,
        wall_ms: u64,
        past_deadline: u64,
    },
    LoadEnded(LoadResult),
    Report(Report),
    StoreTimes(Vec<KindTimes>),
    Stopped(String),
}

/// How long the calls of one kind took, as the node saw them: from the call to its answer.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct KindTimes {
    kind: String,
    calls: u64,
    p50_ms: f64,
    p99_ms: f64,
    max_ms: f64,
}

/// A store that times each call it passes to the store under it.
#[derive(Debug)]
struct Timed {
    inner: Arc<dyn ObjectStore>,
    /// Microseconds for each call, by kind.
    took_us: Mutex<BTreeMap<&'static str, Vec<u64>>>,
}
impl Timed {
    fn new(inner: impl ObjectStore + 'static) -> Arc<Self> {
        Arc::new(Self {
            inner: Arc::new(inner),
            took_us: Mutex::new(BTreeMap::new()),
        })
    }
    fn kind(op: &Operation) -> &'static str {
        match op {
            Operation::Get { .. } => "get",
            Operation::Put {
                condition: Condition::Absent,
                ..
            } => "put-new",
            Operation::Put { .. } => "put-replace",
            Operation::List { .. } => "list",
            Operation::Delete { .. } => "delete",
        }
    }
    /// Every call so far, as one more kind called `all`. With `clear`, forget them.
    fn times(&self, clear: bool) -> Vec<KindTimes> {
        // A poisoned lock means a timing thread panicked, and then the numbers are not to be trusted.
        let mut guard = self.took_us.lock().unwrap();
        let mut all: Vec<u64> = guard.values().flatten().copied().collect();
        all.sort_unstable();
        let mut out = vec![];
        for (kind, took) in guard.iter_mut() {
            took.sort_unstable();
            out.push(kind_times(kind, took));
        }
        out.push(kind_times("all", &all));
        if clear {
            guard.clear();
        }
        out
    }
}
fn kind_times(kind: &str, sorted: &[u64]) -> KindTimes {
    KindTimes {
        kind: kind.to_owned(),
        calls: sorted.len() as u64,
        p50_ms: percentile(sorted, 0.50),
        p99_ms: percentile(sorted, 0.99),
        max_ms: percentile(sorted, 1.0),
    }
}
impl ObjectStore for Timed {
    fn execute<'a>(&'a self, op: &'a Operation) -> Answer<'a> {
        Box::pin(async move {
            let began = time::monotonic();
            let response = self.inner.execute(op).await;
            let took = (time::monotonic() - began).as_micros() as u64;
            self.took_us
                .lock()
                .unwrap()
                .entry(Self::kind(op))
                .or_default()
                .push(took);
            response
        })
    }
}

fn say(what: &Say) {
    println!("@{}", serde_json::to_string(what).unwrap());
}

// ---- A node's own process ----

struct Load {
    label: String,
    work: Work,
    count: u64,
    next: u64,
    window: u64,
    open: u64,
    began: Duration,
    began_wall_ms: u64,
    took_us: Vec<u64>,
    failed: u64,
    first_error: Option<String>,
}

fn percentile(sorted: &[u64], part: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let at = ((sorted.len() - 1) as f64 * part).round() as usize;
    sorted[at] as f64 / 1000.0
}

/// One node: it runs what its parent says, and says what its actors do. It ends when its parent
/// does, because its input closes.
#[test]
#[ignore = "a node process, which the tests here start"]
fn node_process() {
    let plan: NodePlan = serde_json::from_slice(&fs::read(PLAN).unwrap()).unwrap();
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let s = plan.settings;
    let mut execution = Config {
        idle_ms: s.idle_ms,
        loading_limit: s.loading_limit,
        ..Config::default()
    };
    execution.timers.elect = s.elect;
    execution.timers.scan_ms = s.scan_ms;
    execution.timers.scanner_renew_ms = s.scanner_renew_ms;
    execution.timers.scanner_expiry_ms = s.scanner_expiry_ms;
    execution.timers.rewake_ms = s.rewake_ms;
    execution.timers.rewake_cap_ms = s.rewake_cap_ms;
    execution.timers.entry_limit_ms = s.entry_limit_ms;
    execution.timers.wake_limit = s.wake_limit;
    let options = Options {
        process: Process {
            node: plan.node,
            boot: plan.boot,
        },
        address,
        root: plan.root.clone(),
        execution,
        storage: temperd_storage::Config::default(),
        threads: Threads::default(),
        record: false,
        shared: std::sync::Arc::new(()),
    };
    let mut messaging = MessagingOptions::new(
        listener,
        Tls {
            authority: plan.authority.clone(),
            certificate: plan.certificate.clone(),
            key: plan.key.clone(),
        },
    );
    messaging.config.peer_waiting_limit = s.peer_waiting_limit;
    let store = match &plan.postgres {
        Some(p) => {
            Timed::new(PostgresStore::new(&p.url, p.commit.parse::<Commit>().unwrap()).unwrap())
        }
        None => Timed::new(client(&plan.endpoint)),
    };
    let mut runtime =
        Runtime::<Worker>::start_with_messaging(options, store.clone(), messaging).unwrap();
    let events = runtime.take_events().unwrap();
    let (commands, from_parent) = mpsc::channel();
    spawn::thread("parent-input".into(), move || {
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            if commands.send(serde_json::from_str(&line).unwrap()).is_err() {
                return;
            }
        }
        let _ = commands.send(Order::Exit);
    })
    .unwrap();
    say(&Say::Up);

    let mut loads: Vec<Load> = vec![];
    let mut calls: BTreeMap<u64, (usize, Duration)> = BTreeMap::new();
    let mut next_call = 0;
    let fill = |load: &mut Load,
                index: usize,
                runtime: &Runtime<Worker>,
                calls: &mut BTreeMap<u64, (usize, Duration)>,
                next_call: &mut u64| {
        while load.open < load.window && load.next < load.count {
            let (actor, ask) = load.work.message(load.next, load.began_wall_ms, load.count);
            load.next += 1;
            load.open += 1;
            *next_call += 1;
            calls.insert(*next_call, (index, time::monotonic()));
            runtime.call(send_with_budget(
                *next_call,
                actor,
                serde_json::to_vec(&ask).unwrap(),
                None,
                CALL_BUDGET_MS,
                false,
            ));
        }
    };
    loop {
        while let Ok(command) = from_parent.try_recv() {
            match command {
                Order::Exit => {
                    runtime.stop();
                    return;
                }
                Order::Report => {
                    let counts = runtime.messaging_counts().unwrap_or_default();
                    let wakes = runtime.wake_counts();
                    say(&Say::Report(Report {
                        highest_peer_waiting: counts.highest_peer_waiting,
                        highest_arrivals_held: counts.highest_arrivals_held,
                        over_peer_limit: counts.over_peer_limit,
                        over_arrival_limit: counts.over_arrival_limit,
                        wakes_taken: wakes.taken,
                        wakes_too_many: wakes.too_many_waiting,
                        wakes_dropped: wakes.dropped,
                        longest_step_ms: runtime.longest_step_ms(),
                    }));
                }
                Order::StoreTimes { clear } => say(&Say::StoreTimes(store.times(clear))),
                Order::Load {
                    label,
                    work,
                    count,
                    window,
                } => {
                    let mut load = Load {
                        label,
                        work,
                        count,
                        next: 0,
                        window,
                        open: 0,
                        began: time::monotonic(),
                        began_wall_ms: Now::sample().wall_ms,
                        took_us: vec![],
                        failed: 0,
                        first_error: None,
                    };
                    let index = loads.len();
                    fill(&mut load, index, &runtime, &mut calls, &mut next_call);
                    loads.push(load);
                }
            }
        }
        let Ok(event) = events.recv_timeout(Duration::from_millis(2)) else {
            continue;
        };
        match event {
            Event::Finished { call, result } => {
                let Some((index, sent)) = calls.remove(&call) else {
                    continue;
                };
                let load = &mut loads[index];
                load.open -= 1;
                match result {
                    Ok(_) => load
                        .took_us
                        .push((time::monotonic() - sent).as_micros() as u64),
                    Err(e) => {
                        load.failed += 1;
                        load.first_error.get_or_insert(format!("{e:?}"));
                    }
                }
                fill(load, index, &runtime, &mut calls, &mut next_call);
                if load.open == 0 && load.next == load.count {
                    load.took_us.sort_unstable();
                    say(&Say::LoadEnded(LoadResult {
                        label: load.label.clone(),
                        ended_ok: load.took_us.len() as u64,
                        failed: load.failed,
                        first_error: load.first_error.clone(),
                        elapsed_ms: (time::monotonic() - load.began).as_millis() as u64,
                        p50_ms: percentile(&load.took_us, 0.50),
                        p99_ms: percentile(&load.took_us, 0.99),
                        max_ms: percentile(&load.took_us, 1.0),
                    }));
                }
            }
            Event::Stopped(reason) => say(&Say::Stopped(reason)),
            _ => {}
        }
    }
}

// ---- The parent ----

struct Proc {
    child: Child,
    stdin: ChildStdin,
}

struct Cluster {
    bucket: Bucket,
    dir: PathBuf,
    authority: Authority,
    procs: BTreeMap<u64, Proc>,
    says: Sender<(u64, Say)>,
    heard: Receiver<(u64, Say)>,
    /// Every firing: (id, node, wall clock).
    fired: Vec<(u64, u64, u64)>,
    /// The messages that started past each firing's deadline, by id.
    past_deadline: BTreeMap<u64, u64>,
    /// How many loads each node has run, and which actors.
    loaded: BTreeMap<u64, u64>,
    ended: BTreeMap<String, LoadResult>,
    reports: BTreeMap<u64, Report>,
    store_times: BTreeMap<u64, Vec<KindTimes>>,
    /// The Postgres database and commit setting the nodes use, when not the loopback bucket.
    postgres: Option<(String, String)>,
    stopped: Vec<(u64, String)>,
}
impl Cluster {
    fn new(name: &str) -> Self {
        let dir = scratch_dir("temperd-timers", name);
        let (says, heard) = mpsc::channel();
        Self {
            bucket: Bucket::new(),
            dir,
            authority: Authority::new(),
            procs: BTreeMap::new(),
            says,
            heard,
            fired: vec![],
            past_deadline: BTreeMap::new(),
            loaded: BTreeMap::new(),
            ended: BTreeMap::new(),
            reports: BTreeMap::new(),
            store_times: BTreeMap::new(),
            postgres: None,
            stopped: vec![],
        }
    }
    /// Start a node and wait until it holds a lease.
    fn start(&mut self, node: u64, boot: u64, settings: Settings) {
        let folder = self.dir.join(format!("node-{node}-{boot}"));
        fs::create_dir_all(&folder).unwrap();
        let tls = self.authority.node();
        fs::write(
            folder.join(PLAN),
            serde_json::to_vec(&NodePlan {
                node,
                boot,
                endpoint: self.bucket.endpoint.clone(),
                postgres: self
                    .postgres
                    .clone()
                    .map(|(url, commit)| PostgresPlan { url, commit }),
                root: self
                    .dir
                    .join(format!("root-{node}"))
                    .to_str()
                    .unwrap()
                    .to_owned(),
                authority: tls.authority,
                certificate: tls.certificate,
                key: tls.key,
                settings,
            })
            .unwrap(),
        )
        .unwrap();
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args([
                "timer_workload::node_process",
                "--exact",
                "--ignored",
                "--nocapture",
                "--test-threads=1",
            ])
            .current_dir(&folder)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap();
        let stdout = child.stdout.take().unwrap();
        let stdin = child.stdin.take().unwrap();
        let says = self.says.clone();
        spawn::thread(format!("node-{node}-output"), move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { return };
                // The test harness can print its own words in front of the first line.
                let Some(at) = line.find("@{").or_else(|| line.find("@\"")) else {
                    continue;
                };
                if let Ok(said) = serde_json::from_str::<Say>(&line[at + 1..])
                    && says.send((node, said)).is_err()
                {
                    return;
                }
            }
        })
        .unwrap();
        self.procs.insert(node, Proc { child, stdin });
        if self.postgres.is_some() {
            // The loopback server sees nothing then, so ask the node's own store wrapper for a write.
            let deadline = time::monotonic() + Duration::from_secs(60);
            loop {
                let wrote = self
                    .store_times(node, false)
                    .iter()
                    .any(|t| t.kind.starts_with("put") && t.calls > 0);
                if wrote {
                    return;
                }
                assert!(
                    time::monotonic() < deadline,
                    "node {node} wrote nothing in 60 s"
                );
                self.pass(200);
            }
        }
        let writes_before = self.lease_writes(node);
        self.until(&format!("node {node} takes a lease"), 60_000, |c| {
            c.lease_writes(node) > writes_before
        });
    }
    fn lease_writes(&self, node: u64) -> usize {
        let key = format!("nodes/{node}.json");
        self.bucket
            .store
            .writes()
            .iter()
            .filter(|w| w.key == key)
            .count()
    }
    fn kill(&mut self, node: u64) {
        if let Some(mut proc) = self.procs.remove(&node) {
            proc.child.kill().unwrap();
            proc.child.wait().unwrap();
        }
    }
    fn tell(&mut self, node: u64, command: &Order) {
        let stdin = &mut self.procs.get_mut(&node).unwrap().stdin;
        writeln!(stdin, "{}", serde_json::to_string(command).unwrap()).unwrap();
        stdin.flush().unwrap();
    }
    fn take(&mut self, node: u64, said: Say) {
        match said {
            Say::Up => {}
            Say::Loaded { .. } => *self.loaded.entry(node).or_default() += 1,
            Say::Fired {
                id,
                wall_ms,
                past_deadline,
                ..
            } => {
                self.fired.push((id, node, wall_ms));
                self.past_deadline.insert(id, past_deadline);
            }
            Say::LoadEnded(result) => {
                self.ended.insert(result.label.clone(), result);
            }
            Say::Report(report) => {
                self.reports.insert(node, report);
            }
            Say::StoreTimes(times) => {
                self.store_times.insert(node, times);
            }
            Say::Stopped(reason) => self.stopped.push((node, reason)),
        }
    }
    /// Take what the nodes have said, for no longer than this.
    fn pump(&mut self, how_long: Duration) {
        if let Ok((node, said)) = self.heard.recv_timeout(how_long) {
            self.take(node, said);
        }
        while let Ok((node, said)) = self.heard.try_recv() {
            self.take(node, said);
        }
    }
    fn until(&mut self, what: &str, limit_ms: u64, mut done: impl FnMut(&Self) -> bool) {
        let deadline = time::monotonic() + Duration::from_millis(limit_ms);
        while !done(self) {
            assert!(
                time::monotonic() < deadline,
                "{what}: not within {limit_ms} ms. {} firings, stopped {:?}, reports {:?}",
                self.fired.len(),
                self.stopped,
                self.reports
            );
            self.pump(Duration::from_millis(20));
        }
    }
    /// Take what the nodes say while this much time passes.
    fn pass(&mut self, ms: u64) {
        let end = time::monotonic() + Duration::from_millis(ms);
        while time::monotonic() < end {
            self.pump(Duration::from_millis(20));
        }
    }
    /// Run a load on a node and wait for it to end.
    fn load(&mut self, node: u64, label: &str, work: Work, count: u64, window: u64) -> LoadResult {
        self.start_load(node, label, work, count, window);
        self.end_of_load(label)
    }
    fn start_load(&mut self, node: u64, label: &str, work: Work, count: u64, window: u64) {
        self.tell(
            node,
            &Order::Load {
                label: label.to_owned(),
                work,
                count,
                window,
            },
        );
    }
    fn end_of_load(&mut self, label: &str) -> LoadResult {
        self.until(&format!("load {label} ends"), 1_800_000, |c| {
            c.ended.contains_key(label)
        });
        self.ended[label].clone()
    }
    fn report(&mut self, node: u64) -> Report {
        self.reports.remove(&node);
        self.tell(node, &Order::Report);
        self.until(&format!("node {node} reports"), 60_000, |c| {
            c.reports.contains_key(&node)
        });
        self.reports[&node].clone()
    }
    /// How long the node's store calls took since the last `clear`.
    fn store_times(&mut self, node: u64, clear: bool) -> Vec<KindTimes> {
        self.store_times.remove(&node);
        self.tell(node, &Order::StoreTimes { clear });
        self.until(&format!("node {node} gives store times"), 60_000, |c| {
            c.store_times.contains_key(&node)
        });
        self.store_times.remove(&node).unwrap_or_default()
    }
    fn fired_ids(&self, ids: std::ops::Range<u64>) -> BTreeSet<u64> {
        self.fired
            .iter()
            .map(|(id, _, _)| *id)
            .filter(|id| ids.contains(id))
            .collect()
    }
    /// Entry keys stored and deleted so far.
    fn entry_requests(&self) -> (BTreeSet<String>, BTreeSet<String>) {
        let requests = self.bucket.store.requests();
        let keys = |method: &str| {
            requests
                .iter()
                .filter(|r| r.method == method && is_entry(&r.key))
                .map(|r| r.key.clone())
                .collect::<BTreeSet<_>>()
        };
        (keys("PUT"), keys("DELETE"))
    }
    fn entry_puts(&self) -> usize {
        self.bucket
            .store
            .writes()
            .iter()
            .filter(|w| is_entry(&w.key))
            .count()
    }
    fn wait_for_scanner(&mut self) {
        let store = self.bucket.store.clone();
        self.until("a node takes the scanner record", 60_000, move |_| {
            store.writes().iter().any(|w| w.key == "wake/scanner.json")
        });
    }
}
impl Drop for Cluster {
    fn drop(&mut self) {
        for node in self.procs.keys().copied().collect::<Vec<_>>() {
            self.kill(node);
        }
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn is_entry(key: &str) -> bool {
    key.starts_with("wake/") && key != "wake/scanner.json"
}
fn now_wall() -> u64 {
    Now::sample().wall_ms
}
fn machine_load() -> String {
    fs::read_to_string(Path::new("/proc/loadavg")).unwrap_or_default()
}

/// Node 1 scans. Nodes 2 and 3 hold actors with timers, which then go idle and unload.
fn scanner_and_two_holders(
    name: &str,
    settings: Settings,
    each: u64,
    after_ms: u64,
) -> (Cluster, u64) {
    let mut c = Cluster::new(name);
    c.start(1, 1, settings);
    c.wait_for_scanner();
    c.start(2, 1, settings);
    c.start(3, 1, settings);
    let at_ms = now_wall() + after_ms;
    for (node, first_id) in [(2, 0), (3, each)] {
        let result = c.load(
            node,
            &format!("populate-{node}"),
            Work::Populate {
                prefix: format!("n{node}"),
                first_id,
                at_ms,
            },
            each,
            8,
        );
        assert_eq!(result.failed, 0, "{result:?}");
    }
    (c, at_ms)
}

// ---- The checks, in the real-time lane ----

/// One scanner sends every wake, and each actor loads on the node its record names, with no message
/// and no simulator. This is step 9 of the plan.
#[test]
fn one_scanner_process_wakes_actors_held_by_other_processes() {
    let each = 15;
    let (mut c, at_ms) = scanner_and_two_holders("cross", Settings::quick(), each, 6_000);
    let total = 2 * each;
    let loads_before = c.loaded.clone();
    c.until("every timer fires", 60_000, |c| {
        c.fired_ids(0..total).len() as u64 == total
    });
    for (id, node, wall) in &c.fired {
        assert!(*wall >= at_ms, "timer {id} fired {} ms early", at_ms - wall);
        let holder = if *id < each { 2 } else { 3 };
        assert_eq!(*node, holder, "timer {id} fired on node {node}");
    }
    assert_eq!(
        c.fired.len() as u64,
        total,
        "each fired once: {:?}",
        c.fired
    );
    let scanner = c.report(1);
    println!("scanner: {scanner:?}");
    assert!(
        scanner.wakes_taken >= total,
        "the scanner's wakes reached their actors: {scanner:?}"
    );
    for node in [2, 3] {
        let holder = c.report(node);
        assert_eq!(holder.wakes_taken, 0, "only the scanner sends: {holder:?}");
        assert!(
            c.loaded[&node] > loads_before.get(&node).copied().unwrap_or(0),
            "node {node} loaded again"
        );
    }
    // Each entry goes after a check passes on the node that fired it.
    let (puts, _) = c.entry_requests();
    assert_eq!(puts.len() as u64, total);
    c.until("every entry is deleted", 30_000, |c| {
        let (puts, deletes) = c.entry_requests();
        puts.is_subset(&deletes)
    });
}

/// The control for the check above: with no scanner, nothing brings the actors back. So the firings
/// there come from wakes, and the entries stay.
#[test]
fn with_no_scanner_an_unloaded_actor_stays_unloaded_and_its_entry_stays() {
    let settings = Settings {
        elect: false,
        ..Settings::quick()
    };
    let mut c = Cluster::new("none");
    c.start(1, 1, settings);
    c.start(2, 1, settings);
    let at_ms = now_wall() + 2_000;
    let result = c.load(
        2,
        "populate",
        Work::Populate {
            prefix: "n2".into(),
            first_id: 0,
            at_ms,
        },
        10,
        8,
    );
    assert_eq!(result.failed, 0, "{result:?}");
    c.pass(2_000);
    // Those still loaded fire. Those that unload in time do not, and every one must unload first.
    let wait = c.fired.len();
    c.pass(6_000);
    assert_eq!(
        c.fired.len(),
        wait,
        "something woke an actor: {:?}",
        c.fired
    );
    let (puts, deletes) = c.entry_requests();
    assert_eq!(puts.len(), 10);
    assert_eq!(
        puts.difference(&deletes).count() as u64,
        10 - c.fired.len() as u64,
        "an unfired timer's entry stays"
    );
    assert!(
        c.fired.len() < 10,
        "no actor unloaded in time: {:?}",
        c.fired
    );
}

/// F2 with the scanner dead: another process takes the record, and no timer is lost.
#[test]
fn killing_the_scanner_process_moves_the_scan_to_another_process() {
    let each = 10;
    let (mut c, _) = scanner_and_two_holders("killscan", Settings::quick(), each, 10_000);
    let total = 2 * each;
    c.kill(1);
    let lists_before = c.lists();
    c.until("every timer fires", 90_000, |c| {
        c.fired_ids(0..total).len() as u64 == total
    });
    assert!(c.lists() > lists_before, "another node scanned");
    let (two, three) = (c.report(2), c.report(3));
    println!("after the kill: node 2 {two:?}, node 3 {three:?}");
    assert!(
        two.wakes_taken + three.wakes_taken >= total,
        "a surviving node's wakes reached the actors: {two:?} {three:?}"
    );
}

impl Cluster {
    fn lists(&self) -> usize {
        self.bucket
            .store
            .requests()
            .iter()
            .filter(|r| r.method == "LIST" && r.key.starts_with("wake/"))
            .count()
    }
}

/// F2 with the holder dead: its lease runs out, the scanner's node claims its actors and fires them.
#[test]
fn killing_a_holder_process_moves_its_actors_when_its_lease_ends() {
    let each = 10;
    let (mut c, _) = scanner_and_two_holders("killholder", Settings::quick(), each, 4_000);
    let total = 2 * each;
    c.kill(3);
    c.until("every timer fires", 90_000, |c| {
        c.fired_ids(0..total).len() as u64 == total
    });
    let moved = c
        .fired
        .iter()
        .filter(|(id, node, _)| *id >= each && *node != 3)
        .count() as u64;
    assert!(
        moved >= each,
        "node 3's timers fired elsewhere: {:?}",
        c.fired
    );
}

/// F5: every process dies past the deadlines, and new nodes with empty disks and new names fire
/// everything from the bucket alone.
#[test]
fn a_whole_cluster_killed_and_replaced_fires_what_came_due() {
    let each = 10;
    let (mut c, at_ms) = scanner_and_two_holders("killall", Settings::quick(), each, 3_000);
    let total = 2 * each;
    let before = c.fired.len();
    for node in [1, 2, 3] {
        c.kill(node);
    }
    while now_wall() < at_ms + 1_000 {
        spin(Duration::from_millis(50));
    }
    c.pump(Duration::from_millis(50));
    let settings = Settings::quick();
    c.start(11, 1, settings);
    c.start(12, 1, settings);
    c.until("every timer fires on the new nodes", 90_000, |c| {
        c.fired_ids(0..total).len() as u64 == total
    });
    let new_nodes = c.fired.iter().filter(|(_, node, _)| *node > 10).count();
    let by_node: BTreeMap<u64, usize> = c.fired.iter().fold(BTreeMap::new(), |mut m, (_, n, _)| {
        *m.entry(*n).or_default() += 1;
        m
    });
    println!("firings by node: {by_node:?}, {before} before the kill");
    assert!(new_nodes as u64 + before as u64 >= total);
}

/// Decision 1's cost, as a floor no machine can beat: with entry PUTs taking 20 ms, an actor that
/// needs a new entry for every message takes at least 20 ms for each, and one that needs none does not.
#[test]
fn each_change_that_needs_an_entry_waits_for_its_put() {
    let mut c = Cluster::new("stall");
    let settings = Settings {
        idle_ms: 60_000,
        ..Settings::quick()
    };
    c.start(1, 1, settings);
    c.bucket.store.delay(Some("PUT"), "wake/2", 20);
    let count = 60;
    let plain = c.load(1, "plain", Work::Plain { actor: "a".into() }, count, 16);
    let before = c.entry_puts();
    let new = c.load(1, "new", Work::NewEntry { actor: "b".into() }, count, 16);
    let puts = c.entry_puts() - before;
    assert_eq!(new.failed, 0, "{new:?}");
    assert_eq!(puts as u64, count, "each message stored an entry");
    assert!(
        new.elapsed_ms >= count * 20,
        "{count} entries of 20 ms took {} ms",
        new.elapsed_ms
    );
    println!("plain {plain:?}\nnew entries {new:?}");
    // One entry at the start, and none for the later deadlines after it.
    let before = c.entry_puts();
    let covered = c.load(1, "covered", Work::Covered { actor: "d".into() }, count, 16);
    assert_eq!(covered.failed, 0, "{covered:?}");
    assert_eq!(
        c.entry_puts() - before,
        1,
        "a later deadline stores nothing"
    );
}

/// An entry PUT the bucket never answers holds its own actor to the entry limit, fails that message,
/// and leaves another actor on the node alone.
#[test]
fn a_stuck_entry_put_holds_its_own_actor_and_no_other() {
    let mut c = Cluster::new("stuck");
    let settings = Settings {
        idle_ms: 60_000,
        entry_limit_ms: 3_000,
        ..Settings::quick()
    };
    c.start(1, 1, settings);
    c.load(
        1,
        "warm",
        Work::Plain {
            actor: "beside".into(),
        },
        1,
        1,
    );
    c.bucket.store.delay(Some("PUT"), "wake/2", 3_600_000);
    c.start_load(
        1,
        "stuck",
        Work::NewEntry {
            actor: "busy".into(),
        },
        1,
        1,
    );
    let beside = c.load(
        1,
        "beside",
        Work::Plain {
            actor: "beside".into(),
        },
        20,
        1,
    );
    assert_eq!(beside.failed, 0, "{beside:?}");
    assert!(
        !c.ended.contains_key("stuck"),
        "the other actor finished {beside:?} before the limit ended the stuck run"
    );
    c.until("the entry limit ends the stuck run", 30_000, |c| {
        c.ended.contains_key("stuck")
    });
    let stuck = c.end_of_load("stuck");
    println!("stuck: {stuck:?}, beside: {beside:?}");
    assert_eq!(stuck.failed, 1, "{stuck:?}");
    assert!(
        stuck
            .first_error
            .as_deref()
            .unwrap_or("")
            .contains("Handler"),
        "{stuck:?}"
    );
    assert!(stuck.elapsed_ms >= 3_000, "{stuck:?}");
    // The bucket recovers, and so does the actor.
    c.bucket.store.no_delays();
    let again = c.load(
        1,
        "again",
        Work::NewEntry {
            actor: "busy".into(),
        },
        3,
        1,
    );
    assert_eq!(again.failed, 0, "{again:?}");
}

/// G5's second and decision 4 under load. The mailbox holds hundreds of messages when the timer comes
/// due, and the timer goes ahead of them. A timer that waited its way through them would see hundreds
/// of messages start past its deadline.
#[test]
fn a_due_timer_takes_its_turn_beside_a_flood_of_messages() {
    let mut c = Cluster::new("flood");
    let settings = Settings {
        idle_ms: 60_000,
        ..Settings::quick()
    };
    c.start(1, 1, settings);
    c.load(1, "first", Work::Plain { actor: "a".into() }, 1, 1);
    let at_ms = now_wall() + 150;
    c.tell_timer(1, "a", at_ms, 7);
    c.start_load(1, "flood", Work::Plain { actor: "a".into() }, 3_000, 900);
    c.until("the timer fires", 60_000, |c| !c.fired.is_empty());
    let late = c.fired[0].2.saturating_sub(at_ms);
    let past = c.past_deadline[&7];
    println!("beside a flood a timer fired {late} ms late, with {past} messages past its deadline");
    assert!(
        !c.ended.contains_key("flood"),
        "the flood ended first, so this shows nothing"
    );
    assert!(past <= 16, "{past} messages went ahead of a due timer");
}

impl Cluster {
    /// One timer on one named actor, by way of a one-message load.
    fn tell_timer(&mut self, node: u64, actor: &str, at_ms: u64, id: u64) {
        self.start_load(
            node,
            &format!("timer-{id}"),
            Work::Timer {
                actor: actor.to_owned(),
                at_ms,
                id,
            },
            1,
            1,
        );
    }
}

// ---- The measurements. Each prints lines that start `RESULT`. ----

fn result_line(what: &str) {
    println!("RESULT {what}");
}

/// What an entry PUT costs a busy actor, at bucket latencies from nothing to 50 ms.
#[test]
#[ignore = "a measurement, run by hand"]
fn measure_entry_stall() {
    result_line(&format!("machine load before: {}", machine_load().trim()));
    for added in [0_u64, 20, 50] {
        let mut c = Cluster::new("measure");
        let settings = Settings {
            idle_ms: 600_000,
            ..Settings::real()
        };
        c.start(1, 1, settings);
        if added > 0 {
            // Every request, as a slower bucket would be, and not the entries alone.
            c.bucket.store.delay(None, "", added);
        }
        // Enough of each to last a few seconds at the rate it can reach.
        let count = |plain: u64, per_rtt: u64| if added == 0 { plain } else { per_rtt };
        let modes: Vec<(&str, Work, u64, u64)> = vec![
            (
                "plain",
                Work::Plain {
                    actor: "plain".into(),
                },
                count(4_000, 2_000),
                32,
            ),
            (
                "covered",
                Work::Covered {
                    actor: "covered".into(),
                },
                count(4_000, 2_000),
                32,
            ),
            (
                "new-entry",
                Work::NewEntry {
                    actor: "new".into(),
                },
                count(1_500, 200),
                32,
            ),
            (
                "due-at-once",
                Work::DueAtOnce {
                    actor: "due".into(),
                    first_id: 1 << 32,
                },
                count(1_500, 200),
                32,
            ),
        ];
        for (name, work, n, window) in modes {
            let label = format!("{name}-{added}");
            let puts = c.entry_puts();
            let fired = c.fired.len();
            c.start_load(
                1,
                &format!("{label}-beside"),
                Work::Plain {
                    actor: format!("beside-{name}"),
                },
                n / 4,
                1,
            );
            let r = c.load(1, &label, work, n, window);
            let b = c.end_of_load(&format!("{label}-beside"));
            let settle = time::monotonic() + Duration::from_secs(2);
            while time::monotonic() < settle {
                c.pump(Duration::from_millis(20));
            }
            result_line(&format!(
                "stall added_ms={added} mode={name} messages={} failed={} per_second={:.1} reply_p50_ms={:.1} reply_p99_ms={:.1} reply_max_ms={:.1} entry_puts={} firings={} beside_p50_ms={:.1} beside_p99_ms={:.1} beside_per_second={:.1} first_error={:?}",
                r.ended_ok,
                r.failed,
                r.per_second(),
                r.p50_ms,
                r.p99_ms,
                r.max_ms,
                c.entry_puts() - puts,
                c.fired.len() - fired,
                b.p50_ms,
                b.p99_ms,
                b.per_second(),
                r.first_error,
            ));
        }
        let report = c.report(1);
        result_line(&format!(
            "stall added_ms={added} longest_core_step_ms={}",
            report.longest_step_ms
        ));
    }
    result_line(&format!("machine load after: {}", machine_load().trim()));
}

/// The "No timer" row of `docs/timers.md`: one actor taking 32 messages at a time, with a second actor
/// beside it sending one at a time, on the in-process loopback server with no added delay. Each run
/// prints one `RESULT reply` line with the replies' p50 and p99, and one `RESULT store` line for each
/// kind of store call, from the node's timing wrapper.
#[test]
#[ignore = "a measurement, run by hand"]
fn measure_reply_times_no_timer() {
    result_line(&format!("machine load before: {}", machine_load().trim()));
    let mut c = Cluster::new("reply-times");
    // With TEMPERD_POSTGRES_URL set at build time, as the Postgres runner does, the nodes keep everything in that
    // database, at the commit setting in TEMPERD_POSTGRES_COMMIT, also read at build time (default local). Otherwise they use
    // the loopback server in this process.
    let mut store_name = "loopback".to_owned();
    if let Ok(url) = option_env!("TEMPERD_POSTGRES_URL").ok_or(()) {
        let commit = option_env!("TEMPERD_POSTGRES_COMMIT")
            .unwrap_or("local")
            .to_owned();
        let store = PostgresStore::new(url, commit.parse::<Commit>().unwrap()).unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(store.create_table()).unwrap();
        let read_back = runtime.block_on(store.session_commit()).unwrap();
        assert_eq!(read_back, commit, "the session's commit setting");
        store_name = format!("postgres commit={read_back}");
        c.postgres = Some((url.to_owned(), commit));
    }
    result_line(&format!("store {store_name}"));
    let settings = Settings {
        idle_ms: 600_000,
        ..Settings::real()
    };
    c.start(1, 1, settings);
    let (n, window) = (4_000, 32);
    // Load the actors once, outside what is timed.
    c.load(
        1,
        "warm-busy",
        Work::Plain {
            actor: "plain".into(),
        },
        64,
        32,
    );
    c.load(
        1,
        "warm-beside",
        Work::Plain {
            actor: "beside-plain".into(),
        },
        8,
        1,
    );
    c.store_times(1, true);
    c.start_load(
        1,
        "beside",
        Work::Plain {
            actor: "beside-plain".into(),
        },
        n / 4,
        1,
    );
    let r = c.load(
        1,
        "plain",
        Work::Plain {
            actor: "plain".into(),
        },
        n,
        window,
    );
    let b = c.end_of_load("beside");
    let times = c.store_times(1, false);
    result_line(&format!(
        "reply mode=plain messages={} failed={} per_second={:.1} reply_p50_ms={:.1} reply_p99_ms={:.1} reply_max_ms={:.1} beside_p50_ms={:.1} beside_p99_ms={:.1} first_error={:?}",
        r.ended_ok,
        r.failed,
        r.per_second(),
        r.p50_ms,
        r.p99_ms,
        r.max_ms,
        b.p50_ms,
        b.p99_ms,
        r.first_error,
    ));
    for t in times {
        result_line(&format!(
            "store kind={} calls={} p50_ms={:.2} p99_ms={:.2} max_ms={:.2}",
            t.kind, t.calls, t.p50_ms, t.p99_ms, t.max_ms
        ));
    }
    result_line(&format!("machine load after: {}", machine_load().trim()));
}

/// How long a message waits when the bucket does not answer its entry's PUT, at the real limit.
#[test]
#[ignore = "a measurement, run by hand"]
fn measure_stuck_entry_at_the_real_limit() {
    let mut c = Cluster::new("measure-stuck");
    let settings = Settings {
        idle_ms: 600_000,
        ..Settings::real()
    };
    c.start(1, 1, settings);
    c.load(
        1,
        "warm",
        Work::Plain {
            actor: "beside".into(),
        },
        1,
        1,
    );
    c.load(
        1,
        "warm2",
        Work::Plain {
            actor: "busy".into(),
        },
        1,
        1,
    );
    c.bucket.store.delay(Some("PUT"), "wake/2", 3_600_000);
    c.start_load(
        1,
        "stuck",
        Work::NewEntry {
            actor: "busy".into(),
        },
        1,
        1,
    );
    c.start_load(
        1,
        "behind",
        Work::Plain {
            actor: "busy".into(),
        },
        8,
        8,
    );
    let beside = c.load(
        1,
        "beside",
        Work::Plain {
            actor: "beside".into(),
        },
        200,
        1,
    );
    let stuck = c.end_of_load("stuck");
    let behind = c.end_of_load("behind");
    result_line(&format!(
        "stuck-entry limit_ms=30000 stuck_ended_ms={} error={:?} behind_p50_ms={:.0} behind_max_ms={:.0} behind_failed={} beside_p50_ms={:.1} beside_max_ms={:.1} beside_failed={}",
        stuck.elapsed_ms,
        stuck.first_error,
        behind.p50_ms,
        behind.max_ms,
        behind.failed,
        beside.p50_ms,
        beside.max_ms,
        beside.failed,
    ));
}

/// A scan at production's settings over this many actors due in one minute, held by two other nodes.
fn measure_scan(actors: u64, build_minutes: u64) {
    let mut c = Cluster::new("measure-scan");
    let settings = Settings::real();
    c.start(1, 1, settings);
    c.wait_for_scanner();
    c.start(2, 1, settings);
    c.start(3, 1, settings);
    // The minute everything comes due in, past the time it takes to build them and for them to unload.
    let at_ms = (now_wall() / MINUTE_MS + build_minutes + 1) * MINUTE_MS + 1_000;
    let began = time::monotonic();
    let each = actors / 2;
    for (node, first_id) in [(2, 0), (3, each)] {
        c.start_load(
            node,
            &format!("populate-{node}"),
            Work::Populate {
                prefix: format!("n{node}"),
                first_id,
                at_ms,
            },
            each,
            64,
        );
    }
    let two = c.end_of_load("populate-2");
    let three = c.end_of_load("populate-3");
    let built = now_wall();
    result_line(&format!(
        "scan actors={actors} built_in_ms={} per_second={:.0} failed={} left_before_deadline_ms={}",
        (time::monotonic() - began).as_millis(),
        two.per_second() + three.per_second(),
        two.failed + three.failed,
        at_ms as i64 - built as i64,
    ));
    assert!(
        built + settings.idle_ms < at_ms,
        "not idle before the deadline, so build_minutes is too small"
    );
    let total = 2 * each;
    let from_ms = time::monotonic().as_millis();
    let mut marks = BTreeMap::new();
    while (c.fired_ids(0..total).len() as u64) < total {
        c.pump(Duration::from_millis(100));
        let done = c.fired_ids(0..total).len() as u64;
        for part in [10, 50, 90, 100] {
            if done * 100 >= total * part && !marks.contains_key(&part) {
                marks.insert(part, now_wall().saturating_sub(at_ms));
            }
        }
        assert!(
            now_wall() < at_ms + 40 * MINUTE_MS,
            "{done} of {total} after 40 minutes"
        );
    }
    let to_ms = time::monotonic().as_millis();
    let reports: Vec<_> = [1, 2, 3].into_iter().map(|n| (n, c.report(n))).collect();
    let gaps: Vec<_> = [1, 2, 3]
        .into_iter()
        .map(|n| c.bucket.longest_renewal_gap(n, from_ms, to_ms))
        .collect();
    let by_node: BTreeMap<u64, usize> = c.fired.iter().fold(BTreeMap::new(), |mut m, (_, n, _)| {
        *m.entry(*n).or_default() += 1;
        m
    });
    result_line(&format!(
        "scan actors={actors} late_ms_at_percent={marks:?} firings={} by_node={by_node:?} list_requests={} longest_renewal_gap_ms={gaps:?}",
        c.fired.len(),
        c.lists(),
    ));
    for (node, r) in reports {
        result_line(&format!("scan actors={actors} node={node} {r:?}"));
    }
    result_line(&format!("machine load after: {}", machine_load().trim()));
}

#[test]
#[ignore = "a measurement, run by hand"]
fn measure_scan_1000() {
    measure_scan(1_000, 1);
}
#[test]
#[ignore = "a measurement, run by hand"]
fn measure_scan_3000() {
    measure_scan(3_000, 2);
}
#[test]
#[ignore = "a measurement, run by hand"]
fn measure_scan_12000() {
    measure_scan(12_000, 4);
}

/// How close real scans get to the limit on waiting sends, against a peer slow to claim. Everything
/// here is at production's settings but the bucket: claims take `claim_ms`, and node 2 loads
/// `loading_limit` actors at once. Ends once a send passes the limit, or at `minutes`.
fn measure_waiting_sends(
    actors: u64,
    build_minutes: u64,
    claim_ms: u64,
    loading_limit: usize,
    minutes: u64,
) {
    let mut c = Cluster::new("measure-waiting");
    let settings = Settings::real();
    c.start(1, 1, settings);
    c.wait_for_scanner();
    c.start(
        2,
        1,
        Settings {
            loading_limit,
            ..settings
        },
    );
    let at_ms = (now_wall() / MINUTE_MS + build_minutes + 1) * MINUTE_MS + 1_000;
    let populate = c.load(
        2,
        "populate",
        Work::Populate {
            prefix: "slow".into(),
            first_id: 0,
            at_ms,
        },
        actors,
        64.min(loading_limit as u64 * 8).max(1),
    );
    let built = now_wall();
    result_line(&format!(
        "waiting actors={actors} claim_ms={claim_ms} loading_limit={loading_limit} build_ms={} failed={} left_before_deadline_ms={}",
        populate.elapsed_ms,
        populate.failed,
        at_ms as i64 - built as i64,
    ));
    assert!(
        built + settings.idle_ms < at_ms,
        "not idle before the deadline, so build_minutes is too small"
    );
    c.bucket.store.delay(Some("PUT"), "/owner.json", claim_ms);
    let end = at_ms + minutes * MINUTE_MS;
    let mut last = now_wall();
    loop {
        c.pump(Duration::from_millis(200));
        let now = now_wall();
        if now - last >= 30_000 {
            last = now;
            let r = c.report(1);
            let holder = c.report(2);
            result_line(&format!(
                "waiting at_s={} fired={} sender {r:?} holder arrivals={} step={}",
                (now as i64 - at_ms as i64) / 1000,
                c.fired_ids(0..actors).len(),
                holder.highest_arrivals_held,
                holder.longest_step_ms,
            ));
            if r.over_peer_limit > 0 {
                break;
            }
        }
        if now > end {
            break;
        }
    }
    let r = c.report(1);
    let fired_when_bucket_recovered = c.fired_ids(0..actors).len();
    result_line(&format!(
        "waiting end claim_ms={claim_ms} loading_limit={loading_limit} fired={fired_when_bucket_recovered} of {actors} sender {r:?}",
    ));
    // The bucket recovers. Does every actor get its wake, with the limit still at its real value?
    c.bucket.store.no_delays();
    let recovered = now_wall();
    let limit = recovered + 25 * MINUTE_MS;
    while (c.fired_ids(0..actors).len() as u64) < actors && now_wall() < limit {
        c.pump(Duration::from_millis(200));
    }
    let r = c.report(1);
    result_line(&format!(
        "waiting recovered claim_ms={claim_ms} loading_limit={loading_limit} fired={} of {actors} after_ms={} sender {r:?}",
        c.fired_ids(0..actors).len(),
        now_wall() - recovered,
    ));
    result_line(&format!("machine load after: {}", machine_load().trim()));
}

#[test]
#[ignore = "a measurement, run by hand"]
fn measure_waiting_sends_slow_claims() {
    measure_waiting_sends(12_000, 4, 5_000, Settings::real().loading_limit, 15);
}
/// Claims slow but inside the request limit of 2 s, so that they succeed.
#[test]
#[ignore = "a measurement, run by hand"]
fn measure_waiting_sends_claims_inside_the_limit() {
    measure_waiting_sends(6_000, 3, 1_500, Settings::real().loading_limit, 8);
}
#[test]
#[ignore = "a measurement, run by hand"]
fn measure_waiting_sends_one_load_at_a_time() {
    measure_waiting_sends(12_000, 7, 1_000, 1, 15);
}

/// G5 at production's scan: how late timers fire on unloaded actors, and on a loaded one beside a flood.
#[test]
#[ignore = "a measurement, run by hand"]
fn measure_firing_delay() {
    let mut c = Cluster::new("measure-delay");
    let settings = Settings {
        // Longer than a scan, so that a wake ahead of its deadline holds until the deadline.
        idle_ms: 5_000,
        ..Settings::real()
    };
    c.start(1, 1, settings);
    c.wait_for_scanner();
    c.start(2, 1, settings);
    // Spread across more than three minutes, with none in the time it takes to unload.
    let actors = 120;
    let began = now_wall() + 30_000;
    let mut at = BTreeMap::new();
    for i in 0..actors {
        let at_ms = began + i * 2_000;
        at.insert(i, at_ms);
        c.start_load(
            2,
            &format!("set-{i}"),
            Work::Populate {
                prefix: format!("spread-{i}"),
                first_id: i,
                at_ms,
            },
            1,
            1,
        );
    }
    c.until("every timer fires", 15 * MINUTE_MS, |c| {
        c.fired_ids(0..actors).len() as u64 == actors
    });
    let mut late: Vec<u64> = c
        .fired
        .iter()
        .filter(|(id, _, _)| *id < actors)
        .map(|(id, _, wall)| wall.saturating_sub(at[id]))
        .collect();
    late.sort_unstable();
    result_line(&format!(
        "delay unloaded timers={actors} scan_ms={} late_p50_ms={} late_p99_ms={} late_max_ms={}",
        settings.scan_ms,
        late[late.len() / 2],
        late[(late.len() - 1) * 99 / 100],
        late[late.len() - 1],
    ));

    c.load(
        2,
        "first",
        Work::Plain {
            actor: "busy".into(),
        },
        1,
        1,
    );
    c.start_load(
        2,
        "flood",
        Work::Plain {
            actor: "busy".into(),
        },
        200_000,
        900,
    );
    let mut lates = vec![];
    let mut most_past = 0;
    for id in 0..20_u64 {
        let id = 1_000_000 + id;
        let at_ms = now_wall() + 1_000;
        c.tell_timer(2, "busy", at_ms, id);
        c.until("the timer fires", 120_000, |c| {
            c.fired.iter().any(|f| f.0 == id)
        });
        let wall = c.fired.iter().find(|f| f.0 == id).unwrap().2;
        lates.push(wall.saturating_sub(at_ms));
        most_past = most_past.max(c.past_deadline[&id]);
    }
    lates.sort_unstable();
    let flood_over = c.ended.contains_key("flood");
    result_line(&format!(
        "delay loaded beside_flood={} timers=20 late_p50_ms={} late_max_ms={} most_messages_past_deadline={most_past} flood_still_running={}",
        900,
        lates[lates.len() / 2],
        lates[lates.len() - 1],
        !flood_over,
    ));
    result_line(&format!("machine load after: {}", machine_load().trim()));
}

/// G5 at production's scan and production's idle time, so that an actor a wake loads early stays
/// loaded until its deadline.
#[test]
#[ignore = "a measurement, run by hand"]
fn measure_firing_delay_at_the_real_idle_time() {
    let mut c = Cluster::new("measure-delay-idle");
    let settings = Settings {
        idle_ms: Config::default().idle_ms,
        ..Settings::real()
    };
    c.start(1, 1, settings);
    c.wait_for_scanner();
    c.start(2, 1, settings);
    let actors = 120;
    let began = now_wall() + settings.idle_ms + 30_000;
    let mut at = BTreeMap::new();
    for i in 0..actors {
        let at_ms = began + i * 2_000;
        at.insert(i, at_ms);
        c.start_load(
            2,
            &format!("set-{i}"),
            Work::Populate {
                prefix: format!("spread-{i}"),
                first_id: i,
                at_ms,
            },
            1,
            1,
        );
    }
    c.until("every timer fires", 25 * MINUTE_MS, |c| {
        c.fired_ids(0..actors).len() as u64 == actors
    });
    let mut late: Vec<u64> = c
        .fired
        .iter()
        .filter(|(id, _, _)| *id < actors)
        .map(|(id, _, wall)| wall.saturating_sub(at[id]))
        .collect();
    late.sort_unstable();
    result_line(&format!(
        "delay real-idle timers={actors} idle_ms={} scan_ms={} late_p50_ms={} late_p99_ms={} late_max_ms={} loads_on_holder={:?}",
        settings.idle_ms,
        settings.scan_ms,
        late[late.len() / 2],
        late[(late.len() - 1) * 99 / 100],
        late[late.len() - 1],
        c.loaded,
    ));
}

/// Where woken actors load once no node owns them: every node comes back with no record to follow.
#[test]
#[ignore = "a measurement, run by hand"]
fn measure_placement_after_a_whole_cluster_restart() {
    let settings = Settings {
        idle_ms: 5_000,
        ..Settings::real()
    };
    let mut c = Cluster::new("measure-placement");
    c.start(1, 1, settings);
    c.wait_for_scanner();
    c.start(2, 1, settings);
    let actors = 1_000;
    let at_ms = (now_wall() / MINUTE_MS + 2) * MINUTE_MS + 1_000;
    for (node, first_id) in [(1, 0), (2, actors / 2)] {
        c.start_load(
            node,
            &format!("populate-{node}"),
            Work::Populate {
                prefix: format!("n{node}"),
                first_id,
                at_ms,
            },
            actors / 2,
            64,
        );
    }
    c.end_of_load("populate-1");
    c.end_of_load("populate-2");
    let before = c.fired.len();
    for node in [1, 2] {
        c.kill(node);
    }
    while now_wall() < at_ms + 15_000 {
        spin(Duration::from_millis(100));
    }
    let start = now_wall();
    for node in [11, 12, 13, 14] {
        c.start(node, 1, settings);
    }
    c.until("every timer fires", 20 * MINUTE_MS, |c| {
        c.fired_ids(0..actors).len() as u64 == actors
    });
    let by_node: BTreeMap<u64, usize> = c.fired.iter().fold(BTreeMap::new(), |mut m, (_, n, _)| {
        *m.entry(*n).or_default() += 1;
        m
    });
    result_line(&format!(
        "placement actors={actors} fired_before_kill={before} by_node={by_node:?} all_fired_after_ms={} ",
        now_wall() - start,
    ));
}
