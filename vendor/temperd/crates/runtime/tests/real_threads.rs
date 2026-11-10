//! Execution on real threads, real files and real HTTP requests.
//!
//! The bucket is a loopback server around the simulator's `MemoryBucket`, because real S3
//! needs credentials: this checks the adapter's requests, not AWS. What the simulator cannot
//! show lives here: that threads keep their promises in time, that nothing on the core thread
//! blocks, that a lock conflict stays a bug, and what a real kill leaves behind.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;
use temper_sdk::determinism::time;
use temperd_execution::actor::{Actor, Ctx, Timer};
use temperd_execution::engine::{Done, Engine, Input};
use temperd_execution::{Config, Message, Outcome, RefuseReason};
use temperd_loopback::{Store, client};
use temperd_messaging::router::Input as Routed;
use temperd_ownership::store::Response;
use temperd_ownership::{Now, Process, RENEW_MS, RequestId};
use temperd_runtime::{Event, Options, Recorded, Runtime, Threads, spawn};
use temperd_storage::db::{ActorDb, LocalDisk};
use temperd_storage::ltx::ChangeFile;
use temperd_storage::node::IoId;
use tokio::sync::oneshot;

/// Long enough for a node to answer through its threads on a shared machine.
const ANSWER: Duration = Duration::from_secs(60);

// ---- The actor ----

#[derive(Clone, Debug, Serialize, Deserialize)]
enum Ask {
    Put {
        key: String,
        value: Vec<u8>,
    },
    Get {
        key: String,
    },
    /// Write, then return an error.
    WriteThenFail {
        key: String,
    },
    /// Write, then panic.
    WriteThenPanic {
        key: String,
    },
    /// Write, then wait until cancelled.
    WriteThenHang {
        key: String,
    },
    /// Hold this thread until the test opens the gate.
    HoldThread,
    /// Send a message that leaves with this handler's changes.
    PutAndSend {
        key: String,
        to: String,
        id: u64,
    },
    /// How many times this instance's actor has been built in this process.
    Builds,
    /// Write this many bytes in one transaction.
    PutLarge {
        key: String,
        bytes: usize,
    },
    /// The longest one call on the database takes over this many milliseconds.
    TimeCalls {
        for_ms: u64,
    },
    /// The time and the shared value this handler and its instance's hook saw.
    Context,
    /// Set a timer this far ahead. When it fires, it sends message `id` to `to`.
    SetTimer {
        after_ms: u64,
        to: String,
        id: u64,
    },
}

/// Threads held by `Ask::HoldThread`, and the gate that lets them go.
#[derive(Default)]
struct Gate {
    held: Mutex<(u64, bool)>,
    moved: Condvar,
}
impl Gate {
    fn hold(&self) {
        let mut state = self.held.lock().unwrap();
        state.0 += 1;
        self.moved.notify_all();
        while !state.1 {
            state = self.moved.wait(state).unwrap();
        }
        state.0 -= 1;
    }
    fn wait_for_held(&self, count: u64) {
        let mut state = self.held.lock().unwrap();
        while state.0 < count {
            let (next, timeout) = self.moved.wait_timeout(state, ANSWER).unwrap();
            state = next;
            assert!(!timeout.timed_out(), "{count} handlers never took a thread");
        }
    }
    fn close(&self) {
        self.held.lock().unwrap().1 = false;
    }
    fn open(&self) {
        self.held.lock().unwrap().1 = true;
        self.moved.notify_all();
    }
}
static GATE: Gate = Gate {
    held: Mutex::new((0, false)),
    moved: Condvar::new(),
};
static BUILDS: AtomicU64 = AtomicU64::new(0);
/// Every activation hook fails while this is set.
static HOOKS_FAIL: AtomicBool = AtomicBool::new(false);

#[derive(Debug)]
struct Kv {
    build: u64,
    /// The time and the shared value this instance's activation hook saw.
    at_hook: (u64, Option<u64>),
}
fn shared_number(ctx: &Ctx) -> Option<u64> {
    ctx.shared().downcast_ref::<u64>().copied()
}
impl Actor for Kv {
    type Given = ();
    async fn activate(_: &(), ctx: &mut Ctx) -> Result<Self, String> {
        // A first load finds no tables, and `get` copes with that.
        ctx.get(b"hook")?;
        if HOOKS_FAIL.load(Ordering::SeqCst) {
            return Err("this hook fails".into());
        }
        Ok(Self {
            build: BUILDS.fetch_add(1, Ordering::SeqCst) + 1,
            at_hook: (ctx.now_ms(), shared_number(ctx)),
        })
    }
    async fn handle(&mut self, _: &(), message: Vec<u8>, ctx: &mut Ctx) -> Result<Vec<u8>, String> {
        let ask: Ask = serde_json::from_slice(&message).map_err(|e| e.to_string())?;
        match ask {
            Ask::Put { key, value } => ctx.put(key.as_bytes(), &value)?,
            Ask::Get { key } => return Ok(ctx.get(key.as_bytes())?.unwrap_or_default()),
            Ask::WriteThenFail { key } => {
                ctx.put(key.as_bytes(), b"lost")?;
                return Err("this handler fails".into());
            }
            Ask::WriteThenPanic { key } => {
                ctx.put(key.as_bytes(), b"lost")?;
                panic!("this handler panics");
            }
            Ask::WriteThenHang { key } => {
                ctx.put(key.as_bytes(), b"lost")?;
                std::future::pending::<()>().await;
            }
            Ask::HoldThread => GATE.hold(),
            Ask::PutAndSend { key, to, id } => {
                ctx.put(key.as_bytes(), b"sent")?;
                ctx.send(to, id, key.into_bytes())?;
            }
            Ask::Builds => return Ok(self.build.to_be_bytes().to_vec()),
            Ask::Context => {
                let seen = ((ctx.now_ms(), shared_number(ctx)), self.at_hook);
                return serde_json::to_vec(&seen).map_err(|e| e.to_string());
            }
            Ask::PutLarge { key, bytes } => {
                for (i, part) in vec![3; bytes].chunks(1 << 20).enumerate() {
                    ctx.put(format!("{key}-{i}").as_bytes(), part)?;
                }
            }
            Ask::TimeCalls { for_ms } => {
                let start = time::monotonic();
                let mut slowest = 0;
                while time::monotonic() - start < Duration::from_millis(for_ms) {
                    let before = time::monotonic();
                    ctx.get(b"anything")?;
                    let took = u64::try_from((time::monotonic() - before).as_millis()).unwrap();
                    slowest = slowest.max(took);
                }
                return Ok(slowest.to_be_bytes().to_vec());
            }
            Ask::SetTimer { after_ms, to, id } => {
                let payload = serde_json::to_vec(&(to, id)).map_err(|e| e.to_string())?;
                ctx.set_timer("t", Now::sample().wall_ms + after_ms, &payload, 0)?;
            }
        }
        Ok(vec![])
    }
    async fn on_timer(&mut self, _: &(), ctx: &mut Ctx, timer: Timer) -> Result<(), String> {
        let (to, id): (String, u64) =
            serde_json::from_slice(&timer.payload).map_err(|e| e.to_string())?;
        if ctx.now_ms() < timer.deadline_ms {
            return Err(format!(
                "a firing saw {} before its deadline {}",
                ctx.now_ms(),
                timer.deadline_ms
            ));
        }
        ctx.send(to, id, timer.name.into_bytes())
    }
}

// ---- The node under test ----

/// A loopback bucket on its own thread, which outlives the nodes that talk to it.
struct Bucket {
    store: Store,
    endpoint: String,
    stop: Option<oneshot::Sender<()>>,
    server: Option<JoinHandle<()>>,
}
impl Bucket {
    fn new() -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        let store = Store::holding();
        let (stop, stopped) = oneshot::channel();
        let serving = store.clone();
        let server = spawn::thread("loopback".into(), move || {
            serving.serve_blocking(listener, stopped);
        })
        .unwrap();
        Self {
            store,
            endpoint,
            stop: Some(stop),
            server: Some(server),
        }
    }
    /// The longest gap between one node's lease writes, in milliseconds.
    fn longest_renewal_gap(&self, node: u64, from_ms: u128, to_ms: u128) -> u128 {
        let key = format!("nodes/{node}.json");
        let mut last = from_ms;
        let mut longest = 0;
        for write in self.store.writes() {
            if write.key == key && write.at_ms >= from_ms && write.at_ms <= to_ms {
                longest = longest.max(write.at_ms - last);
                last = write.at_ms;
            }
        }
        longest.max(to_ms - last)
    }
}
impl Drop for Bucket {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(server) = self.server.take() {
            let _ = server.join();
        }
    }
}

/// A new directory of its own. Copies of a test can run at once, and the clock here starts at zero
/// in each process, so only creating the directory can show that its name is free.
fn scratch_dir(prefix: &str, name: &str) -> PathBuf {
    let parent = std::env::temp_dir();
    fs::create_dir_all(&parent).unwrap();
    let mut number = time::monotonic().as_nanos();
    loop {
        let dir = parent.join(format!("{prefix}-{number}-{name}"));
        match fs::create_dir(&dir) {
            Ok(()) => return dir,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => number += 1,
            Err(e) => panic!("{}: {e}", dir.display()),
        }
    }
}

/// A scratch directory that goes away with the test.
struct Dir(PathBuf);
impl Dir {
    fn new(name: &str) -> Self {
        Self(scratch_dir("temperd-real", name))
    }
    fn path(&self, name: &str) -> String {
        self.0.join(name).to_str().unwrap().to_owned()
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Node {
    runtime: Runtime<Kv>,
    events: Receiver<Event>,
    answers: BTreeMap<u64, Answer>,
    delivered: Vec<(String, u64)>,
    next_id: u64,
    handed_off: Vec<String>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
enum Answer {
    Reply(Outcome),
    Refused(RefuseReason),
}

fn options(node: u64, boot: u64, root: String) -> Options {
    Options {
        process: Process { node, boot },
        address: format!("node-{node}"),
        root,
        execution: Config::default(),
        storage: temperd_storage::Config::default(),
        threads: Threads::default(),
        record: false,
        shared: std::sync::Arc::new(()),
    }
}

impl Node {
    fn start(options: Options, bucket: &Bucket) -> Self {
        let first_id = options.process.node * 1_000_000 + options.process.boot * 100_000;
        let mut runtime = Runtime::start(options, client(&bucket.endpoint)).unwrap();
        let events = runtime.take_events().unwrap();
        Self {
            runtime,
            events,
            answers: BTreeMap::new(),
            delivered: vec![],
            next_id: first_id,
            handed_off: vec![],
        }
    }
    fn send_limited(&mut self, actor: &str, ask: &Ask, limit_ms: Option<u64>) -> u64 {
        self.next_id += 1;
        self.runtime.send(Message {
            id: self.next_id,
            actor: actor.to_owned(),
            body: serde_json::to_vec(ask).unwrap(),
            limit_ms,
            may_wait_for_room: true,
        });
        self.next_id
    }
    fn send(&mut self, actor: &str, ask: &Ask) -> u64 {
        self.send_limited(actor, ask, None)
    }
    fn take_event(&mut self, event: Event) {
        match event {
            Event::Reply { message, outcome } => {
                self.answers.insert(message, Answer::Reply(outcome));
            }
            Event::Refuse { message, reason } => {
                self.answers.insert(message, Answer::Refused(reason));
            }
            Event::Deliver { from: _, message } => {
                self.delivered.push((message.to, message.id));
            }
            Event::Stopped(reason) => panic!("the node stopped: {reason}"),
            Event::HandedOff(actor) => self.handed_off.push(actor),
            Event::StartEnded { .. } => {}
            Event::LeaseReady => {}
            other => panic!("this node has no Messaging: {other:?}"),
        }
    }
    fn answer(&mut self, id: u64) -> Answer {
        let deadline = time::monotonic() + ANSWER;
        loop {
            if let Some(answer) = self.answers.remove(&id) {
                return answer;
            }
            assert!(time::monotonic() < deadline, "no answer to message {id}");
            if let Ok(event) = self.events.recv_timeout(Duration::from_millis(100)) {
                self.take_event(event);
            }
        }
    }
    /// Wait for the node's first lease: until then it refuses every message.
    fn wait_for_lease(&mut self) {
        self.ok("first-load", &Ask::Builds);
    }
    /// Keep asking until the actor takes the message.
    fn ask(&mut self, actor: &str, ask: &Ask) -> Outcome {
        let deadline = time::monotonic() + ANSWER;
        loop {
            let id = self.send(actor, ask);
            match self.answer(id) {
                Answer::Reply(outcome) => return outcome,
                Answer::Refused(reason) => {
                    assert!(
                        time::monotonic() < deadline,
                        "{actor} kept refusing: {reason:?}"
                    );
                    self.pause(Duration::from_millis(50));
                }
            }
        }
    }
    fn ok(&mut self, actor: &str, ask: &Ask) -> Vec<u8> {
        match self.ask(actor, ask) {
            Outcome::Ok(reply) => reply,
            other => panic!("{actor}: {other:?}"),
        }
    }
    fn get(&mut self, actor: &str, key: &str) -> Vec<u8> {
        self.ok(actor, &Ask::Get { key: key.into() })
    }
    /// Wait while taking events.
    fn pause(&mut self, how_long: Duration) {
        let until = time::monotonic() + how_long;
        loop {
            let now = time::monotonic();
            if now >= until {
                return;
            }
            if let Ok(event) = self.events.recv_timeout(until - now) {
                self.take_event(event);
            }
        }
    }
    /// A planned handoff: each of these actors' last changes reach the bucket.
    fn shut_down(mut self, actors: &[String]) {
        self.runtime.shutdown();
        let deadline = time::monotonic() + ANSWER * 3;
        while !actors.iter().all(|a| self.handed_off.contains(a)) {
            assert!(
                time::monotonic() < deadline,
                "only {:?} of {actors:?} were handed off",
                self.handed_off
            );
            if let Ok(event) = self.events.recv_timeout(Duration::from_millis(100)) {
                self.take_event(event);
            }
        }
        self.runtime.stop();
    }
}

impl Node {
    /// Wait for a fired timer's message, sending nothing that would load the actor.
    fn wait_for_delivery(&mut self, to: &str, id: u64) {
        let deadline = time::monotonic() + ANSWER;
        while !self.delivered.iter().any(|(t, i)| t == to && *i == id) {
            assert!(time::monotonic() < deadline, "the timer never fired");
            self.pause(Duration::from_millis(100));
        }
    }
}

/// How many wake entries the bucket has been asked to store, and to delete.
fn entry_requests(bucket: &Bucket) -> (usize, usize) {
    let requests = bucket.store.requests();
    let count = |method: &str| {
        requests
            .iter()
            .filter(|r| {
                r.method == method && r.key.starts_with("wake/") && r.key != "wake/scanner.json"
            })
            .count()
    };
    (count("PUT"), count("DELETE"))
}

#[test]
fn each_context_has_the_time_and_the_shared_value() {
    let bucket = Bucket::new();
    let dir = Dir::new("context");
    let mut options = options(1, 1, dir.path("root"));
    options.shared = std::sync::Arc::new(41_u64);
    let mut node = Node::start(options, &bucket);
    node.wait_for_lease();
    let before = Now::sample().wall_ms;
    let reply = node.ok("a", &Ask::Context);
    let after = Now::sample().wall_ms;
    type Seen = (u64, Option<u64>);
    let (handler, hook): (Seen, Seen) = serde_json::from_slice(&reply).unwrap();
    assert_eq!((handler.1, hook.1), (Some(41), Some(41)));
    assert!((before..=after).contains(&hook.0), "{hook:?}");
    assert!((hook.0..=after).contains(&handler.0), "{handler:?}");
    node.runtime.stop();
}

#[test]
fn a_timer_fires_in_a_loaded_actor_and_its_entry_goes() {
    let bucket = Bucket::new();
    let dir = Dir::new("timer-loaded");
    let mut node = Node::start(options(1, 1, dir.path("root")), &bucket);
    node.wait_for_lease();
    let start = time::monotonic();
    node.ok(
        "a",
        &Ask::SetTimer {
            after_ms: 500,
            to: "witness".into(),
            id: 7,
        },
    );
    let (stored, _) = entry_requests(&bucket);
    assert!(stored > 0, "the reply left before the entry was stored");
    node.wait_for_delivery("witness", 7);
    println!(
        "a timer 500 ms ahead fired after {} ms",
        (time::monotonic() - start).as_millis()
    );
    // The entry goes once a check has passed on the commit that retired it.
    let deadline = time::monotonic() + ANSWER;
    while entry_requests(&bucket).1 == 0 {
        assert!(time::monotonic() < deadline, "the entry stayed");
        node.pause(Duration::from_millis(100));
    }
    node.pause(Duration::from_secs(1));
    let fired = node.delivered.iter().filter(|(_, id)| *id == 7).count();
    assert_eq!(fired, 1, "it fired {fired} times");
    node.runtime.stop();
}

#[test]
fn a_timer_wakes_its_actor_on_a_restarted_node_with_no_message() {
    let bucket = Bucket::new();
    let dir = Dir::new("timer-restart");
    let quick = |boot| {
        let mut o = options(1, boot, dir.path("root"));
        o.execution.timers.scan_ms = 200;
        o.execution.timers.scanner_renew_ms = 200;
        o.execution.timers.scanner_expiry_ms = 1_000;
        o
    };
    let mut node = Node::start(quick(1), &bucket);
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

    // The new node gets no message for this actor. Only the entry can bring it back.
    let start = time::monotonic();
    let mut node = Node::start(quick(2), &bucket);
    node.wait_for_delivery("witness", 8);
    println!(
        "a timer set before a restart fired {} ms after the new node started",
        (time::monotonic() - start).as_millis()
    );
    node.runtime.stop();
}

/// Every step result that is a failure of the database underneath.
fn storage_failures(recording: &[Recorded]) -> Vec<String> {
    recording
        .iter()
        .filter_map(|r| match &r.input {
            Input::Done(Done::CommitFailed { error, .. } | Done::RollbackFailed { error, .. }) => {
                Some(error.clone())
            }
            Input::Done(
                Done::BuildFailed { error: reason, .. }
                | Done::InstallFailed { reason, .. }
                | Done::CaptureFailed { reason, .. }
                | Done::CheckpointFailed { reason, .. }
                | Done::CompactFailed { reason, .. },
            ) => Some(reason.said.clone()),
            _ => None,
        })
        .collect()
}

fn log_peak_frames(recording: &[Recorded]) -> u64 {
    recording
        .iter()
        .filter_map(|r| match r.input {
            Input::Done(Done::Committed { log_frames, .. }) => Some(log_frames),
            _ => None,
        })
        .max()
        .unwrap_or(0)
}

fn put(key: impl Into<String>, value: &[u8]) -> Ask {
    Ask::Put {
        key: key.into(),
        value: value.to_vec(),
    }
}

// ---- The checks ----

/// The same inputs in the same order give the same outputs, so a real run could be replayed
/// through a simulator's tools.
#[test]
fn a_recorded_run_replays_into_a_fresh_engine() {
    let bucket = Bucket::new();
    let dir = Dir::new("replay");
    let mut o = options(1, 1, dir.path("root"));
    o.record = true;
    let saved = (o.process, o.address.clone(), o.execution, o.storage);
    let mut node = Node::start(o, &bucket);
    for round in 0..20_u8 {
        for actor in ["a", "b", "c"] {
            node.ok(actor, &put(format!("k{round}"), &[round]));
        }
    }
    let failed = node.ask(
        "a",
        &Ask::WriteThenFail {
            key: "gone".to_owned(),
        },
    );
    assert!(matches!(failed, Outcome::HandlerError(_)), "{failed:?}");
    assert_eq!(node.get("a", "k7"), vec![7]);
    let recording = node.runtime.recording();
    assert!(recording.len() > 100, "{}", recording.len());
    node.runtime.stop();

    let mut fresh = Engine::new(saved.0, saved.1, saved.2, saved.3);
    for (i, call) in recording.iter().enumerate() {
        let outputs = fresh.step(call.now, call.input.clone());
        assert_eq!(outputs, call.outputs, "call {i} of {}", recording.len());
    }
    println!("replayed {} engine calls", recording.len());
}

/// Every handler thread held: renewals and checks go on, and a held reply still leaves.
#[test]
fn held_handler_threads_leave_renewals_and_checks_on_time() {
    let bucket = Bucket::new();
    let dir = Dir::new("held");
    let mut o = options(1, 1, dir.path("root"));
    o.threads.handlers = 2;
    let mut node = Node::start(o, &bucket);
    for actor in ["a", "b", "c"] {
        node.ok(actor, &put("first", b"1"));
    }

    // A commit whose reply waits for its upload, while every handler thread is taken.
    GATE.close();
    bucket.store.hold_files(true);
    let held_reply = node.send("a", &put("second", b"2"));
    // The commit must finish on a free thread before the threads are taken.
    node.pause(Duration::from_millis(200));
    let start = time::monotonic().as_millis();
    node.send("b", &Ask::HoldThread);
    node.send("c", &Ask::HoldThread);
    GATE.wait_for_held(2);
    bucket.store.hold_files(false);
    let reply = node.answer(held_reply);
    let reply_ms = time::monotonic().as_millis() - start;
    assert_eq!(reply, Answer::Reply(Outcome::Ok(vec![])));

    // Longer than two renewal periods, with no thread free to run a handler.
    node.pause(Duration::from_millis(2 * RENEW_MS + 2_000));
    let end = time::monotonic().as_millis();
    let gap = bucket.longest_renewal_gap(1, start, end);
    GATE.open();
    let longest_step = node.runtime.longest_step_ms();
    println!(
        "threads held: reply after {reply_ms} ms, longest renewal gap {gap} ms, longest core step {longest_step} ms"
    );
    assert!(
        gap < u128::from(RENEW_MS) + 2_000,
        "renewals fell behind: {gap} ms"
    );
    node.ok("a", &put("third", b"3"));
    node.runtime.stop();
}

/// Timers still run when the core's queue keeps emptying. Results nobody waits for come from a few
/// threads less than 1 ms apart, so a message ends every wait for a timer, and the queue is empty
/// often enough that the fixed-rate look never comes due. Each result costs the core next to
/// nothing, so this holds at any `opt-level`.
#[test]
fn a_stream_with_gaps_under_a_millisecond_leaves_renewals_on_time() {
    stream_leaves_renewals_on_time(4);
}

/// The same with more senders, since on a machine doing other work every sender of a few can stall
/// together for a millisecond, and that one gap is all a due timer needs.
#[test]
fn a_denser_stream_leaves_renewals_on_time() {
    stream_leaves_renewals_on_time(24);
}

fn stream_leaves_renewals_on_time(senders: u32) {
    let bucket = Bucket::new();
    let dir = Dir::new("stream");
    let process = Process { node: 1, boot: 1 };
    let mut runtime =
        Runtime::<Kv>::start(options(1, 1, dir.path("root")), client(&bucket.endpoint)).unwrap();
    let events = runtime.take_events().unwrap();
    assert_eq!(events.recv_timeout(ANSWER), Ok(Event::LeaseReady));
    let runtime = Arc::new(Mutex::new(runtime));
    let sent = Arc::new(AtomicU64::new(0));
    let start = time::monotonic();
    let until = start + Duration::from_millis(2 * RENEW_MS + 2_000);
    let threads: Vec<_> = (0..senders)
        .map(|i| {
            let runtime = runtime.clone();
            let sent = sent.clone();
            spawn::thread(format!("stream-{i}"), move || {
                let (_keep, never) = mpsc::channel::<()>();
                while time::monotonic() < until {
                    let stray = RequestId {
                        process,
                        sequence: u64::MAX,
                    };
                    let result = Input::Completed(IoId::Core(stray), Response::Missing);
                    runtime.lock().unwrap().call(Routed::Engine(result));
                    sent.fetch_add(1, Ordering::Relaxed);
                    let _ = never.recv_timeout(Duration::from_micros(200));
                }
            })
            .unwrap()
        })
        .collect();
    for thread in threads {
        thread.join().unwrap();
    }
    let sent = sent.load(Ordering::Relaxed);
    let end = time::monotonic().as_millis();
    let gap = bucket.longest_renewal_gap(1, start.as_millis(), end);
    let stopped: Vec<_> = events
        .try_iter()
        .filter(|e| matches!(e, Event::Stopped(_)))
        .collect();
    println!(
        "{sent} results in {} ms, longest renewal gap {gap} ms, stopped {stopped:?}",
        end - start.as_millis()
    );
    assert!(stopped.is_empty(), "{stopped:?}");
    assert!(
        gap < u128::from(RENEW_MS) + 2_000,
        "renewals fell behind: {gap} ms"
    );
}

/// Timers still run when the core's queue never empties. Every message here is refused by
/// a full mailbox, so nothing slows the flood, and it outruns the core thread.
#[test]
fn a_flood_of_messages_leaves_renewals_on_time() {
    let bucket = Bucket::new();
    let dir = Dir::new("flood");
    let mut o = options(1, 1, dir.path("root"));
    o.execution.mailbox_limit = 1;
    let mut node = Node::start(o, &bucket);
    node.ok("a", &put("first", b"1"));
    GATE.close();
    node.send("a", &Ask::HoldThread);
    GATE.wait_for_held(1);
    let start = time::monotonic();
    let long_enough = Duration::from_millis(2 * RENEW_MS + 2_000);
    let ask = Ask::Get { key: "k".into() };
    let mut sent = 0_u64;
    while time::monotonic() - start < long_enough {
        for _ in 0..1_000 {
            node.send("a", &ask);
        }
        sent += 1_000;
    }
    let end = time::monotonic().as_millis();
    let gap = bucket.longest_renewal_gap(1, start.as_millis(), end);
    GATE.open();
    let mut past_the_limit = 0_u64;
    while let Ok(event) = node.events.try_recv() {
        if matches!(
            event,
            Event::Refuse {
                reason: RefuseReason::Overloaded,
                ..
            }
        ) {
            past_the_limit += 1;
        }
    }
    println!(
        "{sent} messages in {} ms, {past_the_limit} past the queue's limit, longest renewal gap {gap} ms",
        end - start.as_millis()
    );
    assert!(
        past_the_limit > 0,
        "the flood did not outrun the core thread"
    );
    assert!(
        gap < u128::from(RENEW_MS) + 2_000,
        "renewals fell behind: {gap} ms"
    );
    node.runtime.stop();
}

/// Restoring a large database on a new node does not touch renewals or another actor.
#[test]
fn a_large_restore_beside_a_busy_actor_leaves_renewals_on_time() {
    let bucket = Bucket::new();
    let dir = Dir::new("restore");
    let mut first = Node::start(options(1, 1, dir.path("one")), &bucket);
    let value = vec![7; 1 << 20];
    for i in 0..64 {
        first.ok("large", &put(format!("k{i}"), &value));
    }
    first.shut_down(&["large".to_owned()]);

    let mut o = options(2, 1, dir.path("two"));
    o.threads.restore = 2;
    let mut second = Node::start(o, &bucket);
    second.wait_for_lease();
    second.ok("busy", &put("start", b"1"));
    let start = time::monotonic();
    let restoring = second.send("large", &Ask::Get { key: "k63".into() });
    let mut busy_replies = 0;
    let mut slowest_busy = Duration::ZERO;
    let restored = loop {
        if let Some(answer) = second.answers.remove(&restoring) {
            break answer;
        }
        let before = time::monotonic();
        second.ok("busy", &put(format!("k{busy_replies}"), b"x"));
        slowest_busy = slowest_busy.max(time::monotonic() - before);
        busy_replies += 1;
        assert!(time::monotonic() - start < ANSWER * 3);
    };
    let took = time::monotonic() - start;
    assert_eq!(restored, Answer::Reply(Outcome::Ok(value)));
    let end = time::monotonic().as_millis();
    let gap = bucket.longest_renewal_gap(2, start.as_millis(), end);
    println!(
        "64 MiB restore took {} ms, {busy_replies} busy replies, slowest {} ms, longest renewal gap {gap} ms, longest core step {} ms",
        took.as_millis(),
        slowest_busy.as_millis(),
        second.runtime.longest_step_ms()
    );
    assert!(
        gap < u128::from(RENEW_MS) + 2_000,
        "renewals fell behind: {gap} ms"
    );
    assert!(busy_replies > 0);
    second.runtime.stop();
}

/// A commit is disk work, and the thread that renews leases does none.
#[test]
fn a_large_commit_leaves_the_core_thread_free() {
    let bucket = Bucket::new();
    let dir = Dir::new("commit");
    let mut node = Node::start(options(1, 1, dir.path("root")), &bucket);
    node.wait_for_lease();
    node.ok("large", &put("start", b"1"));
    let before = node.runtime.longest_step_ms();
    let large = Ask::PutLarge {
        key: "k".into(),
        bytes: 128 << 20,
    };
    node.ok("large", &large);
    let longest = node.runtime.longest_step_ms();
    println!("a 128 MiB commit: longest core step {before} ms before it, {longest} ms after");
    assert!(longest < 500, "the core thread stopped for {longest} ms");
    node.runtime.stop();
}

/// The slowest database call in a handler while the capturer works on a 64 MiB actor.
fn slowest_call_beside_captures(name: &str, checkpoints: bool) -> u64 {
    let bucket = Bucket::new();
    let dir = Dir::new(name);
    let mut o = options(1, 1, dir.path("root"));
    // Every file is a large snapshot, and no log limit gets in the way of measuring it.
    o.storage.snapshot_files = 1;
    o.execution.log_limit_frames = u64::MAX;
    if !checkpoints {
        o.storage.checkpoint_pages = usize::MAX;
        o.storage.checkpoint_ms = 1 << 40;
    }
    let mut node = Node::start(o, &bucket);
    node.wait_for_lease();
    node.ok(
        "large",
        &Ask::PutLarge {
            key: "k".into(),
            bytes: 128 << 20,
        },
    );
    let mut slowest = 0;
    for i in 0..4 {
        // Each write makes another snapshot to build, and the calls run for as long as that
        // takes, so that they cover it wherever it falls.
        node.send("large", &put(format!("small{i}"), b"1"));
        let id = node.send("large", &Ask::TimeCalls { for_ms: 3_000 });
        let Answer::Reply(Outcome::Ok(reply)) = node.answer(id) else {
            panic!("the call failed");
        };
        slowest = slowest.max(u64::from_be_bytes(reply.try_into().unwrap()));
    }
    node.runtime.stop();
    slowest
}

/// A handler's database call does not wait for the capturer to read the log or build a file,
/// which is the point of its own lock.
#[test]
fn a_capture_leaves_the_writer_lock_free() {
    let slowest = slowest_call_beside_captures("capture", false);
    println!("database calls beside a 128 MiB capture: slowest {slowest} ms");
    assert!(slowest < 300, "a call waited {slowest} ms");
}

/// A checkpoint does hold the writer lock, because no commit may interleave with it. This
/// prints what that costs for the limits in the docs.
#[test]
#[ignore = "a measurement: run by hand and read the output"]
fn what_a_checkpoint_of_a_long_log_costs_a_call() {
    let slowest = slowest_call_beside_captures("checkpoint", true);
    println!("database calls beside 128 MiB checkpoints: slowest {slowest} ms");
}

/// Commits, captures and checkpoints on one actor at full speed. No lock conflict appears, so
/// the zero busy timeout stays right, and a restore holds every answered write.
#[test]
fn commits_race_captures_and_checkpoints_without_a_lock_conflict() {
    const ACTORS: u64 = 4;
    const WRITES: u64 = 1_500;
    let bucket = Bucket::new();
    let dir = Dir::new("race");
    let mut o = options(1, 1, dir.path("one"));
    o.record = true;
    // Checkpoints as often as they can run.
    o.storage.checkpoint_pages = 16;
    o.storage.checkpoint_ms = 10;
    let mut first = Node::start(o, &bucket);
    first.wait_for_lease();
    // A queue on each actor, so that one handler's commit follows the last at once.
    let mut answered = 0;
    let mut batch = vec![];
    for i in 0..WRITES {
        for a in 0..ACTORS {
            let key = format!("k{i}");
            let value = (i + a).to_be_bytes();
            batch.push(first.send(&format!("a{a}"), &put(key, &value)));
        }
        if i % 100 == 99 || i == WRITES - 1 {
            for id in batch.drain(..) {
                assert_eq!(first.answer(id), Answer::Reply(Outcome::Ok(vec![])));
                answered += 1;
            }
        }
    }
    let recording = first.runtime.recording();
    let failures = storage_failures(&recording);
    let checkpoints = recording
        .iter()
        .filter(|r| matches!(r.input, Input::Done(Done::Checkpointed { ran: true, .. })))
        .count();
    let peak = log_peak_frames(&recording);
    println!(
        "{answered} writes, {checkpoints} checkpoints ran, log peak {peak} frames, longest core step {} ms",
        first.runtime.longest_step_ms()
    );
    assert_eq!(failures, Vec::<String>::new());
    assert!(checkpoints > 0, "no checkpoint ever ran");
    let actors: Vec<String> = (0..ACTORS).map(|a| format!("a{a}")).collect();
    first.shut_down(&actors);

    let mut second = Node::start(options(2, 1, dir.path("two")), &bucket);
    second.wait_for_lease();
    for a in 0..ACTORS {
        for i in [0, WRITES / 2, WRITES - 1] {
            assert_eq!(
                second.get(&format!("a{a}"), &format!("k{i}")),
                (i + a).to_be_bytes().to_vec()
            );
        }
    }
    second.runtime.stop();
}

/// F1 to F3 on real threads, with other actors working beside them.
#[test]
fn panics_errors_and_cancels_leave_the_actor_whole() {
    let bucket = Bucket::new();
    let dir = Dir::new("failures");
    let mut node = Node::start(options(1, 1, dir.path("root")), &bucket);
    node.ok("a", &put("kept", b"1"));
    let built = u64::from_be_bytes(node.ok("a", &Ask::Builds).try_into().expect("eight bytes"));
    let mut beside = vec![];
    for i in 0..20 {
        beside.push(node.send("beside", &put(format!("k{i}"), b"1")));
    }

    let failed = node.ask("a", &Ask::WriteThenFail { key: "f".into() });
    assert!(matches!(failed, Outcome::HandlerError(_)), "{failed:?}");
    assert_eq!(node.get("a", "f"), Vec::<u8>::new());

    let panicked = node.ask("a", &Ask::WriteThenPanic { key: "p".into() });
    assert!(matches!(panicked, Outcome::HandlerError(_)), "{panicked:?}");
    assert_eq!(node.get("a", "p"), Vec::<u8>::new());

    let cancel = node.send_limited("a", &Ask::WriteThenHang { key: "c".into() }, Some(100));
    let cancelled = node.answer(cancel);
    assert!(
        matches!(cancelled, Answer::Reply(Outcome::HandlerError(_))),
        "{cancelled:?}"
    );
    assert_eq!(node.get("a", "c"), Vec::<u8>::new());

    // Each failure dropped the instance, and each next message built a new one.
    let now = u64::from_be_bytes(node.ok("a", &Ask::Builds).try_into().expect("eight bytes"));
    assert!(now > built, "built {built} then {now}");
    assert_eq!(node.get("a", "kept"), b"1".to_vec());
    for id in beside {
        assert_eq!(node.answer(id), Answer::Reply(Outcome::Ok(vec![])));
    }

    // A failed handler's message never leaves, and a successful one's does.
    let sent = node.ok(
        "a",
        &Ask::PutAndSend {
            key: "s".into(),
            to: "b".into(),
            id: 77,
        },
    );
    assert!(sent.is_empty());
    node.pause(Duration::from_millis(50));
    assert_eq!(node.delivered, vec![("b".to_owned(), 77)]);
    node.runtime.stop();
}

/// What the killed process needs, read from its working directory.
#[derive(Serialize, Deserialize)]
struct KillPlan {
    endpoint: String,
    root: String,
}
const KILL_PLAN: &str = "kill-plan.json";

/// The node the next test kills. It answers writes until it dies.
#[test]
#[ignore = "started by a_killed_node_restarts_on_the_same_files"]
fn killed_node_process() {
    let plan: KillPlan = serde_json::from_slice(&fs::read(KILL_PLAN).unwrap()).unwrap();
    let mut runtime =
        Runtime::<Kv>::start(options(1, 1, plan.root), client(&plan.endpoint)).unwrap();
    let events = runtime.take_events().unwrap();
    let mut sent = BTreeMap::new();
    loop {
        for _ in 0..4 {
            let id = sent.len() as u64 + 1;
            let key = format!("k{id}");
            sent.insert(id, key.clone());
            runtime.send(Message {
                id,
                actor: "victim".into(),
                body: serde_json::to_vec(&put(key, &id.to_be_bytes())).unwrap(),
                limit_ms: None,
                may_wait_for_room: true,
            });
        }
        while let Ok(event) = events.recv_timeout(Duration::from_millis(10)) {
            if let Event::Reply {
                message,
                outcome: Outcome::Ok(_),
            } = event
            {
                println!("answered {message}");
            }
        }
    }
}

/// F5: a real SIGKILL, then a new process on the same files. Every answered write is there.
#[test]
fn a_killed_node_restarts_on_the_same_files() {
    let bucket = Bucket::new();
    let dir = Dir::new("kill");
    let root = dir.path("root");
    let plan = dir.path("plan");
    fs::create_dir_all(&plan).unwrap();
    fs::write(
        Path::new(&plan).join(KILL_PLAN),
        serde_json::to_vec(&KillPlan {
            endpoint: bucket.endpoint.clone(),
            root: root.clone(),
        })
        .unwrap(),
    )
    .unwrap();

    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["killed_node_process", "--exact", "--ignored", "--nocapture"])
        .current_dir(&plan)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let stdout = child.stdout.take().unwrap();
    let (lines, answered) = mpsc::channel();
    let reader = spawn::thread("child-output".into(), move || {
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { return };
            if let Some(id) = line.split("answered ").nth(1)
                && let Ok(id) = id.parse::<u64>()
                && lines.send(id).is_err()
            {
                return;
            }
        }
    })
    .unwrap();

    let mut ids = vec![];
    while ids.len() < 200 {
        ids.push(
            answered
                .recv_timeout(ANSWER)
                .expect("the child stopped answering"),
        );
    }
    // `kill` on Unix is SIGKILL: no destructors, no flush, no goodbye.
    child.kill().unwrap();
    child.wait().unwrap();
    while let Ok(id) = answered.recv_timeout(Duration::from_millis(100)) {
        ids.push(id);
    }
    reader.join().unwrap();

    // The same node again, as a new process.
    let mut node = Node::start(options(1, 2, root), &bucket);
    let start = time::monotonic();
    for id in &ids {
        let key = format!("k{id}");
        assert_eq!(
            node.get("victim", &key),
            id.to_be_bytes().to_vec(),
            "{key} was answered and is gone"
        );
    }
    println!(
        "{} answered writes all there after a kill, read in {} ms",
        ids.len(),
        (time::monotonic() - start).as_millis()
    );
    node.runtime.stop();
}

/// Open files and resident memory of this process.
fn process_use() -> (usize, u64) {
    let files = fs::read_dir("/proc/self/fd").map_or(0, Iterator::count);
    let rss = fs::read_to_string("/proc/self/status")
        .unwrap_or_default()
        .lines()
        .find_map(|line| {
            line.strip_prefix("VmRSS:")
                .and_then(|v| v.split_whitespace().next().map(str::to_owned))
        })
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    (files, rss)
}

/// Load this many actors and say what it took and what failed first.
fn load_many(actors: u64) -> (u64, Vec<String>) {
    let bucket = Bucket::new();
    let dir = Dir::new("capacity");
    let mut o = options(1, 1, dir.path("root"));
    o.record = false;
    o.execution.loaded_limit = actors as usize;
    o.execution.loaded_limit += 1;
    let mut node = Node::start(o, &bucket);
    node.wait_for_lease();
    let (files_before, rss_before) = process_use();
    let start = time::monotonic();
    let mut loaded = 0;
    let mut failures = vec![];
    let mut report_at = 1_000;
    let mut pending = BTreeMap::new();
    for a in 0..actors {
        let id = node.send(&format!("actor-{a}"), &put("k", b"v"));
        pending.insert(id, a);
        // No more at once than the node loads at once, or waiters would take the test over.
        while pending.len() >= 64 {
            let (&first, _) = pending.iter().next().unwrap();
            match node.answer(first) {
                Answer::Reply(Outcome::Ok(_)) => loaded += 1,
                other => failures.push(format!("actor {}: {other:?}", pending[&first])),
            }
            pending.remove(&first);
            if loaded == report_at {
                let (files, rss) = process_use();
                println!(
                    "{loaded} actors: {} files, {} MiB resident, {} ms, longest core step {} ms",
                    files.saturating_sub(files_before),
                    rss.saturating_sub(rss_before) / 1024,
                    (time::monotonic() - start).as_millis(),
                    node.runtime.longest_step_ms()
                );
                report_at *= 2;
            }
            if failures.len() >= 5 {
                node.runtime.stop();
                return (loaded, failures);
            }
        }
    }
    for (id, a) in pending {
        match node.answer(id) {
            Answer::Reply(Outcome::Ok(_)) => loaded += 1,
            other => failures.push(format!("actor {a}: {other:?}")),
        }
    }
    let (files, rss) = process_use();
    let files = files.saturating_sub(files_before);
    let rss = rss.saturating_sub(rss_before);
    println!(
        "{loaded} actors loaded: {files} files ({:.1} per actor), {} MiB resident ({} KiB per actor), {} ms, longest core step {} ms",
        files as f64 / loaded.max(1) as f64,
        rss / 1024,
        rss / loaded.max(1),
        (time::monotonic() - start).as_millis(),
        node.runtime.longest_step_ms()
    );
    node.runtime.stop();
    (loaded, failures)
}

#[test]
fn a_thousand_loaded_actors_all_answer() {
    let (loaded, failures) = load_many(1_000);
    assert_eq!(failures, Vec::<String>::new());
    assert_eq!(loaded, 1_000);
}

/// Review item 4's measurement: run by hand, as it needs the time and the file limit.
#[test]
#[ignore = "takes minutes and needs a high open file limit: run by hand and read the output"]
fn ten_thousand_loaded_actors() {
    let (loaded, failures) = load_many(10_000);
    println!("loaded {loaded}; first failures: {failures:#?}");
}

// ---- How large the log grows ----

/// The largest log file anywhere under this directory.
fn largest_log_file(dir: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    let mut largest = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            largest = largest.max(largest_log_file(&path));
        } else if path.to_string_lossy().ends_with("-wal") {
            largest = largest.max(entry.metadata().map_or(0, |m| m.len()));
        }
    }
    largest
}

struct LogRun {
    peak_frames: u64,
    peak_file_bytes: u64,
    writes_per_second: u64,
}

/// One actor committing as fast as it can, with a queue in its mailbox so that a capture never
/// finds it idle.
fn busy_log(limit_frames: u64, writes: u64, value_bytes: usize) -> LogRun {
    let bucket = Bucket::new();
    let dir = Dir::new("log");
    let root = dir.path("root");
    let mut o = options(1, 1, root.clone());
    o.record = true;
    o.execution.log_limit_frames = limit_frames;
    let mut node = Node::start(o, &bucket);
    node.wait_for_lease();

    let (stop_watching, stop) = mpsc::channel::<()>();
    let watching = root.clone();
    let watcher = spawn::thread("log-watcher".into(), move || {
        let mut peak = 0;
        while stop.recv_timeout(Duration::from_millis(2)) == Err(RecvTimeoutError::Timeout) {
            peak = peak.max(largest_log_file(Path::new(&watching)));
        }
        PEAK_FILE.store(peak, Ordering::SeqCst);
    })
    .unwrap();

    let value = vec![9; value_bytes];
    let start = time::monotonic();
    let mut batch = vec![];
    for i in 0..writes {
        batch.push(node.send("busy", &put(format!("k{}", i % 512), &value)));
        if batch.len() == 200 {
            for id in batch.drain(..) {
                assert_eq!(node.answer(id), Answer::Reply(Outcome::Ok(vec![])));
            }
        }
    }
    for id in batch {
        assert_eq!(node.answer(id), Answer::Reply(Outcome::Ok(vec![])));
    }
    let took = time::monotonic() - start;
    drop(stop_watching);
    watcher.join().unwrap();
    let recording = node.runtime.recording();
    assert_eq!(storage_failures(&recording), Vec::<String>::new());
    node.runtime.stop();
    LogRun {
        peak_frames: log_peak_frames(&recording),
        peak_file_bytes: PEAK_FILE.load(Ordering::SeqCst),
        writes_per_second: writes * 1_000 / u64::try_from(took.as_millis()).unwrap().max(1),
    }
}
static PEAK_FILE: AtomicU64 = AtomicU64::new(0);

/// The default limit holds on real threads, where a commit often lands between a capturer's steps.
#[test]
fn the_log_stays_near_its_limit_under_full_speed_commits() {
    let limit = 256;
    let run = busy_log(limit, 3_000, 512);
    println!(
        "limit {limit} frames: peak {} frames, {} KiB file, {} writes/s",
        run.peak_frames,
        run.peak_file_bytes / 1024,
        run.writes_per_second
    );
    // One commit of these small writes adds a few frames past the limit.
    assert!(run.peak_frames <= limit + 16, "{}", run.peak_frames);
}

/// Review item 1's measurement: run by hand, and choose the limit from what it prints.
#[test]
#[ignore = "takes minutes: run by hand and read the output"]
fn log_growth_at_each_limit() {
    for value_bytes in [512, 16 << 10] {
        for limit in [u64::MAX, 65_536, 16_384, 4_096, 1_024, 256] {
            let run = busy_log(limit, 6_000, value_bytes);
            println!(
                "value {value_bytes} bytes, limit {limit} frames: peak {} frames, {} KiB file, {} writes/s",
                run.peak_frames,
                run.peak_file_bytes / 1024,
                run.writes_per_second
            );
        }
    }
}

// ---- What the plan's risks cost ----

/// The restore lane's work on a 240 MiB database, with downloads excluded, as the plan measured
/// it before change files were LTX. Compression makes the bytes matter, so it runs on both a
/// repeated value and values that do not compress.
#[test]
#[ignore = "a measurement: run by hand and read the output"]
fn what_a_large_restore_costs() {
    const MIB: usize = 240;
    fn timed<T>(label: &str, f: impl FnOnce() -> T) -> (T, u128) {
        let start = time::monotonic();
        let value = f();
        let took = (time::monotonic() - start).as_millis();
        println!("  {label}: {took} ms");
        (value, took)
    }
    for (label, compressible) in [
        ("repeated value", true),
        ("values that do not compress", false),
    ] {
        println!("{MIB} MiB database, {label}");
        let dir = Dir::new("large-restore");
        let disk = LocalDisk::real();
        let config = temperd_storage::Config::default();
        let root = dir.path("root");
        let source = format!("{root}/a");
        let mut db = ActorDb::install(&disk, &source, &[], &config).unwrap();
        let mut word = 88_172_645_463_325_252_u64;
        let mut chunk = vec![7_u8; 64 * 1024];
        for batch in 0..=(MIB * 16 / 256) {
            db.begin().unwrap();
            let mut txn = db.txn().unwrap();
            for i in 0..256 {
                if batch * 256 + i >= MIB * 16 {
                    break;
                }
                if !compressible {
                    for bytes in chunk.as_chunks_mut::<8>().0 {
                        word ^= word << 13;
                        word ^= word >> 7;
                        word ^= word << 17;
                        *bytes = word.to_le_bytes();
                    }
                }
                txn.put(format!("k{batch}-{i}").as_bytes(), &chunk).unwrap();
            }
            db.commit().unwrap();
        }
        db.release().unwrap();
        db.acquire().unwrap();
        let capture = db.pass(1, true, 0).unwrap().unwrap();
        let bytes = capture.file.encode();
        println!("  stored file: {} MiB", bytes.len() >> 20);
        drop(db);
        // What a restore does once its downloads are in hand: `LocalActors::install`.
        let (file, decode) = timed("decode and verify", || ChangeFile::decode(&bytes).unwrap());
        let target = format!("{root}/b");
        let (mut restored, install) = timed("install (rebuild, open, quick_check)", || {
            ActorDb::install(&disk, &target, &[file], &config).unwrap()
        });
        let (capture, first) = timed("first file of the epoch", || {
            restored.acquire().unwrap();
            restored.pass(1, true, 0).unwrap().unwrap()
        });
        let (_, encode) = timed("encode it", || capture.file.encode());
        println!("  total: {} ms", decode + install + first + encode);
    }
}

/// An actor whose hook always fails. Each message that arrives starts another attempt.
#[test]
#[ignore = "a measurement: run by hand and read the output"]
fn what_a_poison_actor_costs() {
    const ATTEMPTS: u64 = 20;
    let bucket = Bucket::new();
    let dir = Dir::new("poison");
    let mut node = Node::start(options(1, 1, dir.path("root")), &bucket);
    node.wait_for_lease();
    node.ok("poison", &put("k", &vec![1; 1 << 20]));
    HOOKS_FAIL.store(true, Ordering::SeqCst);
    // The next load fails, and so does every load after it.
    node.runtime.shutdown();
    node.runtime.stop();
    let mut node = Node::start(options(1, 2, dir.path("root")), &bucket);
    node.pause(Duration::from_secs(1));
    let before = bucket.store.requests().len();
    let start = time::monotonic();
    let mut refused = 0;
    for _ in 0..ATTEMPTS {
        let id = node.send("poison", &Ask::Builds);
        if matches!(node.answer(id), Answer::Refused(RefuseReason::LoadFailed)) {
            refused += 1;
        }
    }
    let took = time::monotonic() - start;
    let requests = bucket.store.requests();
    let mut by_kind = BTreeMap::new();
    for r in &requests[before..] {
        if r.key.contains("poison") {
            *by_kind.entry(r.method).or_insert(0_u64) += 1;
        }
    }
    println!(
        "{ATTEMPTS} messages, {refused} refused by the failed hook, in {} ms, requests for the actor {by_kind:?}",
        took.as_millis()
    );
    HOOKS_FAIL.store(false, Ordering::SeqCst);
    node.runtime.stop();
}

/// One actor's mailbox full of large messages, behind a handler that holds its thread. This
/// stops well short of running the machine out of memory, because the machine is shared.
#[test]
#[ignore = "a measurement: run by hand and read the output"]
fn what_waiting_messages_take() {
    let bucket = Bucket::new();
    let dir = Dir::new("mailbox");
    let mut node = Node::start(options(1, 1, dir.path("root")), &bucket);
    node.wait_for_lease();
    for bytes in [1_usize << 10, 1 << 20] {
        GATE.close();
        node.send("busy", &Ask::HoldThread);
        GATE.wait_for_held(1);
        let (_, before) = process_use();
        let ask = put("k", &vec![7; bytes]);
        let mut accepted = 0;
        for _ in 0..1_000 {
            node.send("busy", &ask);
            accepted += 1;
        }
        node.pause(Duration::from_secs(2));
        let (_, after) = process_use();
        println!(
            "{accepted} waiting messages of {bytes} bytes: {} MiB more resident, longest core step {} ms",
            after.saturating_sub(before) / 1024,
            node.runtime.longest_step_ms()
        );
        GATE.open();
        node.pause(Duration::from_secs(5));
    }
    node.runtime.stop();
}
