//! Messaging on real threads, over real gRPC with mutual TLS on loopback, with a loopback bucket.
//!
//! The simulator cannot say what a gRPC library does, so this does. It stays on one machine with no
//! AWS credentials, so real S3 and a real network between machines stay untested.
//!
//! Each test owns the process, as `scripts/run_tests.py` runs them. Beside each other in one process
//! they clear each other's counts of what started, and most fail with "the handler did not start".
mod common;
mod timer_workload;

use common::{Authority, Proxy, proxies, scratch_dir};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::io::Write;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::JoinHandle;
use std::time::Duration;
use temper_sdk::determinism::time;
use temperd_execution::Config;
use temperd_execution::actor::{Actor, Ctx, Timer};
use temperd_loopback::{Store, client};
use temperd_messaging::retry::send_with_budget;
use temperd_messaging::router::Input;
use temperd_messaging::{NeverRan, SendError};
use temperd_ownership::store::Operation;
use temperd_ownership::{LEASE_MS, Now, Owner, Process, RENEW_MS, owner_key};
use temperd_runtime::{Event, MessagingOptions, Options, Runtime, Threads, Tls, spawn};
use tokio::runtime::Runtime as Tokio;
use tokio::sync::{Notify, oneshot};

const ANSWER: Duration = Duration::from_secs(60);

// ---- The actor ----

#[derive(Clone, Debug, Serialize, Deserialize)]
enum Ask {
    /// Note the start in the actor's table, in the transaction this handler commits.
    Run {
        id: u64,
        reply_bytes: usize,
        hold: bool,
        ballast: Vec<u8>,
    },
    /// Note the start only in this process, so that it takes no write.
    Quick { id: u64 },
    /// Send a message to another actor, once this handler's changes are safe.
    SendOn { to: String, id: u64 },
    /// Every start the table holds, as JSON.
    Table,
    /// Set a timer this far ahead, which notes `id` when it runs.
    SetTimer { after_ms: u64, id: u64 },
}

fn run(id: u64) -> Ask {
    Ask::Run {
        id,
        reply_bytes: 0,
        hold: false,
        ballast: vec![],
    }
}

/// Handlers started, by message, counted in memory. All the nodes share this process, so it sees a
/// start that a kill takes away from the table.
static STARTS: Mutex<BTreeMap<u64, u64>> = Mutex::new(BTreeMap::new());
/// Handlers about to return.
static RETURNING: Mutex<BTreeSet<u64>> = Mutex::new(BTreeSet::new());
/// Timers run, by what they were set with, counted in memory.
static FIRED: Mutex<BTreeMap<u64, u64>> = Mutex::new(BTreeMap::new());
/// Each actor's loads, counted in memory, so a test can see that it unloaded and came back.
static LOADS: Mutex<BTreeMap<String, u64>> = Mutex::new(BTreeMap::new());
/// In a process that runs one node, which it is and where it says what ran.
static THIS_PROCESS: OnceLock<(u64, PathBuf)> = OnceLock::new();
static GATE: Notify = Notify::const_new();
static OPEN: AtomicBool = AtomicBool::new(true);

fn starts(id: u64) -> u64 {
    STARTS.lock().unwrap().get(&id).copied().unwrap_or(0)
}
fn fired(id: u64) -> u64 {
    FIRED.lock().unwrap().get(&id).copied().unwrap_or(0)
}
fn loads(actor: &str) -> u64 {
    LOADS.lock().unwrap().get(actor).copied().unwrap_or(0)
}
fn close_the_gate() {
    OPEN.store(false, Ordering::SeqCst);
}
fn open_the_gate() {
    OPEN.store(true, Ordering::SeqCst);
    GATE.notify_waiters();
}
fn until(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = time::monotonic() + ANSWER;
    while !done() {
        assert!(time::monotonic() < deadline, "{what}");
        spin(Duration::from_millis(5));
    }
}
/// Wait on a channel nothing will send on.
fn spin(how_long: Duration) {
    let (_keep, never) = std::sync::mpsc::channel::<()>();
    let _ = never.recv_timeout(how_long);
}

#[derive(Debug)]
struct Worker;
impl Actor for Worker {
    type Given = ();
    async fn activate(_: &(), ctx: &mut Ctx) -> Result<Self, String> {
        ctx.get(b"hook")?;
        *LOADS
            .lock()
            .unwrap()
            .entry(ctx.actor().to_owned())
            .or_insert(0) += 1;
        Ok(Self)
    }
    async fn on_timer(&mut self, _: &(), ctx: &mut Ctx, timer: Timer) -> Result<(), String> {
        let id = u64::from_be_bytes(timer.payload.try_into().unwrap());
        *FIRED.lock().unwrap().entry(id).or_insert(0) += 1;
        // A node in a process of its own says so in a file the test reads.
        if let Some((node, dir)) = THIS_PROCESS.get() {
            let line = format!("{} {node}\n", ctx.actor());
            fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(dir.join(FIRED_FILE))
                .and_then(|mut f| f.write_all(line.as_bytes()))
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }
    async fn handle(&mut self, _: &(), message: Vec<u8>, ctx: &mut Ctx) -> Result<Vec<u8>, String> {
        match serde_json::from_slice(&message).map_err(|e| e.to_string())? {
            Ask::Run {
                id,
                reply_bytes,
                hold,
                ballast: _,
            } => {
                *STARTS.lock().unwrap().entry(id).or_insert(0) += 1;
                let key = format!("started/{id}");
                let runs = ctx
                    .get(key.as_bytes())?
                    .map_or(0, |v| u64::from_be_bytes(v.try_into().unwrap()));
                ctx.put(key.as_bytes(), &(runs + 1).to_be_bytes())?;
                while hold && !OPEN.load(Ordering::SeqCst) {
                    let opened = GATE.notified();
                    if OPEN.load(Ordering::SeqCst) {
                        break;
                    }
                    opened.await;
                }
                RETURNING.lock().unwrap().insert(id);
                Ok(vec![3; reply_bytes])
            }
            Ask::Quick { id } => {
                *STARTS.lock().unwrap().entry(id).or_insert(0) += 1;
                Ok(vec![])
            }
            Ask::SendOn { to, id } => {
                ctx.send(to, id, serde_json::to_vec(&run(id)).unwrap())?;
                Ok(vec![])
            }
            Ask::Table => {
                let rows: Vec<(u64, u64)> = ctx
                    .list(b"started/")?
                    .into_iter()
                    .map(|(k, v)| {
                        let id = String::from_utf8(k).unwrap();
                        (
                            id["started/".len()..].parse().unwrap(),
                            u64::from_be_bytes(v.try_into().unwrap()),
                        )
                    })
                    .collect();
                Ok(serde_json::to_vec(&rows).unwrap())
            }
            Ask::SetTimer { after_ms, id } => {
                let due = Now::sample().wall_ms + after_ms;
                ctx.set_timer("t", due, &id.to_be_bytes(), 0)?;
                Ok(vec![])
            }
        }
    }
}

// ---- The nodes ----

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

struct Node {
    runtime: Option<Runtime<Worker>>,
    events: Receiver<Event>,
    ended: BTreeMap<u64, Result<Vec<u8>, SendError>>,
    next_call: u64,
    proxy: Option<Proxy>,
    /// What this node's lease says.
    address: String,
}
impl Node {
    fn runtime(&self) -> &Runtime<Worker> {
        self.runtime.as_ref().expect("this node has been killed")
    }
    fn take_event(&mut self, event: Event) {
        match event {
            Event::Finished { call, result } => {
                self.ended.insert(call, result);
            }
            Event::DeliveryEnded {
                message, result, ..
            } => {
                self.ended.insert(message, result);
            }
            Event::LeaseReady
            | Event::Stopped(_)
            | Event::HandedOff(_)
            | Event::StartEnded { .. } => {}
            other => panic!("Messaging should have taken this: {other:?}"),
        }
    }
    /// Take what has come in, for no longer than this.
    fn pump(&mut self, how_long: Duration) {
        if let Ok(event) = self.events.recv_timeout(how_long) {
            self.take_event(event);
        }
        while let Ok(event) = self.events.try_recv() {
            self.take_event(event);
        }
    }
    fn send(&mut self, actor: &str, id: u64, ask: &Ask) {
        self.runtime().call(Input::Send {
            call: id,
            actor: actor.to_owned(),
            body: serde_json::to_vec(ask).unwrap(),
            limit_ms: None,
            wait_ms: None,
            has_caller: true,
            retry_ms: None,
        });
    }
    /// How this send ended, once it has.
    fn end_of(&mut self, id: u64) -> Result<Vec<u8>, SendError> {
        let deadline = time::monotonic() + ANSWER;
        loop {
            if let Some(result) = self.ended.remove(&id) {
                return result;
            }
            assert!(time::monotonic() < deadline, "message {id} has not ended");
            self.pump(Duration::from_millis(50));
        }
    }
    /// A call that gets through, with the helper's budget paying for what can clear up.
    fn must(&mut self, actor: &str, ask: &Ask) -> Vec<u8> {
        self.next_call += 1;
        let call = self.next_call;
        self.runtime().call(send_with_budget(
            call,
            actor,
            serde_json::to_vec(ask).unwrap(),
            None,
            ANSWER.as_millis() as u64 / 2,
        ));
        self.end_of(call)
            .unwrap_or_else(|e| panic!("{actor} {ask:?}: {e:?}"))
    }
    /// The rows of an actor's table.
    fn table(&mut self, actor: &str) -> BTreeMap<u64, u64> {
        let rows: Vec<(u64, u64)> = serde_json::from_slice(&self.must(actor, &Ask::Table)).unwrap();
        rows.into_iter().collect()
    }
    fn kill(&mut self) {
        if let Some(runtime) = self.runtime.take() {
            runtime.stop();
        }
    }
}

struct World {
    bucket: Bucket,
    dir: PathBuf,
    authority: Authority,
    proxies: Tokio,
    nodes: BTreeMap<u64, Node>,
    execution: Config,
}
impl World {
    fn new(name: &str) -> Self {
        let dir = scratch_dir("temperd-net", name);
        STARTS.lock().unwrap().clear();
        RETURNING.lock().unwrap().clear();
        FIRED.lock().unwrap().clear();
        LOADS.lock().unwrap().clear();
        open_the_gate();
        Self {
            bucket: Bucket::new(),
            dir,
            authority: Authority::new(),
            proxies: proxies(),
            nodes: BTreeMap::new(),
            execution: Config::default(),
        }
    }
    fn start(&mut self, node: u64, tls: Tls, behind_proxy: bool) {
        self.start_boot(node, 1, tls, behind_proxy);
    }
    fn start_boot(&mut self, node: u64, boot: u64, tls: Tls, behind_proxy: bool) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let real = listener.local_addr().unwrap();
        let proxy = behind_proxy.then(|| Proxy::start(self.proxies.handle(), real));
        let address = proxy.as_ref().map_or(real, |p| p.address).to_string();
        let options = Options {
            process: Process { node, boot },
            address: address.clone(),
            root: self
                .dir
                .join(format!("node-{node}-{boot}"))
                .to_str()
                .unwrap()
                .to_owned(),
            execution: self.execution,
            storage: temperd_storage::Config::default(),
            threads: Threads::default(),
            record: false,
            shared: std::sync::Arc::new(()),
        };
        let mut runtime = Runtime::start_with_messaging(
            options,
            client(&self.bucket.endpoint),
            MessagingOptions::new(listener, tls),
        )
        .unwrap();
        let events = runtime.take_events().unwrap();
        self.nodes.insert(
            node,
            Node {
                runtime: Some(runtime),
                events,
                ended: BTreeMap::new(),
                next_call: 1 << 40,
                proxy,
                address,
            },
        );
    }
    /// Nodes in one authority, with the last one behind a proxy if asked. Each has its lease.
    fn nodes(&mut self, count: u64, last_behind_proxy: bool) {
        for node in 1..=count {
            let tls = self.authority.node();
            self.start(node, tls, last_behind_proxy && node == count);
        }
        for node in 1..=count {
            self.node(node).must(&format!("here/{node}"), &Ask::Table);
        }
    }
    fn node(&mut self, node: u64) -> &mut Node {
        self.nodes.get_mut(&node).unwrap()
    }
    fn proxy(&mut self, node: u64) -> Proxy {
        self.node(node).proxy.clone().unwrap()
    }
    /// Take each node's events while time passes.
    fn pump_all(&mut self, how_long: Duration) {
        for node in self.nodes.values_mut() {
            node.pump(how_long / 16);
        }
    }
}
impl Drop for World {
    fn drop(&mut self) {
        for node in self.nodes.values_mut() {
            node.kill();
        }
        let _ = fs::remove_dir_all(&self.dir);
    }
}

// ---- The checks ----

/// The scanner's wake for an unloaded actor reaches the node its record names, over mutual TLS.
/// Node 1 holds the scanner record and has no other reason to connect to node 2.
#[test]
fn a_wake_crosses_the_network_to_the_node_the_record_names() {
    let mut w = World::new("wake");
    w.execution.idle_ms = 200;
    w.execution.timers.scan_ms = 200;
    w.execution.timers.scanner_renew_ms = 200;
    w.execution.timers.scanner_expiry_ms = 5_000;
    // An entry names a minute, so a wake can come before the deadline, and this short idle time then
    // unloads the actor again. Wake it again soon.
    w.execution.timers.rewake_ms = 500;
    w.execution.timers.rewake_cap_ms = 500;
    let tls = w.authority.node();
    w.start(1, tls, false);
    w.node(1).must("here/1", &Ask::Table);
    let scanner = w.bucket.store.clone();
    until("node 1 takes the scanner record", || {
        scanner
            .writes()
            .iter()
            .any(|w| w.key == "wake/scanner.json")
    });
    let tls = w.authority.node();
    w.start(2, tls, true);
    w.node(2).must("here/2", &Ask::Table);

    let timer = Ask::SetTimer {
        after_ms: 3_000,
        id: 9,
    };
    w.node(2).must("sleeper", &timer);
    let proxy = w.proxy(2);
    let set = time::monotonic();
    assert_eq!(fired(9), 0);

    until("the timer fires", || fired(9) == 1);
    assert!(proxy.accepted() >= 1, "the wake came over the network");
    println!(
        "a wake crossed gRPC and the timer fired {} ms after it was set for 3,000 ms",
        (time::monotonic() - set).as_millis()
    );
    spin(Duration::from_secs(1));
    assert_eq!(fired(9), 1, "it fired once");
}

/// One round trip, a route that stays, the 4 MiB limit from both sides of it.
#[test]
fn a_message_crosses_nodes_over_mutual_tls_and_its_route_stays() {
    let mut w = World::new("cross");
    w.nodes(2, false);
    assert!(w.node(2).must("a", &run(1)).is_empty());
    w.node(1).send("a", 2, &run(2));
    assert_eq!(w.node(1).end_of(2), Ok(vec![]));
    let reads = w.node(1).runtime().messaging_counts().unwrap().lookup_reads;
    w.node(1).send("a", 3, &run(3));
    assert_eq!(w.node(1).end_of(3), Ok(vec![]));
    assert_eq!(
        w.node(1).runtime().messaging_counts().unwrap().lookup_reads,
        reads,
        "the route stood"
    );
    assert_eq!((starts(1), starts(2), starts(3)), (1, 1, 1));

    let limit = 4 * 1024 * 1024;
    let body = |bytes| Ask::Run {
        id: 4,
        reply_bytes: 0,
        hold: false,
        // JSON writes each byte as two digits and a comma.
        ballast: vec![1; bytes / 2],
    };
    w.node(1).send("a", 4, &body(limit - 1024));
    assert_eq!(w.node(1).end_of(4), Ok(vec![]));
    w.node(1).send("a", 5, &body(limit + 1024));
    assert_eq!(
        w.node(1).end_of(5),
        Err(SendError::NeverRan(NeverRan::TooLarge))
    );
    // A reply has no limit of its own, and one larger than a message must not break the connection.
    w.node(1).send(
        "a",
        6,
        &Ask::Run {
            id: 6,
            reply_bytes: limit * 2,
            hold: false,
            ballast: vec![],
        },
    );
    assert_eq!(w.node(1).end_of(6).unwrap().len(), limit * 2);
}

/// A process that keeps its port open after it is replaced. Node 1 has a connection to it, and the lease now names another address.
/// One refusal forgets the route, and the lookup after it has to reach the new process over a new connection.
#[test]
fn a_replaced_process_with_its_port_open_keeps_no_peer_from_its_replacement() {
    let mut w = World::new("new-address");
    w.nodes(2, false);
    assert!(w.node(2).must("a", &run(1)).is_empty());
    w.node(1).send("a", 2, &run(2));
    assert_eq!(w.node(1).end_of(2), Ok(vec![]));
    assert_eq!((starts(1), starts(2)), (1, 1));

    let old = w.nodes.remove(&2).unwrap();
    old.runtime().shutdown();
    let tls = w.authority.node();
    w.start_boot(2, 2, tls, false);
    assert_ne!(w.node(2).address, old.address);
    // The record names node 2 again, so node 1 cannot simply claim the actor once the old process has handed it off.
    assert!(w.node(2).must("a", &run(100)).is_empty());

    let mut heard = vec![];
    let mut id = 2;
    let deadline = time::monotonic() + ANSWER;
    let got_through = loop {
        assert!(
            time::monotonic() < deadline,
            "never reached the replacement, and heard {heard:?}"
        );
        id += 1;
        w.node(1).send("a", id, &run(id));
        match w.node(1).end_of(id) {
            Ok(_) => break id,
            Err(SendError::NeverRan(why)) => heard.push(why),
            other => panic!("{other:?}"),
        }
        spin(Duration::from_millis(100));
    };
    println!("through on call {got_through} after {heard:?}");
    assert_eq!(starts(got_through), 1);
    // The next call needs no lookup and no new connection, and the old process's port is still open.
    let reads = w.node(1).runtime().messaging_counts().unwrap().lookup_reads;
    w.node(1).send("a", got_through + 1, &run(got_through + 1));
    assert_eq!(w.node(1).end_of(got_through + 1), Ok(vec![]));
    assert_eq!(
        w.node(1).runtime().messaging_counts().unwrap().lookup_reads,
        reads
    );
    assert!(std::net::TcpStream::connect(&old.address).is_ok());
    let mut old = old;
    old.kill();
}

/// Only the authority's certificates get a handler to run.
#[test]
fn certificates_from_another_authority_or_none_cannot_connect() {
    let mut w = World::new("certs");
    w.nodes(2, false);
    w.node(2).must("a", &run(1));
    let stranger = Authority::new();

    // Trusts another authority, with a certificate from it. It rejects the node it connects to.
    w.start(3, stranger.node(), false);
    w.node(3).send("a", 30, &run(30));
    let end = w.node(3).end_of(30);
    println!("a node from another authority hears {end:?}");
    assert_eq!(end, Err(SendError::NeverRan(NeverRan::NoConnection)));
    assert_eq!(starts(30), 0);

    // Trusts the right authority and shows a certificate from another. The other side rejects it, so
    // the sender may see an open that worked, and it then gets the unknown error, which is safe.
    let (certificate, key) = stranger.identity();
    let wrong_certificate = Tls {
        authority: w.authority.pem.clone(),
        certificate,
        key,
    };
    w.start(4, wrong_certificate, false);
    w.node(4).send("a", 40, &run(40));
    let end = w.node(4).end_of(40);
    println!("a node showing another authority's certificate hears {end:?}");
    assert!(end.is_err());
    assert_eq!(starts(40), 0);

    // A node of the cluster will not connect to a stranger either.
    let lease = w.node(3).must("strange", &Ask::Table);
    assert_eq!(lease, b"[]");
    w.node(1).send("strange", 50, &run(50));
    let end = w.node(1).end_of(50);
    println!("a node that connects to a stranger hears {end:?}");
    assert_eq!(end, Err(SendError::NeverRan(NeverRan::NoConnection)));
    assert_eq!(starts(50), 0);

    // No certificate at all, and no TLS at all.
    let address = w.node(2).address.clone();
    let body = serde_json::to_vec(&run(60)).unwrap();
    let (no_certificate, plain) = w.proxies.block_on(common::without_a_certificate(
        &address,
        w.authority.pem.clone(),
        body,
    ));
    println!("no certificate: {no_certificate}");
    println!("no TLS: {plain}");
    assert!(no_certificate.starts_with("failed"), "{no_certificate}");
    assert!(plain.starts_with("failed"), "{plain}");
    assert_eq!(starts(60), 0);
}

/// A route from node 1 to an actor on node 2, which sits behind a proxy.
fn staged(name: &str) -> (World, Proxy) {
    let mut w = World::new(name);
    w.nodes(2, true);
    w.node(2).must("a", &run(1));
    w.node(1).send("a", 2, &run(2));
    assert_eq!(w.node(1).end_of(2), Ok(vec![]));
    let proxy = w.proxy(2);
    (w, proxy)
}

/// The far side stops at each stage of a call. Only a failed open proves nothing ran.
#[test]
fn a_connection_killed_at_each_stage_gets_the_right_error() {
    // The far side has gone before the request, and the node has heard. The open fails, so the
    // message never ran, and the sender can say so.
    let (mut w, _proxy) = staged("gone");
    w.node(2).kill();
    spin(Duration::from_secs(1));
    w.node(1).send("a", 10, &run(10));
    assert_eq!(
        w.node(1).end_of(10),
        Err(SendError::NeverRan(NeverRan::NoConnection))
    );
    assert_eq!(starts(10), 0);
    drop(w);

    // The request is on its way and the connection goes. No handler ran, and the sender cannot know.
    let (mut w, proxy) = staged("before");
    proxy.stall_up(true);
    w.node(1).send("a", 10, &run(10));
    spin(Duration::from_millis(300));
    proxy.cut();
    let end = w.node(1).end_of(10);
    assert!(matches!(end, Err(SendError::Unknown(_))), "{end:?}");
    proxy.stall_up(false);
    spin(Duration::from_millis(300));
    assert_eq!(starts(10), 0, "the frame did not get there");
    drop(w);

    // The handler has the message and the connection goes. It finishes, with the sender gone.
    let (mut w, proxy) = staged("after");
    close_the_gate();
    w.node(1).send(
        "a",
        10,
        &Ask::Run {
            id: 10,
            reply_bytes: 0,
            hold: true,
            ballast: vec![],
        },
    );
    until("the handler did not start", || starts(10) == 1);
    proxy.cut();
    let end = w.node(1).end_of(10);
    assert!(matches!(end, Err(SendError::Unknown(_))), "{end:?}");
    open_the_gate();
    w.node(1).send("a", 11, &run(11));
    assert_eq!(w.node(1).end_of(11), Ok(vec![]), "the next open works");
    assert_eq!(w.node(1).table("a").get(&10), Some(&1));
    assert_eq!(starts(10), 1);
    drop(w);

    // The reply is on its way and the connection goes. The handler ran, and the sender cannot know.
    let (mut w, proxy) = staged("during");
    close_the_gate();
    w.node(1).send(
        "a",
        10,
        &Ask::Run {
            id: 10,
            reply_bytes: 1 << 20,
            hold: true,
            ballast: vec![],
        },
    );
    until("the handler did not start", || starts(10) == 1);
    proxy.stall_down(true);
    open_the_gate();
    until("the handler did not return", || {
        RETURNING.lock().unwrap().contains(&10)
    });
    spin(Duration::from_millis(300));
    proxy.cut();
    let end = w.node(1).end_of(10);
    assert!(matches!(end, Err(SendError::Unknown(_))), "{end:?}");
    proxy.stall_down(false);
    assert_eq!(w.node(1).table("a").get(&10), Some(&1));
    assert_eq!(starts(10), 1, "nothing sent it again");
    drop(w);

    // A connection opens and then stops moving bytes before TLS is done. Nothing went out, and the
    // open's time limit says so.
    let (mut w, proxy) = staged("open");
    proxy.cut();
    proxy.stall_up(true);
    spin(Duration::from_secs(1));
    let began = time::monotonic();
    w.node(1).send("a", 10, &run(10));
    assert_eq!(
        w.node(1).end_of(10),
        Err(SendError::NeverRan(NeverRan::NoConnection))
    );
    println!(
        "a stalled open ended the send in {:?}",
        time::monotonic() - began
    );
    proxy.stall_up(false);
    assert_eq!(starts(10), 0);
}

/// An idle connection breaks. The node hears at once, so tonic gets no chance to reconnect it behind
/// the sender's back, and the next message opens a connection of its own.
#[test]
fn an_idle_connection_that_breaks_is_heard_and_not_used_again() {
    let (mut w, proxy) = staged("idle");
    let connections = proxy.accepted();
    proxy.cut();
    spin(Duration::from_secs(1));
    assert_eq!(proxy.accepted(), connections, "nothing has opened another");
    w.node(1).send("a", 10, &run(10));
    assert_eq!(w.node(1).end_of(10), Ok(vec![]));
    assert_eq!(proxy.accepted(), connections + 1);
    assert_eq!(starts(10), 1);
}

/// Calls race cuts of their connection. What the sender hears has to agree with what ran.
#[test]
fn calls_racing_cuts_start_each_handler_at_most_once() {
    let (mut w, proxy) = staged("race");
    let rounds = 600_u64;
    let mut seen = BTreeMap::new();
    for round in 0..rounds {
        let id = 1_000 + round;
        w.node(1).send("a", id, &run(id));
        if round % 4 == 0 {
            // The sender's next open and its frame take about this long.
            spin(Duration::from_micros(round % 20 * 250));
            proxy.cut();
        }
        let end = w.node(1).end_of(id);
        let key = match &end {
            Ok(_) => "reply".to_owned(),
            Err(SendError::Unknown(why)) => format!("unknown: {why}"),
            Err(SendError::NeverRan(why)) => format!("never ran: {why:?}"),
            Err(SendError::Handler(why)) => panic!("{why}"),
        };
        *seen.entry(key).or_insert(0_u64) += 1;
        match end {
            Ok(_) => assert_eq!(starts(id), 1, "message {id}"),
            Err(SendError::NeverRan(_)) => assert_eq!(starts(id), 0, "message {id}"),
            _ => assert!(starts(id) <= 1, "message {id}"),
        }
    }
    let table = w.node(1).table("a");
    let opened = proxy.accepted();
    println!("{rounds} calls over {opened} connections: {seen:?}");
    assert!(table.values().all(|runs| *runs == 1), "{table:?}");
    assert!(STARTS.lock().unwrap().values().all(|n| *n <= 1));
    assert!(seen.keys().any(|k| k.starts_with("unknown")), "{seen:?}");
}

/// A peer stops reading during a wait. Keepalive ends the wait at about 20 s, and nothing goes again.
#[test]
fn a_peer_that_stops_reading_ends_a_wait_at_about_20_s() {
    let (mut w, proxy) = staged("stall");
    close_the_gate();
    w.node(1).send(
        "a",
        10,
        &Ask::Run {
            id: 10,
            reply_bytes: 0,
            hold: true,
            ballast: vec![],
        },
    );
    until("the handler did not start", || starts(10) == 1);
    proxy.stall_up(true);
    proxy.stall_down(true);
    let began = time::monotonic();
    let end = w.node(1).end_of(10);
    let took = time::monotonic() - began;
    println!("a stalled peer ended the wait in {took:?}: {end:?}");
    assert!(matches!(end, Err(SendError::Unknown(_))), "{end:?}");
    assert!(
        (Duration::from_secs(15)..Duration::from_secs(30)).contains(&took),
        "{took:?}"
    );
    open_the_gate();
    assert_eq!(starts(10), 1);
}

/// A peer that takes frames and reads nothing holds thousands of sends. Its neighbours' leases stay
/// on time, because the net runtime is the only thing that waits on it.
#[test]
fn a_slow_peer_does_not_delay_lease_renewals() {
    let (mut w, proxy) = staged("slow");
    proxy.stall_up(true);
    proxy.stall_down(true);
    let start = time::monotonic();
    let long_enough = Duration::from_millis(2 * RENEW_MS + 2_000);
    let mut sent = 0_u64;
    while time::monotonic() - start < long_enough {
        for _ in 0..200 {
            sent += 1;
            w.node(1).send("a", 10_000 + sent, &run(10_000 + sent));
        }
        w.node(1).pump(Duration::from_millis(50));
    }
    let end = time::monotonic().as_millis();
    let gap = w.bucket.longest_renewal_gap(1, start.as_millis(), end);
    let longest_step = w.node(1).runtime().longest_step_ms();
    let counts = w.node(1).runtime().messaging_counts().unwrap();
    println!(
        "{sent} sends at a stalled peer in {} ms: longest renewal gap {gap} ms, longest step \
         {longest_step} ms, {} waiting at most, {} past the limit",
        end - start.as_millis(),
        counts.highest_peer_waiting,
        counts.over_peer_limit
    );
    assert!(
        gap < u128::from(RENEW_MS) + 2_000,
        "renewals fell behind: {gap} ms"
    );
}

/// Real load with a node killed. Each message's handler starts at most once, as the table in each
/// actor's database counts it, and what a sender heard agrees.
#[test]
fn real_load_with_a_node_killed_starts_each_handler_at_most_once() {
    let mut w = World::new("load");
    w.nodes(3, false);
    let actors: Vec<String> = (0..24).map(|i| format!("worker/{i}")).collect();
    for (i, actor) in actors.iter().enumerate() {
        w.node(1 + i as u64 % 3).must(actor, &Ask::Table);
    }
    // Sends with a caller, by the node they came from.
    let mut sent: BTreeMap<u64, u64> = BTreeMap::new();
    // Messages that write a row, as opposed to those that only pass a message on.
    let mut writes: BTreeSet<u64> = BTreeSet::new();
    // Messages from handlers, which end on whichever node ran the handler.
    let mut from_handlers: BTreeSet<u64> = BTreeSet::new();
    let mut next = 1_000_u64;
    let start = time::monotonic();
    let run_for = Duration::from_millis(LEASE_MS * 2 + 5_000);
    let kill_at = Duration::from_secs(5);
    let mut killed = false;
    let mut random = 0x2545_F491_4F6C_DD1D_u64;
    while time::monotonic() - start < run_for {
        if !killed && time::monotonic() - start >= kill_at {
            killed = true;
            w.node(3).kill();
        }
        for _ in 0..12 {
            random ^= random << 13;
            random ^= random >> 7;
            random ^= random << 17;
            let up = if killed { 2 } else { 3 };
            let from = 1 + random % up;
            let actor = &actors[(random >> 8) as usize % actors.len()];
            next += 1;
            if random >> 40 & 7 == 0 {
                // A handler's message, which nobody waits for.
                let carrier = next;
                next += 1;
                let to = actors[(random >> 16) as usize % actors.len()].clone();
                let ask = Ask::SendOn { to, id: next };
                w.node(from).send(actor, carrier, &ask);
                sent.insert(carrier, from);
                from_handlers.insert(next);
                writes.insert(next);
            } else {
                w.node(from).send(actor, next, &run(next));
                sent.insert(next, from);
                writes.insert(next);
            }
        }
        w.pump_all(Duration::from_millis(80));
    }
    // A node whose renewals stall stops, and its refusals would read as something else below.
    let end = time::monotonic().as_millis();
    for node in [1, 2] {
        let gap = w.bucket.longest_renewal_gap(node, start.as_millis(), end);
        assert!(
            gap < u128::from(RENEW_MS) + 2_000,
            "node {node}'s renewals fell behind: {gap} ms"
        );
    }
    // A handler's message spends up to its budget of 20 s, and one whose handler died has no end.
    let settled = time::monotonic() + Duration::from_secs(25);
    while time::monotonic() < settled {
        w.pump_all(Duration::from_millis(160));
    }
    let mut ended = BTreeMap::new();
    for (id, from) in sent.iter().filter(|(_, from)| **from != 3) {
        ended.insert(*id, w.node(*from).end_of(*id));
    }
    let lost_with_the_node = sent.len() - ended.len();
    for node in [1, 2] {
        let node = w.node(node);
        ended.extend(std::mem::take(&mut node.ended));
    }

    let mut table = BTreeMap::new();
    for actor in &actors {
        for (id, runs) in w.node(1).table(actor) {
            assert_eq!(runs, 1, "message {id} ran {runs} times in {actor}");
            assert!(
                table.insert(id, actor.clone()).is_none(),
                "message {id} ran in two actors"
            );
        }
    }
    let mut ends = BTreeMap::new();
    for (id, end) in &ended {
        let key = match end {
            Ok(_) => "reply",
            Err(SendError::NeverRan(_)) => "never ran",
            Err(SendError::Unknown(_)) => "unknown",
            Err(SendError::Handler(_)) => "handler error",
        };
        *ends.entry(key).or_insert(0_u64) += 1;
        if !writes.contains(id) {
            continue;
        }
        match end {
            Ok(_) => assert!(table.contains_key(id), "message {id} replied, with no row"),
            Err(SendError::NeverRan(_)) => {
                assert_eq!(starts(*id), 0, "message {id} ran, and heard it never did");
                assert!(!table.contains_key(id), "message {id} has a row");
            }
            _ => {}
        }
    }
    let most = STARTS.lock().unwrap().values().copied().max().unwrap_or(0);
    let handler_errors: u64 = [1, 2]
        .iter()
        .map(|n| {
            w.node(*n)
                .runtime()
                .messaging_counts()
                .unwrap()
                .handler_send_errors
        })
        .sum();
    println!(
        "{} sends and {} from handlers, {lost_with_the_node} sent by the killed node, {} rows, ends \
         {ends:?}, {handler_errors} handler errors counted, most starts of one message {most}",
        sent.len(),
        from_handlers.len(),
        table.len(),
    );
    assert_eq!(most, 1, "a handler started twice");
    assert!(ends.get("reply").copied().unwrap_or(0) > 0);
    assert!(ends.get("unknown").copied().unwrap_or(0) > 0, "{ends:?}");
}

/// The limit on waiting sends sits below the streams a connection allows, so all of them move, and a
/// send past the limit hears at once.
#[test]
fn ten_thousand_waiting_sends_all_get_a_stream() {
    let mut w = World::new("streams");
    w.execution.mailbox_limit = 20_000;
    w.nodes(2, false);
    w.node(2).must("a", &Ask::Table);
    w.node(1).send("a", 1, &run(1));
    assert_eq!(w.node(1).end_of(1), Ok(vec![]));
    close_the_gate();
    w.node(1).send(
        "a",
        2,
        &Ask::Run {
            id: 2,
            reply_bytes: 0,
            hold: true,
            ballast: vec![],
        },
    );
    until("the handler did not start", || starts(2) == 1);

    let limit = 10_000_u64;
    let began = time::monotonic();
    for i in 0..limit - 1 {
        let id = 100 + i;
        w.node(1).send("a", id, &Ask::Quick { id });
        if i % 500 == 499 {
            let up_to = i;
            until("the sends fell behind", || {
                let counts = w.node(1).runtime().messaging_counts().unwrap();
                counts.highest_peer_waiting as u64 > up_to
            });
        }
    }
    until("not all were waiting", || {
        let counts = w.node(1).runtime().messaging_counts().unwrap();
        counts.highest_peer_waiting as u64 == limit
    });
    let sent_in = time::monotonic() - began;
    let id = 100 + limit;
    w.node(1).send("a", id, &Ask::Quick { id });
    assert_eq!(
        w.node(1).end_of(id),
        Err(SendError::NeverRan(NeverRan::TooManyWaiting))
    );
    let began = time::monotonic();
    open_the_gate();
    for i in 0..limit - 1 {
        let id = 100 + i;
        assert_eq!(w.node(1).end_of(id), Ok(vec![]), "message {id}");
    }
    println!(
        "{limit} waiting sends in {sent_in:?}, all answered in {:?}",
        time::monotonic() - began
    );
    assert_eq!(STARTS.lock().unwrap().len() as u64, limit + 1);
}

/// There is no limit on the bytes in a mailbox, so this records what one costs.
/// h2 closes a connection when small frames sit unread past a budget set by its connection window.
/// The stalled proxy holds a burst back, so it reaches the far node at once.
#[test]
fn a_burst_of_small_messages_arriving_at_once_keeps_its_connection() {
    let mut w = World::new("burst");
    w.execution.mailbox_limit = 20_000;
    w.nodes(2, true);
    w.node(2).must("a", &run(1));
    w.node(1).send("a", 2, &run(2));
    assert_eq!(w.node(1).end_of(2), Ok(vec![]));
    let proxy = w.proxy(2);
    w.node(1).send("a", 3, &run(3));
    assert_eq!(w.node(1).end_of(3), Ok(vec![]));
    let connections = proxy.accepted();
    assert!(connections >= 1, "the sends do not go through the proxy");

    proxy.stall_up(true);
    let burst = 9_000_u64;
    for i in 0..burst {
        let id = 100 + i;
        w.node(1).send("a", id, &Ask::Quick { id });
        if i % 500 == 499 {
            let up_to = i;
            until("the sends fell behind", || {
                let counts = w.node(1).runtime().messaging_counts().unwrap();
                counts.highest_peer_waiting as u64 > up_to
            });
        }
    }
    spin(Duration::from_millis(500));
    proxy.stall_up(false);
    for i in 0..burst {
        let id = 100 + i;
        assert_eq!(w.node(1).end_of(id), Ok(vec![]), "message {id}");
    }
    assert_eq!(proxy.accepted(), connections, "the connection was closed");
}

#[test]
fn what_large_messages_in_a_mailbox_cost() {
    let mut w = World::new("large");
    w.execution.mailbox_limit = 256;
    w.nodes(2, false);
    w.node(2).must("a", &Ask::Table);
    close_the_gate();
    w.node(1).send(
        "a",
        1,
        &Ask::Run {
            id: 1,
            reply_bytes: 0,
            hold: true,
            ballast: vec![],
        },
    );
    until("the handler did not start", || starts(1) == 1);
    let count = 64_u64;
    // Bytes above 99 take three digits and a comma in JSON. The message sits just under 4 MiB.
    let ballast = vec![200_u8; 1_000_000];
    let before = resident_kib();
    let began = time::monotonic();
    for id in 100..100 + count {
        let ask = Ask::Run {
            id,
            reply_bytes: 0,
            hold: false,
            ballast: ballast.clone(),
        };
        assert!(serde_json::to_vec(&ask).unwrap().len() < 4 * 1024 * 1024);
        w.node(1).send("a", id, &ask);
    }
    spin(Duration::from_secs(3));
    let waiting_kib = resident_kib();
    let waited = time::monotonic() - began;
    let began = time::monotonic();
    open_the_gate();
    for id in 100..100 + count {
        assert_eq!(w.node(1).end_of(id), Ok(vec![]), "message {id}");
    }
    println!(
        "{count} messages of just under 4 MiB waiting on one actor: resident {before} KiB to \
         {waiting_kib} KiB after {waited:?}, drained in {:?}, longest step on the owner {} ms",
        time::monotonic() - began,
        w.node(2).runtime().longest_step_ms(),
    );
}

fn resident_kib() -> u64 {
    fs::read_to_string("/proc/self/status")
        .unwrap_or_default()
        .lines()
        .find_map(|line| {
            line.strip_prefix("VmRSS:")
                .and_then(|v| v.split_whitespace().next().map(str::to_owned))
        })
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}

// ---- A timer on an actor another node owns ----

/// Scans and wakes close together, and an actor that goes idle at once, so that a timer's actor is
/// unloaded when its timer comes due.
fn quick_timers(execution: &mut Config) {
    execution.idle_ms = 300;
    execution.timers.scan_ms = 200;
    execution.timers.scanner_renew_ms = 200;
    execution.timers.scanner_expiry_ms = 1_000;
    execution.timers.rewake_ms = 300;
    execution.timers.rewake_cap_ms = 600;
}
fn timed(node: u64) -> String {
    format!("timed/{node}")
}

impl World {
    /// The node the bucket's owner record names for this actor.
    fn holder_of(&self, actor: &str) -> Option<u64> {
        let bucket = client(&self.bucket.endpoint);
        let response = self
            .proxies
            .block_on(bucket.execute(&Operation::get(owner_key(actor))));
        let (owner, _) = response.object::<Owner>().unwrap()?;
        owner.holder.map(|holder| holder.node)
    }
}

/// Only one node scans, so before wakes crossed nodes only the timer on its own actor ran.
#[test]
fn a_scan_runs_the_timers_of_unloaded_actors_on_the_nodes_that_own_them() {
    let mut w = World::new("wakes");
    quick_timers(&mut w.execution);
    w.nodes(3, false);
    for node in 1..=3 {
        let ask = Ask::SetTimer {
            after_ms: 3_000,
            id: node,
        };
        w.node(node).must(&timed(node), &ask);
    }
    until("every timer ran", || (1..=3).all(|node| fired(node) > 0));
    for node in 1..=3 {
        assert_eq!(w.holder_of(&timed(node)), Some(node), "actor moved");
        assert!(loads(&timed(node)) >= 2, "{} never unloaded", timed(node));
        assert_eq!(fired(node), 1, "timer {node}");
    }
    let delivered: u64 = (1..=3)
        .map(|node| {
            w.node(node)
                .runtime()
                .messaging_counts()
                .unwrap()
                .wakes_delivered
        })
        .sum();
    assert!(delivered > 0, "no wake reached Execution");
}

/// The scan's lookup can still name a node just killed, so the first wake meets nothing. A later scan
/// finds its lease run out, and has another node take the actor over.
#[test]
fn a_timer_runs_on_another_node_when_its_owner_has_been_killed() {
    let mut w = World::new("wake-killed");
    quick_timers(&mut w.execution);
    w.nodes(3, false);
    let ask = Ask::SetTimer {
        after_ms: 1_000,
        id: 1,
    };
    w.node(2).must(&timed(2), &ask);
    w.node(2).kill();
    until("the timer ran", || fired(1) > 0);
    let holder = w.holder_of(&timed(2));
    assert!(holder == Some(1) || holder == Some(3), "{holder:?}");
}

const THE_TEST: &str = "a_scan_in_one_process_runs_a_timer_in_another";
/// A test binary takes any other word as a name to match, so this reaches it. It says to run as this
/// node, with what it needs in this folder, so that each node has a process of its own.
const AS_NODE: &str = "as-node=";
const BUCKET_FILE: &str = "bucket";
const FIRED_FILE: &str = "fired";
const STOP_FILE: &str = "stop";

/// One node in this process: it sets a timer on an actor of its own, and runs until told to stop.
fn run_as_a_node(node: u64, dir: &Path) {
    THIS_PROCESS.set((node, dir.to_owned())).unwrap();
    let bucket_at = fs::read_to_string(dir.join(BUCKET_FILE)).unwrap();
    let tls = Tls {
        authority: fs::read(dir.join("authority.pem")).unwrap(),
        certificate: fs::read(dir.join(format!("{node}.pem"))).unwrap(),
        key: fs::read(dir.join(format!("{node}.key"))).unwrap(),
    };
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let mut execution = Config::default();
    quick_timers(&mut execution);
    let options = Options {
        process: Process { node, boot: 1 },
        address: listener.local_addr().unwrap().to_string(),
        root: dir
            .join(format!("node-{node}"))
            .to_str()
            .unwrap()
            .to_owned(),
        execution,
        storage: temperd_storage::Config::default(),
        threads: Threads::default(),
        record: false,
        shared: Arc::new(()),
    };
    let mut runtime = Runtime::<Worker>::start_with_messaging(
        options,
        client(&bucket_at),
        MessagingOptions::new(listener, tls),
    )
    .unwrap();
    let events = runtime.take_events().unwrap();
    let ask = Ask::SetTimer {
        after_ms: 4_000,
        id: node,
    };
    runtime.call(send_with_budget(
        1,
        timed(node),
        serde_json::to_vec(&ask).unwrap(),
        None,
        ANSWER.as_millis() as u64 / 2,
    ));
    while !dir.join(STOP_FILE).exists() {
        if let Ok(Event::Finished { call: 1, result }) =
            events.recv_timeout(Duration::from_millis(100))
        {
            result.unwrap();
        }
    }
    runtime.stop();
}

/// Kills what is left of the nodes, whichever way the test ends.
struct Nodes(Vec<Child>);
impl Drop for Nodes {
    fn drop(&mut self) {
        for child in &mut self.0 {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// Three operating-system processes with nothing in common but the bucket and the wire. Each sets a
/// timer on an actor it owns, and only one of them scans.
#[test]
fn a_scan_in_one_process_runs_a_timer_in_another() {
    let told = env::args().find_map(|word| word.strip_prefix(AS_NODE).map(str::to_owned));
    if let Some((node, dir)) = told.as_deref().and_then(|told| told.split_once('=')) {
        run_as_a_node(node.parse().unwrap(), Path::new(dir));
        return;
    }
    let dir = env::temp_dir().join(format!(
        "temperd-processes-{}",
        time::monotonic().as_nanos()
    ));
    fs::create_dir_all(&dir).unwrap();
    let bucket = Bucket::new();
    let authority = Authority::new();
    fs::write(dir.join(BUCKET_FILE), &bucket.endpoint).unwrap();
    let mut nodes = Nodes(vec![]);
    for node in 1..=3_u64 {
        let tls = authority.node();
        fs::write(dir.join("authority.pem"), &tls.authority).unwrap();
        fs::write(dir.join(format!("{node}.pem")), &tls.certificate).unwrap();
        fs::write(dir.join(format!("{node}.key")), &tls.key).unwrap();
        nodes.0.push(
            Command::new(env::current_exe().unwrap())
                .args(["--exact", THE_TEST, "--test-threads=1", "--nocapture"])
                .arg(format!("{AS_NODE}{node}={}", dir.display()))
                .stdout(Stdio::null())
                .spawn()
                .unwrap(),
        );
    }
    let ran = || {
        let lines = fs::read_to_string(dir.join(FIRED_FILE)).unwrap_or_default();
        lines
            .lines()
            .map(str::to_owned)
            .collect::<BTreeSet<String>>()
    };
    until("a timer ran in each process", || ran().len() >= 3);
    let expected: BTreeSet<String> = (1..=3)
        .map(|node| format!("{} {node}", timed(node)))
        .collect();
    assert_eq!(ran(), expected, "each timer runs on the node owning it");
    fs::write(dir.join(STOP_FILE), b"stop").unwrap();
    for child in &mut nodes.0 {
        assert!(child.wait().unwrap().success());
    }
    let _ = fs::remove_dir_all(&dir);
}

/// A node's way to the bucket goes through a proxy a test can stall, and its peers' does not. Its lease
/// runs out with every gRPC connection healthy, and it stops with its process up. A wake on the route to
/// it has to hear that, or every later scan takes the same route and the timer never runs.
#[test]
fn a_stopped_owner_still_up_refuses_a_wake_and_another_node_runs_its_timer() {
    let mut w = World::new("stopped-owner");
    quick_timers(&mut w.execution);
    let bucket_address = w.bucket.endpoint.trim_start_matches("http://");
    let to_the_bucket = Proxy::start(w.proxies.handle(), bucket_address.parse().unwrap());
    for node in [1, 3] {
        let tls = w.authority.node();
        w.start(node, tls, false);
    }
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let options = Options {
        process: Process { node: 2, boot: 1 },
        address: address.clone(),
        root: w.dir.join("node-2").to_str().unwrap().to_owned(),
        execution: w.execution,
        storage: temperd_storage::Config::default(),
        threads: Threads::default(),
        record: false,
        shared: Arc::new(()),
    };
    let mut runtime = Runtime::start_with_messaging(
        options,
        client(&format!("http://{}", to_the_bucket.address)),
        MessagingOptions::new(listener, w.authority.node()),
    )
    .unwrap();
    let events = runtime.take_events().unwrap();
    w.nodes.insert(
        2,
        Node {
            runtime: Some(runtime),
            events,
            ended: BTreeMap::new(),
            next_call: 1 << 40,
            proxy: None,
            address,
        },
    );
    for node in 1..=3 {
        w.node(node).must(&format!("here/{node}"), &Ask::Table);
    }
    let actor = timed(2);
    // It comes due once the lease has run out and the node has stopped.
    let id = 7;
    let ask = Ask::SetTimer {
        after_ms: LEASE_MS + 15_000,
        id,
    };
    w.node(2).must(&actor, &ask);
    // Whichever of the others scans has a route to it.
    w.node(1).must(&actor, &Ask::Table);
    w.node(3).must(&actor, &Ask::Table);
    assert_eq!(w.holder_of(&actor), Some(2));
    // The bucket goes away from node 2 alone, and comes back once it has stopped. It stays stopped.
    to_the_bucket.stall_up(true);
    to_the_bucket.stall_down(true);
    to_the_bucket.cut();
    let began = time::monotonic();
    loop {
        assert!(
            time::monotonic() - began < Duration::from_millis(LEASE_MS + 30_000),
            "node 2 never stopped"
        );
        let heard = w.node(2).events.recv_timeout(Duration::from_millis(100));
        if matches!(heard, Ok(Event::Stopped(_))) {
            break;
        }
    }
    to_the_bucket.stall_up(false);
    to_the_bucket.stall_down(false);
    until("the timer ran, with its owner stopped and up", || {
        fired(id) > 0
    });
    assert_ne!(w.holder_of(&actor), Some(2));
    let refused: u64 = [1, 3]
        .iter()
        .map(|n| w.node(*n).runtime().messaging_counts().unwrap().wakes_ended)
        .sum();
    assert!(refused > 0, "no wake went to the stopped owner");
}
