//! A real node's start: what its program gives its actors' code, whether their start hook runs, how
//! whoever runs the node hears of it, and whether a request then reaches a handler. On real threads,
//! real files and a loopback bucket, over real gRPC with mutual TLS on loopback.
//!
//! The simulator runs its own executor over `Router`, so it can say nothing of what `Runtime` does with
//! any of these. This does.
mod common;

use common::Authority;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;
use temper_sdk::determinism::time;
use temperd_execution::actor::{Actor, Ctx};
use temperd_execution::{Config, Message, Outcome, RefuseReason};
use temperd_loopback::{Store, client};
use temperd_messaging::retry::send_with_budget;
use temperd_ownership::Process;
use temperd_runtime::{Event, MessagingOptions, Options, Runtime, Threads, spawn};
use tokio::sync::oneshot;

const ANSWER: Duration = Duration::from_secs(60);

// ---- The actor ----

/// What a node's program starts its actors' code with. A default one says nothing, so a node that
/// dropped it can't pass for one that kept it.
#[derive(Debug, Default)]
struct Served {
    word: String,
}

/// Start hooks run, by actor, on any node of this process, with the word each was given.
static HOOKS: Mutex<BTreeMap<String, Vec<String>>> = Mutex::new(BTreeMap::new());

#[derive(Debug)]
struct Greeter {
    word: String,
}
impl Actor for Greeter {
    type Given = Served;
    async fn activate(given: &Served, ctx: &mut Ctx) -> Result<Self, String> {
        ctx.get(b"hook")?;
        let actor = ctx.actor().to_owned();
        HOOKS
            .lock()
            .unwrap()
            .entry(actor.clone())
            .or_default()
            .push(given.word.clone());
        if actor.starts_with("fails-at-start/") {
            return Err("this hook fails".into());
        }
        Ok(Self {
            word: given.word.clone(),
        })
    }
    fn said_at_start(&self) -> Vec<u8> {
        self.word.as_bytes().to_vec()
    }
    async fn handle(
        &mut self,
        _: &Served,
        message: Vec<u8>,
        ctx: &mut Ctx,
    ) -> Result<Vec<u8>, String> {
        let Ask::Note { row } = serde_json::from_slice(&message).map_err(|e| e.to_string())?;
        ctx.put(format!("noted/{row}").as_bytes(), b"1")?;
        Ok(self.word.as_bytes().to_vec())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
enum Ask {
    /// Write a row, so the reply passes a commit and its check, and say what this activation was given.
    Note { row: u64 },
}

fn note(row: u64) -> Vec<u8> {
    serde_json::to_vec(&Ask::Note { row }).unwrap()
}

// ---- The world ----

/// A loopback bucket on its own thread, which outlives the nodes that talk to it.
struct Bucket {
    endpoint: String,
    stop: Option<oneshot::Sender<()>>,
    server: Option<JoinHandle<()>>,
}
impl Bucket {
    fn new() -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        let (stop, stopped) = oneshot::channel();
        let store = Store::holding();
        let server = spawn::thread("loopback".into(), move || {
            store.serve_blocking(listener, stopped);
        })
        .unwrap();
        Self {
            endpoint,
            stop: Some(stop),
            server: Some(server),
        }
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

/// How one actor's start ended, as a node said it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct StartEnded {
    actor: String,
    ended: Result<Vec<u8>, String>,
}

struct Node {
    runtime: Option<Runtime<Greeter>>,
    events: Receiver<Event>,
    /// A message's reply or refusal, on a node with no Messaging.
    answers: BTreeMap<u64, Result<Outcome, RefuseReason>>,
    /// A call's end, on a node with Messaging.
    finished: BTreeMap<u64, Result<Vec<u8>, String>>,
    starts: Vec<StartEnded>,
    next_call: u64,
}
impl Node {
    fn of(mut runtime: Runtime<Greeter>) -> Self {
        let events = runtime.take_events().unwrap();
        Self {
            runtime: Some(runtime),
            events,
            answers: BTreeMap::new(),
            finished: BTreeMap::new(),
            starts: vec![],
            next_call: 1 << 40,
        }
    }
    fn runtime(&self) -> &Runtime<Greeter> {
        self.runtime.as_ref().expect("this node has been killed")
    }
    fn take_event(&mut self, event: Event) {
        match event {
            Event::Reply { message, outcome } => {
                self.answers.insert(message, Ok(outcome));
            }
            Event::Refuse { message, reason } => {
                self.answers.insert(message, Err(reason));
            }
            Event::Finished { call, result } => {
                self.finished
                    .insert(call, result.map_err(|e| format!("{e:?}")));
            }
            Event::LeaseReady => {}
            Event::StartEnded { actor, ended, .. } => self.starts.push(StartEnded {
                actor,
                ended: ended.map_err(String::from),
            }),
            Event::StoreFailed { actor, reason, .. } => {
                panic!("the store gave up on {actor}: {reason}")
            }
            Event::Stopped(reason) => panic!("the node stopped: {reason}"),
            Event::HandedOff(_)
            | Event::Unloaded { .. }
            | Event::Deliver { .. }
            | Event::DeliveryEnded { .. }
            | Event::Confirmed { .. }
            | Event::Woke { .. } => {}
        }
    }
    fn pump(&mut self, how_long: Duration) {
        if let Ok(event) = self.events.recv_timeout(how_long) {
            self.take_event(event);
        }
        while let Ok(event) = self.events.try_recv() {
            self.take_event(event);
        }
    }
    /// Send straight to Execution, as a node with no Messaging takes it, again while it is refused.
    fn ask(&mut self, actor: &str, body: &[u8]) -> Result<Vec<u8>, String> {
        let deadline = time::monotonic() + ANSWER;
        loop {
            self.next_call += 1;
            let id = self.next_call;
            self.runtime().send(Message {
                id,
                actor: actor.to_owned(),
                body: body.to_vec(),
                limit_ms: None,
                may_wait_for_room: true,
                known_owner: None,
                live: false,
            });
            let refused = loop {
                match self.answers.remove(&id) {
                    Some(Ok(Outcome::Ok(reply))) => return Ok(reply),
                    Some(Ok(other)) => return Err(format!("{other:?}")),
                    Some(Err(reason)) => break reason,
                    None => {
                        assert!(
                            time::monotonic() < deadline,
                            "{actor}: message {id} has no end"
                        );
                        self.pump(Duration::from_millis(50));
                    }
                }
            };
            assert!(
                time::monotonic() < deadline,
                "{actor} kept refusing: {refused:?}"
            );
            if refused == RefuseReason::LoadFailed {
                return Err(format!("{refused:?}"));
            }
            self.pump(Duration::from_millis(50));
        }
    }
    /// A call through Messaging, wherever the actor is, with a budget for what can clear up.
    fn call(&mut self, actor: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
        self.next_call += 1;
        let call = self.next_call;
        self.runtime().call(send_with_budget(
            call,
            actor,
            body,
            None,
            ANSWER.as_millis() as u64 / 2,
            false,
        ));
        let deadline = time::monotonic() + ANSWER;
        loop {
            if let Some(result) = self.finished.remove(&call) {
                return result;
            }
            assert!(
                time::monotonic() < deadline,
                "{actor}: call {call} has no end"
            );
            self.pump(Duration::from_millis(50));
        }
    }
    /// How this actor's starts ended on this node, as told so far.
    fn starts_of(&self, actor: &str) -> Vec<Result<Vec<u8>, String>> {
        self.starts
            .iter()
            .filter(|start| start.actor == actor)
            .map(|start| start.ended.clone())
            .collect()
    }
    /// Wait for this actor's start to be told here. A reply can pass the news of it.
    fn wait_for_start(&mut self, actor: &str) {
        let deadline = time::monotonic() + ANSWER;
        while self.starts_of(actor).is_empty() {
            assert!(
                time::monotonic() < deadline,
                "no node told of {actor}'s start"
            );
            self.pump(Duration::from_millis(50));
        }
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
    nodes: BTreeMap<u64, Node>,
}
impl World {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "temperd-start-{}-{name}",
            time::monotonic().as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        HOOKS.lock().unwrap().clear();
        Self {
            bucket: Bucket::new(),
            dir,
            nodes: BTreeMap::new(),
        }
    }
    fn options(&self, node: u64, address: String, execution: Config) -> Options {
        Options {
            process: Process { node, boot: 1 },
            address,
            root: self
                .dir
                .join(format!("node-{node}"))
                .to_str()
                .unwrap()
                .to_owned(),
            execution,
            storage: temperd_storage::Config::default(),
            threads: Threads::default(),
            record: false,
            shared: Arc::new(()),
        }
    }
    fn node(&mut self, node: u64) -> &mut Node {
        self.nodes.get_mut(&node).unwrap()
    }
    /// Nodes over real gRPC, each given a word of its own, and each with its lease.
    fn three_nodes(&mut self, execution: Config) {
        let authority = Authority::new();
        for node in 1..=3 {
            let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
            let address = listener.local_addr().unwrap().to_string();
            let runtime = Runtime::start_with_given_and_messaging(
                self.options(node, address, execution),
                client(&self.bucket.endpoint),
                given_to(node),
                MessagingOptions::new(listener, authority.node()),
            )
            .unwrap();
            self.nodes.insert(node, Node::of(runtime));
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

fn word_of(node: u64) -> String {
    format!("given to node {node}")
}
fn given_to(node: u64) -> Arc<Served> {
    Arc::new(Served {
        word: word_of(node),
    })
}
fn hooks_of(actor: &str) -> Vec<String> {
    HOOKS
        .lock()
        .unwrap()
        .get(actor)
        .cloned()
        .unwrap_or_default()
}

// ---- The checks ----

fn one_node_on_start_with(name: &str, execution: Config) {
    let mut w = World::new(name);
    let options = w.options(1, "node-1".to_owned(), execution);
    let runtime = Runtime::start_with(options, client(&w.bucket.endpoint), given_to(1)).unwrap();
    w.nodes.insert(1, Node::of(runtime));

    let word = word_of(1).into_bytes();
    assert_eq!(w.node(1).ask("a", &note(1)), Ok(word.clone()), "a request");
    w.node(1).wait_for_start("a");
    assert_eq!(w.node(1).starts_of("a"), vec![Ok(word.clone())]);
    assert_eq!(hooks_of("a"), vec![word_of(1)], "its hook ran once");

    // A start that fails is told, and refuses what asked for it.
    let refused = w.node(1).ask("fails-at-start/a", &note(2));
    assert_eq!(refused, Err("LoadFailed".to_owned()));
    w.node(1).wait_for_start("fails-at-start/a");
    assert_eq!(
        w.node(1).starts_of("fails-at-start/a"),
        vec![Err("this hook fails".to_owned())]
    );

    // A loaded actor runs what comes next with no new start.
    assert_eq!(w.node(1).ask("a", &note(3)), Ok(word));
    assert_eq!(hooks_of("a").len(), 1, "its hook ran once");
}

fn three_nodes_over_grpc(name: &str, execution: Config) {
    let mut w = World::new(name);
    w.three_nodes(execution);

    // Each actor starts on the node a message for it first reaches, with what that node was given.
    for node in 1..=3 {
        let actor = format!("on/{node}");
        let word = word_of(node).into_bytes();
        assert_eq!(w.node(node).call(&actor, note(node)), Ok(word.clone()));
        w.node(node).wait_for_start(&actor);
        assert_eq!(w.node(node).starts_of(&actor), vec![Ok(word)]);
        assert_eq!(hooks_of(&actor), vec![word_of(node)], "its hook ran once");
    }
    // Every node reaches every actor's handler, over a connection where it is another's.
    for from in 1..=3 {
        for to in 1..=3 {
            let actor = format!("on/{to}");
            let row = from * 100 + to;
            let reply = w.node(from).call(&actor, note(row));
            assert_eq!(reply, Ok(word_of(to).into_bytes()), "{from} asks {actor}");
            assert_eq!(hooks_of(&actor).len(), 1, "no second start of {actor}");
        }
    }
    let counts = w.node(1).runtime().messaging_counts().unwrap();
    assert!(counts.lookup_reads > 0, "node 1 looked for another's actor");

    // A start that fails is told by the node it failed on, and ends what asked for it.
    let ended = w.node(2).call("fails-at-start/b", note(1));
    assert!(ended.is_err(), "{ended:?}");
    w.node(2).wait_for_start("fails-at-start/b");
    assert_eq!(
        w.node(2).starts_of("fails-at-start/b"),
        vec![Err("this hook fails".to_owned())]
    );

    // A node goes. Its actor starts again on one that's left, with what that one was given.
    w.node(3).kill();
    w.node(1).pump(Duration::from_secs(1));
    let reply = w.node(1).call("on/3", note(1_000));
    let word = reply.unwrap_or_else(|why| panic!("on/3 after its node went: {why}"));
    let hooks = hooks_of("on/3");
    assert_eq!(hooks.len(), 2, "{hooks:?}");
    assert_eq!(hooks[0], word_of(3));
    assert_eq!(hooks[1].as_bytes(), word.as_slice());
    assert!(
        hooks[1] == word_of(1) || hooks[1] == word_of(2),
        "{hooks:?}"
    );
}

#[test]
fn one_node_on_start_with_runs_its_hook_and_serves() {
    one_node_on_start_with("one", Config::default());
}

/// As a program's node runs it: no hook until the first snapshot is stored and rechecked.
#[test]
fn one_node_on_start_with_after_its_first_snapshot_runs_its_hook_and_serves() {
    one_node_on_start_with(
        "one-after",
        Config {
            start_after_snapshot: true,
            ..Config::default()
        },
    );
}

#[test]
fn three_nodes_over_grpc_run_each_hook_with_their_given_and_serve() {
    three_nodes_over_grpc("three", Config::default());
}

#[test]
fn three_nodes_over_grpc_after_a_first_snapshot_run_each_hook_with_their_given_and_serve() {
    three_nodes_over_grpc(
        "three-after",
        Config {
            start_after_snapshot: true,
            ..Config::default()
        },
    );
}

/// With what the actor machine's seam asks of a node turned on, as a scenario can.
#[test]
fn one_node_on_start_with_and_the_seam_runs_its_hook_and_serves() {
    one_node_on_start_with(
        "one-seam",
        Config {
            seam: true,
            ..Config::default()
        },
    );
}

#[test]
fn three_nodes_over_grpc_with_the_seam_run_each_hook_with_their_given_and_serve() {
    three_nodes_over_grpc(
        "three-seam",
        Config {
            seam: true,
            ..Config::default()
        },
    );
}
