//! The production executor for `temperd-execution`.
//!
//! The engine decides and this carries it out with real threads, real files and a real
//! store client. Each group of threads isolates one kind of failure:
//!
//! | Group | Runs | Failure it isolates |
//! | --- | --- | --- |
//! | Core thread | `Engine::step`, one call at a time | Nothing here blocks, so renewals and checks leave on time |
//! | Control runtime | Lease, owner record and check requests | Neither a handler holding a thread nor a large file can delay a renewal |
//! | File runtime | Uploads, downloads and listings of actors' files | A slow transfer holds a thread of this pool, and a retry may run beside the attempt it gave up on |
//! | Handler pool | Handler and activation futures | A blocked handler holds one thread of this pool |
//! | Commit lane | Commit and rollback | Commits keep moving during a burst of restores |
//! | Restore lane | Install, capture, checkpoint, compaction | A long restore holds one thread here |
//! | Net runtime | gRPC calls to and from other nodes, on a node with Messaging | A peer that has stopped reading holds a call here, and nothing else |
//!
//! Results come back on one channel to the core thread, so the engine sees them one at a
//! time, as it does in the simulator. A cancel aborts the task, which drops the future at
//! its next await.
//!
//! See `docs/execution.md`, and `docs/messaging.md` for the transport.
pub mod net;
pub mod node;
pub mod old_epochs;
pub mod said;
pub mod spawn;
pub mod store_choice;
mod take_up;

use std::collections::BTreeMap;
use std::io;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;
use temperd_execution::actor::{Actor, Ctx, NodeBoard, Shared};
use temperd_execution::core::View;
use temperd_execution::engine::{Done, Engine, Input, Output, Work};
use temperd_execution::run::{self, Panicked};
use temperd_execution::{
    Config, Failure, Message, MessageId, Outcome, Outgoing, RefuseReason, RunResult, TimerReport,
};
use temperd_messaging::core::Counts;
use temperd_messaging::router::{Input as Routed, Output as RouterOutput, Router};
use temperd_messaging::{NeverRan, SendError};
use temperd_ownership::store::{ObjectStore, Operation, Response};
use temperd_ownership::{Activation, Now, Process};
use temperd_storage::db::{LocalDisk, Pages};
use temperd_storage::local::{LocalActors, Slot};
use temperd_storage::node::{IoId, Notice};
use tokio::runtime::{Builder, Handle, Runtime as Tokio};
use tokio::task::AbortHandle;

pub use net::{MessagingOptions, PeerTransport, TLS_NAME, Tls};
pub use temperd_storage::Vacuum;

/// Optional runtime behavior, separate from the original settings literals.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RuntimeFeatures {
    pub peer_transport: PeerTransport,
    pub vacuum: Vacuum,
}

/// The core thread keeps the time of its longest step here.
pub type LongestStep = Arc<AtomicU64>;

/// How long the core thread waits when no timer is due.
const IDLE_WAKEUP_MS: u64 = 1_000;
/// How often the core thread looks for a due timer while results keep coming.
const BUSY_TIMER_LOOK_MS: u64 = 50;
/// How many messages may wait for the core thread. Every result queues behind them, including
/// the lease's, so a flood past this fails at once and the lease stays on time.
const QUEUED_MESSAGE_LIMIT: u64 = 10_000;

/// How many threads each group has.
#[derive(Clone, Copy, Debug)]
pub struct Threads {
    pub control: usize,
    pub files: usize,
    pub handlers: usize,
    pub commit: usize,
    /// Dedicated lane for `Work::Capture` (WAL frame copy on every write commit's critical path before upload and
    /// `bucket.confirm`). Matches `commit` (4 threads) so captures keep pace with commits without multiplying disk
    /// contention, while staying isolated from multi-second `restore` lane work (`Install`, `Reuse`, `Checkpoint`,
    /// `Compact`, `CloseDb`) so slow restores/checkpoints cannot head-of-line block live commit confirmations.
    pub capture: usize,
    pub restore: usize,
}
impl Default for Threads {
    fn default() -> Self {
        Self {
            control: 2,
            files: 4,
            handlers: 16,
            commit: 4,
            capture: 4,
            restore: 4,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Options {
    pub process: Process,
    pub address: String,
    /// The directory that holds each actor's files.
    pub root: String,
    pub execution: Config,
    pub storage: temperd_storage::Config,
    pub threads: Threads,
    /// Keep every input and output of the engine.
    pub record: bool,
    /// What every handler and activation hook on this node reaches through its context.
    pub shared: Shared,
}

/// What the node tells whoever runs it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Reply {
        message: MessageId,
        outcome: Outcome,
    },
    Refuse {
        message: MessageId,
        reason: RefuseReason,
    },
    Deliver {
        from: String,
        message: Outgoing,
    },
    /// This node holds its lease, for the first time since it started, and takes messages.
    LeaseReady,
    /// This node stopped, and holds nothing now.
    Stopped(String),
    /// A planned handoff of this actor finished.
    HandedOff(String),
    /// This node closed this actor's activation under this epoch, so it holds it no more.
    Unloaded {
        actor: String,
        epoch: u64,
    },
    /// This actor's activation hook ended, with what its instance says of its start or why there
    /// is no instance.
    StartEnded {
        actor: String,
        epoch: u64,
        ended: Result<Vec<u8>, Failure>,
    },
    /// Storage gave up on this actor here, under this epoch, for this reason.
    StoreFailed {
        actor: String,
        epoch: u64,
        reason: Failure,
    },
    /// A commit of this actor, which this node holds under this epoch, passed its ownership check with its files in
    /// the store. Told only with `Config::seam` or `Config::tell_commits`.
    Confirmed {
        actor: String,
        epoch: u64,
        /// What the run behind it noted (`Actor::told`).
        notes: Vec<Vec<u8>>,
        /// Where its time went, for telemetry.
        times: temperd_execution::core::CommitTimes,
        /// Its database's pages and cap after its last commit here, for telemetry.
        pages: Option<Pages>,
    },
    /// This actor's activation here, under this epoch, is ready to run, and its wake went so, for telemetry.
    Woke {
        actor: String,
        epoch: u64,
        times: temperd_execution::core::WakeTimes,
    },
    /// A call this node's code made through Messaging has ended.
    Finished {
        call: u64,
        result: Result<Vec<u8>, SendError>,
    },
    /// A handler's message has ended. Nobody waits for it, so an error here is the only trace it
    /// leaves besides the core's count, and whoever runs the node logs it. `kept` is what
    /// `Outgoing::kept` held, for whoever turns the ending into an answer.
    DeliveryEnded {
        from: String,
        message: MessageId,
        kept: Option<Vec<u8>>,
        result: Result<Vec<u8>, SendError>,
    },
}

/// How the wakes this node's scans sent have ended. Nobody waits for a wake, so this is the only
/// trace of them on a node with Messaging.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WakeCounts {
    /// It reached its actor, loaded or claimed.
    pub taken: u64,
    /// It was past the limit on waiting sends to a peer.
    pub too_many_waiting: u64,
    /// Any other ending. The next scan sends it again.
    pub dropped: u64,
}

/// One call of `Engine::step`, for a replay.
#[derive(Clone, Debug)]
pub struct Recorded {
    pub now: Now,
    pub input: Input,
    pub outputs: Vec<Output>,
}

enum Msg<A> {
    Input(Input),
    /// A call through Messaging.
    Call(Routed),
    Net(net::Report),
    Done {
        done: Done,
        /// The instance that goes with this result, if the engine still wants it.
        instance: Option<(String, A)>,
    },
    /// What the engine says of each actor now, for whoever runs the node.
    Look(Sender<BTreeMap<String, View>>),
    /// What the engine says of one actor now, if it holds it, for whoever runs the node.
    LookAt(String, Sender<Option<View>>),
    /// One request of the store for whoever runs the node, through what its own requests go through.
    OfStore(Operation, Sender<Response>),
    Stop,
}
impl<A> std::fmt::Debug for Msg<A> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Input(input) => write!(f, "Input({input:?})"),
            Self::Call(input) => write!(f, "Call({input:?})"),
            Self::Net(report) => write!(f, "Net({report:?})"),
            Self::Done { done, .. } => write!(f, "Done({done:?})"),
            Self::Look(_) => write!(f, "Look"),
            Self::LookAt(actor, _) => write!(f, "LookAt({actor})"),
            Self::OfStore(operation, _) => write!(f, "OfStore({operation:?})"),
            Self::Stop => write!(f, "Stop"),
        }
    }
}

/// A fixed set of threads that take blocking work in the order it comes.
#[derive(Debug)]
struct Lane {
    work: Sender<Job>,
}
type Job = Box<dyn FnOnce() + Send>;
impl Lane {
    fn new(name: &str, threads: usize) -> io::Result<Self> {
        let (work, jobs) = mpsc::channel::<Job>();
        let jobs = Arc::new(Mutex::new(jobs));
        for i in 0..threads.max(1) {
            let jobs = jobs.clone();
            spawn::thread(format!("{name}-{i}"), move || {
                loop {
                    let job = match jobs.lock() {
                        Ok(jobs) => jobs.recv(),
                        Err(_) => return,
                    };
                    match job {
                        Ok(job) => job(),
                        Err(_) => return,
                    }
                }
            })?;
        }
        Ok(Self { work })
    }
    fn run(&self, job: impl FnOnce() + Send + 'static) {
        // Every worker has stopped only when the node is going away.
        let _ = self.work.send(Box::new(job));
    }
}

/// A running node. Dropping it stops the threads.
#[derive(Debug)]
pub struct Runtime<A: Actor> {
    to_core: Sender<Msg<A>>,
    to_owner: Sender<Event>,
    queued: Arc<AtomicU64>,
    events: Option<Receiver<Event>>,
    core: Option<JoinHandle<()>>,
    recording: Arc<Mutex<Vec<Recorded>>>,
    longest_step: LongestStep,
    counts: Arc<Mutex<Option<Counts>>>,
    wakes: Arc<Mutex<WakeCounts>>,
    /// What this life of the node keeps for its actors' code.
    board: Arc<NodeBoard>,
    /// The pool the control plane's store calls run on. One store client is one connection pool, and
    /// a connection is driven by the runtime that opened it, so every call through the node's client
    /// runs on a pool of its own that lives as long as the node.
    control: Handle,
}

/// What the core thread runs: the engine alone, or the engine under Messaging.
enum Brain {
    Engine(Box<Engine>),
    Router(Box<Router>),
}
impl Brain {
    fn engine(&self) -> &Engine {
        match self {
            Self::Engine(engine) => engine,
            Self::Router(router) => router.engine(),
        }
    }
    fn next_wakeup_ms(&self, now: Now) -> Option<u64> {
        match self {
            Self::Engine(engine) => engine.next_wakeup_ms(now),
            Self::Router(router) => router.next_wakeup_ms(now),
        }
    }
}

impl<A: Actor<Given = ()>> Runtime<A> {
    /// A node on `store`, which holds all durable state, of an actor that starts with nothing. Any
    /// [`ObjectStore`] does, an `Arc<dyn ObjectStore>` among them. An actor that is given something
    /// says what with `start_with`, so that no node starts it on a default by leaving it out.
    pub fn start<S: ObjectStore + 'static>(options: Options, store: S) -> io::Result<Self> {
        Self::start_with(options, store, Arc::default())
    }
    /// A node that takes part in Messaging, of an actor that starts with nothing. Its code sends with
    /// `call`, wherever the actor is. It records nothing, because `Recorded` is a run of the engine
    /// alone.
    pub fn start_with_messaging<S: ObjectStore + 'static>(
        options: Options,
        store: S,
        messaging: MessagingOptions,
    ) -> io::Result<Self> {
        Self::start_with_given_and_messaging(options, store, Arc::default(), messaging)
    }
}

impl<A: Actor> Runtime<A> {
    /// A node on `store` whose actors' code starts with this, for every activation of it here.
    pub fn start_with<S: ObjectStore + 'static>(
        options: Options,
        store: S,
        given: Arc<A::Given>,
    ) -> io::Result<Self> {
        let engine = Engine::new(
            options.process,
            options.address.clone(),
            options.execution,
            options.storage,
        );
        Self::run(
            &options,
            Arc::new(store),
            Brain::Engine(Box::new(engine)),
            None,
            given,
            RuntimeFeatures::default(),
        )
    }
    /// A node on `store` that takes part in Messaging, whose actors' code starts with this, for every
    /// activation of it here. Its code sends with `call`, wherever the actor is. It records nothing,
    /// because `Recorded` is a run of the engine alone.
    pub fn start_with_given_and_messaging<S: ObjectStore + 'static>(
        options: Options,
        store: S,
        given: Arc<A::Given>,
        messaging: MessagingOptions,
    ) -> io::Result<Self> {
        Self::start_configured(options, store, given, messaging, RuntimeFeatures::default())
    }

    /// Start a messaging node with explicit peer transport and disk options.
    pub fn start_configured<S: ObjectStore + 'static>(
        options: Options,
        store: S,
        given: Arc<A::Given>,
        messaging: MessagingOptions,
        features: RuntimeFeatures,
    ) -> io::Result<Self> {
        let mut router = Router::new(
            options.process,
            options.address.clone(),
            messaging.config,
            options.execution,
            options.storage,
        );
        if let Some(release) = A::release(&options.shared) {
            router.set_release(release);
        }
        Self::run(
            &options,
            Arc::new(store),
            Brain::Router(Box::new(router)),
            Some(messaging),
            given,
            features,
        )
    }
    fn run(
        options: &Options,
        store: Arc<dyn ObjectStore>,
        brain: Brain,
        messaging: Option<MessagingOptions>,
        given: Arc<A::Given>,
        features: RuntimeFeatures,
    ) -> io::Result<Self> {
        let (to_core, from_all) = mpsc::channel();
        let (to_owner, events) = mpsc::channel();
        let recording = Arc::new(Mutex::new(vec![]));
        let queued = Arc::new(AtomicU64::new(0));
        let transport = match messaging {
            Some(messaging) => {
                let to_core = to_core.clone();
                let report: net::Reporter = Arc::new(move |report| {
                    let _ = to_core.send(Msg::<A>::Net(report));
                });
                Some(net::Transport::start(
                    options.process.node,
                    messaging,
                    features.peer_transport,
                    report,
                    queued.clone(),
                    QUEUED_MESSAGE_LIMIT,
                )?)
            }
            None => None,
        };
        let wakes = Arc::new(Mutex::new(WakeCounts::default()));
        let board: Arc<NodeBoard> = Arc::default();
        let executor = Executor::<A>::new(
            options,
            store,
            to_core.clone(),
            to_owner.clone(),
            transport,
            (given, board.clone(), features.vacuum),
            wakes.clone(),
        )?;
        let control = executor.control();
        let taken = queued.clone();
        let record = options.record.then(|| recording.clone());
        let longest_step = LongestStep::default();
        let longest = longest_step.clone();
        let counts = Arc::new(Mutex::new(None));
        let published = counts.clone();
        let core = spawn::thread(
            format!("temperd-core-{}", options.process.node),
            move || {
                core_thread(
                    brain,
                    executor,
                    &from_all,
                    record.as_ref(),
                    &longest,
                    &taken,
                    &published,
                );
            },
        )?;
        Ok(Self {
            to_core,
            to_owner,
            queued,
            events: Some(events),
            core: Some(core),
            recording,
            longest_step,
            counts,
            wakes,
            board,
            control,
        })
    }
    /// What this life of the node keeps for its actors' code, which whoever runs it reads and writes too.
    #[must_use]
    pub fn board(&self) -> Arc<NodeBoard> {
        self.board.clone()
    }
    /// Load this actor with no message, as a timer's wake does.
    pub fn load(&self, actor: String) {
        let _ = self.to_core.send(Msg::Input(Input::Load { actor }));
    }
    /// Keep this loaded actor loaded however long it is idle, or stop doing so, its idle time starting now: the engine's
    /// own `Input::Pin` and `Input::Unpin`.
    pub fn keep_loaded(&self, actor: String, keep: bool) {
        let input = if keep {
            Input::Pin { actor }
        } else {
            Input::Unpin { actor }
        };
        let _ = self.to_core.send(Msg::Input(input));
    }
    /// A channel that will be told what the engine says of each actor now. A stopped node drops it.
    pub fn look(&self) -> Receiver<BTreeMap<String, View>> {
        let (told, hears) = mpsc::channel();
        let _ = self.to_core.send(Msg::Look(told));
        hears
    }
    /// A channel that will be told what the engine says of this one actor now. A stopped node drops it.
    pub fn look_at(&self, actor: &str) -> Receiver<Option<View>> {
        let (told, hears) = mpsc::channel();
        let _ = self.to_core.send(Msg::LookAt(actor.to_owned(), told));
        hears
    }
    /// A channel that will be told what the store says to this. A stopped node drops it.
    pub fn of_store(&self, operation: Operation) -> Receiver<Response> {
        let (told, hears) = mpsc::channel();
        let _ = self.to_core.send(Msg::OfStore(operation, told));
        hears
    }
    /// Where a caller outside the node runs a call on the node's store client, so that a connection it
    /// opens stays driven once the call is over and another of the node's calls can take it.
    #[must_use]
    pub fn control_handle(&self) -> Handle {
        self.control.clone()
    }
    /// A message that goes straight to Execution on this node. On a node with Messaging, its code
    /// uses `call`, which can reach any node and hears how the message ended.
    pub fn send(&self, message: Message) {
        if self.queued.fetch_add(1, Ordering::Relaxed) >= QUEUED_MESSAGE_LIMIT {
            self.queued.fetch_sub(1, Ordering::Relaxed);
            let _ = self.to_owner.send(Event::Refuse {
                message: message.id,
                reason: RefuseReason::Overloaded,
            });
            return;
        }
        let _ = self.to_core.send(Msg::Input(Input::Receive(message)));
    }
    /// A call through Messaging: `Input::Send`, or what `retry::send_with_budget` makes. It ends with
    /// `Event::Finished`, under the same limit on the queue as `send`.
    pub fn call(&self, input: Routed) {
        if self.queued.fetch_add(1, Ordering::Relaxed) >= QUEUED_MESSAGE_LIMIT {
            self.queued.fetch_sub(1, Ordering::Relaxed);
            if let Routed::Send { call, .. } = input {
                let _ = self.to_owner.send(Event::Finished {
                    call,
                    result: Err(SendError::NeverRan(NeverRan::Refused(
                        RefuseReason::Overloaded,
                    ))),
                });
            }
            return;
        }
        let _ = self.to_core.send(Msg::Call(input));
    }
    /// What Messaging has counted on this node, as of its last step.
    #[must_use]
    pub fn messaging_counts(&self) -> Option<Counts> {
        *self.counts.lock().ok()?
    }
    /// How the wakes this node has sent through Messaging have ended.
    #[must_use]
    pub fn wake_counts(&self) -> WakeCounts {
        self.wakes
            .lock()
            .map_or_else(|_| WakeCounts::default(), |w| *w)
    }
    /// Start a planned handoff of every actor.
    pub fn shutdown(&self) {
        let _ = self.to_core.send(Msg::Input(Input::Shutdown));
    }
    /// What the node has told its owner. There is one such channel.
    pub fn take_events(&mut self) -> Option<Receiver<Event>> {
        self.events.take()
    }
    /// Every call of the engine so far, if this node records them.
    #[must_use]
    pub fn recording(&self) -> Vec<Recorded> {
        self.recording.lock().map_or_else(|_| vec![], |r| r.clone())
    }
    /// The longest the core thread has spent on one input, in milliseconds. Nothing there
    /// may block, so a large number here means something does.
    #[must_use]
    pub fn longest_step_ms(&self) -> u64 {
        self.longest_step.load(Ordering::Relaxed)
    }
    /// Stop the core thread. Whatever is running is abandoned.
    pub fn stop(mut self) {
        self.halt();
    }
    fn halt(&mut self) {
        let _ = self.to_core.send(Msg::Stop);
        if let Some(core) = self.core.take() {
            let _ = core.join();
        }
    }
}
impl<A: Actor> Drop for Runtime<A> {
    fn drop(&mut self) {
        self.halt();
    }
}

#[allow(clippy::too_many_lines)]
fn core_thread<A: Actor>(
    mut brain: Brain,
    mut executor: Executor<A>,
    from_all: &Receiver<Msg<A>>,
    record: Option<&Arc<Mutex<Vec<Recorded>>>>,
    longest: &LongestStep,
    queued: &AtomicU64,
    counts: &Mutex<Option<Counts>>,
) {
    let step = |brain: &mut Brain, executor: &mut Executor<A>, input: Routed| {
        let now = Now::sample();
        executor
            .take_up
            .begin(now, &input, brain.engine().execution());
        match brain {
            Brain::Engine(engine) => {
                // Only a node with a router has anything but the engine's own inputs.
                let Routed::Engine(input) = input else {
                    return;
                };
                let saved = record.map(|_| input.clone());
                let outputs = engine.step(now, input);
                if let (Some(log), Some(input)) = (record, saved)
                    && let Ok(mut log) = log.lock()
                {
                    log.push(Recorded {
                        now,
                        input,
                        outputs: outputs.clone(),
                    });
                }
                for output in outputs {
                    executor.carry_out(output);
                }
            }
            Brain::Router(router) => {
                for output in router.step(now, input) {
                    if let RouterOutput::Received(message) = &output {
                        executor
                            .take_up
                            .received(&message.actor, router.engine().execution());
                    }
                    executor.carry_out_routed(output);
                }
                if let Ok(mut counts) = counts.lock() {
                    *counts = Some(router.messaging().counts());
                }
            }
        }
        executor.take_up.end(brain.engine().execution());
        let took = Now::sample().mono_ms.saturating_sub(now.mono_ms);
        longest.fetch_max(took, Ordering::Relaxed);
    };
    // Drawn through the determinism SDK, from the machine. The startup check tells a start's own write by it, so a
    // seeded configuration, which would give every start of this process the same sequence, may not start a node.
    if !temper_sdk::determinism::the_machine_may_draw() {
        executor.carry_out(Output::Owner(temperd_ownership::Effect::Stopped(
            "a start's nonce would come from a seeded determinism configuration, not the machine"
                .into(),
        )));
        return;
    }
    let nonce = temper_sdk::determinism::rand::random::<u128>();
    step(
        &mut brain,
        &mut executor,
        Routed::Engine(Input::Boot { nonce }),
    );
    // Finding the next timer looks at every actor, so it cannot happen after every message. A
    // steady stream of results must not starve the timers either, so while one lasts the timers
    // get a look at a fixed rate. A queue that keeps emptying resets that look, so an empty queue
    // has to take a due timer itself: a message would end any wait for it.
    let mut looked_at_timers_ms = Now::sample().mono_ms;
    let mut due_step_ms = None;
    loop {
        let now = Now::sample();
        if now.mono_ms.saturating_sub(looked_at_timers_ms) >= BUSY_TIMER_LOOK_MS {
            looked_at_timers_ms = now.mono_ms;
            if brain.next_wakeup_ms(now) == Some(0) {
                step(&mut brain, &mut executor, Routed::Engine(Input::Timer));
            }
        }
        let message = match from_all.try_recv() {
            Ok(message) => message,
            Err(TryRecvError::Disconnected) => break,
            Err(TryRecvError::Empty) => {
                let now = Now::sample();
                let wait = brain.next_wakeup_ms(now).unwrap_or(IDLE_WAKEUP_MS);
                looked_at_timers_ms = now.mono_ms;
                // Once a millisecond at most. A step can leave a wakeup due, as an election that
                // outlasts its renewal does, and the 1 ms wait below keeps that from spinning.
                if wait == 0 && due_step_ms != Some(now.mono_ms) {
                    due_step_ms = Some(now.mono_ms);
                    step(&mut brain, &mut executor, Routed::Engine(Input::Timer));
                    continue;
                }
                match from_all.recv_timeout(Duration::from_millis(wait.max(1))) {
                    Ok(message) => message,
                    Err(RecvTimeoutError::Disconnected) => break,
                    Err(RecvTimeoutError::Timeout) => {
                        step(&mut brain, &mut executor, Routed::Engine(Input::Timer));
                        continue;
                    }
                }
            }
        };
        match message {
            Msg::Input(input) => {
                if matches!(input, Input::Receive(_)) {
                    queued.fetch_sub(1, Ordering::Relaxed);
                }
                step(&mut brain, &mut executor, Routed::Engine(input));
            }
            Msg::Call(input) => {
                queued.fetch_sub(1, Ordering::Relaxed);
                step(&mut brain, &mut executor, input);
            }
            Msg::Net(report) => {
                if matches!(report, net::Report::Arrived { .. }) {
                    queued.fetch_sub(1, Ordering::Relaxed);
                }
                if let Some(input) = executor.transport_report(report) {
                    step(&mut brain, &mut executor, input);
                }
            }
            Msg::Done { done, instance } => {
                executor.about_to_report(brain.engine(), &done, instance);
                step(&mut brain, &mut executor, Routed::Engine(Input::Done(done)));
            }
            Msg::Look(told) => {
                let execution = brain.engine().execution();
                let views = execution
                    .actors()
                    .filter_map(|actor| Some((actor.to_owned(), execution.view(actor)?)))
                    .collect();
                let _ = told.send(views);
            }
            Msg::LookAt(actor, told) => {
                let _ = told.send(brain.engine().execution().view(&actor));
            }
            Msg::OfStore(operation, told) => executor.of_store(operation, told),
            Msg::Stop => break,
        }
    }
    executor.stop();
}

struct Executor<A: Actor> {
    local: Arc<LocalActors>,
    store: Arc<dyn ObjectStore>,
    control: Option<Tokio>,
    files: Option<Tokio>,
    handlers: Option<Tokio>,
    commit: Lane,
    capture: Lane,
    restore: Lane,
    to_core: Sender<Msg<A>>,
    to_owner: Sender<Event>,
    /// What this node's program starts its actors' code with.
    given: Arc<A::Given>,
    /// What this life of the node keeps for its actors' code.
    board: Arc<NodeBoard>,
    instances: BTreeMap<String, A>,
    parked: BTreeMap<u64, (String, A)>,
    /// The database of each handler that has yet to commit or roll back.
    finishing: BTreeMap<u64, Arc<Slot>>,
    tasks: BTreeMap<u64, AbortHandle>,
    transport: Option<net::Transport>,
    wakes: Arc<Mutex<WakeCounts>>,
    shared: Shared,
    /// Where each actor's take-up spends its time, said on stderr (v2's own patch, decision 188).
    take_up: take_up::TakeUp,
}

fn pool(name: &str, threads: usize) -> io::Result<Tokio> {
    Builder::new_multi_thread()
        .worker_threads(threads.max(1))
        .thread_name(name)
        .enable_all()
        .build()
}

impl<A: Actor> Executor<A> {
    fn new(
        options: &Options,
        store: Arc<dyn ObjectStore>,
        to_core: Sender<Msg<A>>,
        to_owner: Sender<Event>,
        transport: Option<net::Transport>,
        (given, board, vacuum): (Arc<A::Given>, Arc<NodeBoard>, Vacuum),
        wakes: Arc<Mutex<WakeCounts>>,
    ) -> io::Result<Self> {
        let node = options.process.node;
        Ok(Self {
            local: Arc::new(
                LocalActors::new(LocalDisk::real(), options.root.clone(), options.storage)
                    .with_vacuum(vacuum),
            ),
            store,
            control: Some(pool(
                &format!("temperd-control-{node}"),
                options.threads.control,
            )?),
            files: Some(pool(
                &format!("temperd-files-{node}"),
                options.threads.files,
            )?),
            handlers: Some(pool(
                &format!("temperd-handler-{node}"),
                options.threads.handlers,
            )?),
            commit: Lane::new(&format!("temperd-commit-{node}"), options.threads.commit)?,
            capture: Lane::new(&format!("temperd-capture-{node}"), options.threads.capture)?,
            restore: Lane::new(&format!("temperd-restore-{node}"), options.threads.restore)?,
            to_core,
            to_owner,
            given,
            board,
            instances: BTreeMap::new(),
            parked: BTreeMap::new(),
            finishing: BTreeMap::new(),
            tasks: BTreeMap::new(),
            transport,
            wakes,
            shared: options.shared.clone(),
            take_up: take_up::TakeUp::default(),
        })
    }
    fn control(&self) -> Handle {
        self.control
            .as_ref()
            .expect("the node is running")
            .handle()
            .clone()
    }
    fn files(&self) -> Handle {
        self.files
            .as_ref()
            .expect("the node is running")
            .handle()
            .clone()
    }
    fn handlers(&self) -> Handle {
        self.handlers
            .as_ref()
            .expect("the node is running")
            .handle()
            .clone()
    }
    /// A handler held by its thread may never return, so its pool is left behind.
    fn stop(&mut self) {
        if let Some(transport) = &mut self.transport {
            transport.stop();
        }
        if let Some(control) = self.control.take() {
            control.shutdown_background();
        }
        if let Some(files) = self.files.take() {
            files.shutdown_background();
        }
        if let Some(handlers) = self.handlers.take() {
            handlers.shutdown_background();
        }
    }

    fn report(to_core: &Sender<Msg<A>>, done: Done) {
        let _ = to_core.send(Msg::Done {
            done,
            instance: None,
        });
    }

    /// Put things where the next step finds them: it may start the next handler at once.
    fn about_to_report(&mut self, engine: &Engine, done: &Done, instance: Option<(String, A)>) {
        match done {
            Done::Returned { work, .. } => {
                self.tasks.remove(work);
                // After a fence the engine has no use for it.
                if let Some((actor, instance)) = instance
                    && engine.execution().work_owner(*work) == Some(actor.as_str())
                {
                    self.parked.insert(*work, (actor, instance));
                }
            }
            Done::Built { work, .. } => {
                self.tasks.remove(work);
                if let Some((actor, instance)) = instance
                    && engine.execution().work_owner(*work) == Some(actor.as_str())
                {
                    self.instances.insert(actor, instance);
                }
            }
            Done::BuildFailed { work, .. } => {
                self.tasks.remove(work);
            }
            Done::Committed { work, .. } => {
                if let Some((actor, instance)) = self.parked.remove(work) {
                    self.instances.insert(actor, instance);
                }
                self.finishing.remove(work);
            }
            Done::CommitFailed { work, .. } => {
                self.parked.remove(work);
            }
            Done::RolledBack { work, .. } | Done::RollbackFailed { work, .. } => {
                self.parked.remove(work);
                self.finishing.remove(work);
            }
            _ => {}
        }
    }

    fn transport_report(&mut self, report: net::Report) -> Option<Routed> {
        self.transport.as_mut()?.take(report)
    }
    /// The router has already taken what Execution says of a message, so its owner hears how the
    /// send ended and not each step of it.
    fn carry_out_routed(&mut self, output: RouterOutput) {
        match output {
            RouterOutput::Engine(
                Output::Reply { .. } | Output::Refuse { .. } | Output::Deliver { .. },
            ) => {}
            // The core thread's step showed it to the take-up already, as only it can read the stage.
            RouterOutput::Received(_) => {}
            RouterOutput::Engine(output) => self.carry_out(output),
            RouterOutput::Open { peer, address } => {
                if let Some(transport) = &mut self.transport {
                    transport.open(peer, &address);
                }
            }
            RouterOutput::Transmit { peer, envelope } => {
                if let Some(transport) = &self.transport {
                    transport.transmit(peer, envelope);
                }
            }
            RouterOutput::Respond { stream, answer } => {
                if let Some(transport) = &mut self.transport {
                    transport.respond(stream, answer);
                }
            }
            RouterOutput::Finish { call, result } => {
                let _ = self.to_owner.send(Event::Finished { call, result });
            }
            // Nobody waits for a wake, and the next scan repeats one that did not get through.
            RouterOutput::WakeEnded { result, .. } => {
                if let Ok(mut wakes) = self.wakes.lock() {
                    match result {
                        Ok(_) => wakes.taken += 1,
                        Err(SendError::NeverRan(NeverRan::TooManyWaiting)) => {
                            wakes.too_many_waiting += 1;
                        }
                        Err(_) => wakes.dropped += 1,
                    }
                }
            }
            RouterOutput::DeliveryEnded {
                from,
                message,
                kept,
                result,
            } => {
                let _ = self.to_owner.send(Event::DeliveryEnded {
                    from,
                    message,
                    kept,
                    result,
                });
            }
        }
    }

    /// One request of the store for whoever runs the node, on the lane the ownership records go on.
    fn of_store(&self, operation: Operation, told: Sender<Response>) {
        let store = self.store.clone();
        spawn::task(&self.control(), async move {
            let _ = told.send(store.execute(&operation).await);
        });
    }

    fn carry_out(&mut self, output: Output) {
        self.take_up.saw(&output);
        match output {
            Output::Send(id, operation) => {
                let store = self.store.clone();
                let to_core = self.to_core.clone();
                let on = match id {
                    IoId::Core(_) | IoId::Timers(_) | IoId::Messaging(_) | IoId::Listing(_) => {
                        self.control()
                    }
                    IoId::Storage(_) => self.files(),
                };
                spawn::task(&on, async move {
                    let response = store.execute(&operation).await;
                    let _ = to_core.send(Msg::Input(Input::Completed(id, response)));
                });
            }
            Output::Work(work) => self.work(work),
            Output::Reply { message, outcome } => {
                let _ = self.to_owner.send(Event::Reply { message, outcome });
            }
            Output::Refuse { message, reason } => {
                let _ = self.to_owner.send(Event::Refuse { message, reason });
            }
            Output::Deliver { from, message } => {
                let _ = self.to_owner.send(Event::Deliver { from, message });
            }
            Output::Owner(temperd_ownership::Effect::LeaseReady) => {
                let _ = self.to_owner.send(Event::LeaseReady);
            }
            Output::Owner(temperd_ownership::Effect::Stopped(reason)) => {
                let _ = self.to_owner.send(Event::Stopped(reason));
            }
            Output::Owner(temperd_ownership::Effect::HandedOff(activation)) => {
                let _ = self.to_owner.send(Event::HandedOff(activation.actor));
            }
            Output::Owner(temperd_ownership::Effect::Evicted(activation)) => {
                let _ = self.to_owner.send(Event::Unloaded {
                    actor: activation.actor,
                    epoch: activation.epoch,
                });
            }
            // A node with no Messaging loads the actor itself. Under Messaging the router takes this.
            Output::Wake { actor, entry } => {
                let _ = self.to_core.send(Msg::Input(Input::Wake { actor, entry }));
            }
            Output::StartEnded { activation, ended } => {
                let _ = self.to_owner.send(Event::StartEnded {
                    actor: activation.actor,
                    epoch: activation.epoch,
                    ended,
                });
            }
            // What the bucket holds, told to the actor's slot, so its handlers take out only rows a stored file holds
            // (S-LOG-10; v2's own patch, t-v2-delete-starts-a-file).
            Output::Notice(Notice::Durable {
                activation, seq, ..
            }) => self.local.stored_through(&activation, seq),
            Output::Notice(Notice::Failed { activation, reason }) => {
                let _ = self.to_owner.send(Event::StoreFailed {
                    actor: activation.actor,
                    epoch: activation.epoch,
                    reason,
                });
            }
            Output::Confirmed {
                activation,
                notes,
                times,
                pages,
                ..
            } => {
                let _ = self.to_owner.send(Event::Confirmed {
                    actor: activation.actor,
                    epoch: activation.epoch,
                    notes,
                    times,
                    pages,
                });
            }
            Output::Woke { activation, times } => {
                let _ = self.to_owner.send(Event::Woke {
                    actor: activation.actor,
                    epoch: activation.epoch,
                    times,
                });
            }
            Output::Owner(temperd_ownership::Effect::CheckAskedAgain { step, failure }) => {
                said::line(format_args!(
                    "startup check: the {step} failed ({failure}), so it is asked again"
                ))
            }
            Output::Owner(_)
            | Output::Notice(_)
            | Output::Held { .. }
            | Output::GaveUp { .. }
            | Output::WakeRefused { .. }
            | Output::WakeMoved { .. }
            | Output::WakeTaken { .. }
            | Output::EntryTaken { .. }
            | Output::PointerWanted { .. }
            | Output::StartHook { .. } => {}
        }
    }

    fn work(&mut self, work: Work) {
        match work {
            Work::Install {
                work,
                activation,
                plan,
                objects,
            } => {
                let local = self.local.clone();
                let to_core = self.to_core.clone();
                let sent = Now::sample();
                self.restore.run(move || {
                    let began = Now::sample();
                    let stamp = began.wall_ms;
                    let done = match local.install(&activation, plan.as_ref(), &objects, stamp) {
                        Ok(file) => Done::Installed {
                            work,
                            activation,
                            reused: false,
                            plan,
                            file,
                        },
                        Err(reason) => Done::InstallFailed {
                            work,
                            activation,
                            reason,
                        },
                    };
                    let said = on_the_lane(&done);
                    Self::report(&to_core, done);
                    say_on_the_lane(said, "restore", "install", sent, began);
                });
            }
            Work::Reuse { work, activation } => {
                let local = self.local.clone();
                let to_core = self.to_core.clone();
                let sent = Now::sample();
                self.restore.run(move || {
                    let began = Now::sample();
                    let done = match local.reuse(&activation, began.wall_ms) {
                        Ok(file) => Done::Installed {
                            work,
                            activation,
                            reused: true,
                            plan: None,
                            file,
                        },
                        Err(reason) => Done::InstallFailed {
                            work,
                            activation,
                            reason,
                        },
                    };
                    let said = on_the_lane(&done);
                    Self::report(&to_core, done);
                    say_on_the_lane(said, "restore", "reuse", sent, began);
                });
            }
            Work::Build { work, activation } => self.build(work, activation),
            Work::Start {
                work,
                activation,
                message,
            } => self.start(work, activation.epoch, message),
            Work::StartTimer {
                work,
                activation,
                now_ms,
            } => self.start_timer(work, &activation.actor, activation.epoch, now_ms),
            Work::StartLibrary {
                work,
                activation,
                run,
                ..
            } => {
                let slot = match self.local.slot(&activation.actor) {
                    Ok(slot) => slot,
                    Err(error) => {
                        Self::report(
                            &self.to_core,
                            Done::Returned {
                                work,
                                result: RunResult::Err(error.into()),
                                sends: vec![],
                                notes: vec![],
                                timers: TimerReport::default(),
                            },
                        );
                        Self::report(&self.to_core, Done::Ended { work });
                        return;
                    }
                };
                self.finishing.insert(work, slot.clone());
                let to_core = self.to_core.clone();
                self.commit.run(move || {
                    let (result, change) = match run::library(&slot, &run, Now::sample()) {
                        Ok((result, change)) => (result, Some(change)),
                        Err(error) => (RunResult::Err(error), None),
                    };
                    Self::report(
                        &to_core,
                        Done::Returned {
                            work,
                            result,
                            sends: vec![],
                            notes: vec![],
                            timers: TimerReport {
                                change,
                                firing: None,
                            },
                        },
                    );
                    Self::report(&to_core, Done::Ended { work });
                });
            }
            Work::Cancel { work } => {
                if let Some(task) = self.tasks.get(&work) {
                    task.abort();
                }
            }
            Work::Commit { work, current, .. } => {
                let Some(slot) = self.finishing.get(&work).cloned() else {
                    return;
                };
                let to_core = self.to_core.clone();
                self.commit.run(move || {
                    let done = match run::save(&slot, current.as_ref()) {
                        Ok(saved) => Done::Committed {
                            work,
                            seq: saved.seq,
                            log_frames: saved.log_frames,
                            pages: saved.pages,
                        },
                        Err(error) => Done::CommitFailed { work, error },
                    };
                    Self::report(&to_core, done);
                });
            }
            Work::Rollback { work, .. } => {
                let Some(slot) = self.finishing.get(&work).cloned() else {
                    return;
                };
                let to_core = self.to_core.clone();
                self.commit.run(move || {
                    let done = match slot.rollback() {
                        Ok(seq) => Done::RolledBack { work, seq },
                        Err(error) => Done::RollbackFailed {
                            work,
                            error: error.into(),
                        },
                    };
                    Self::report(&to_core, done);
                });
            }
            Work::Capture {
                work,
                activation,
                txid,
                snapshot,
            } => {
                let slot = self.local.slot(&activation.actor);
                let to_core = self.to_core.clone();
                // A capture while its actor is taken up builds its first snapshot.
                let sent = self.take_up.loading(&activation.actor).then(Now::sample);
                self.capture.run(move || {
                    let began = Now::sample();
                    let done = capture(work, activation, txid, snapshot, slot);
                    let said = sent.and_then(|_| on_the_lane(&done));
                    Self::report(&to_core, done);
                    if let Some(sent) = sent {
                        say_on_the_lane(said, "capture", "snapshot", sent, began);
                    }
                });
            }
            Work::Checkpoint { work, activation } => {
                let local = self.local.clone();
                let to_core = self.to_core.clone();
                self.restore.run(move || {
                    let done = match local.checkpoint(Now::sample(), &activation.actor) {
                        Ok(ran) => Done::Checkpointed {
                            work,
                            activation,
                            ran,
                        },
                        Err(reason) => Done::CheckpointFailed {
                            work,
                            activation,
                            reason,
                        },
                    };
                    Self::report(&to_core, done);
                });
            }
            Work::Compact { work, activation } => {
                let slot = self.local.slot(&activation.actor);
                let to_core = self.to_core.clone();
                self.restore.run(move || {
                    let done = match slot.and_then(|s| s.compact()) {
                        Ok(ok) => Done::Compacted {
                            work,
                            activation,
                            ok,
                        },
                        Err(reason) => Done::CompactFailed {
                            work,
                            activation,
                            reason,
                        },
                    };
                    Self::report(&to_core, done);
                });
            }
            Work::DropInstance(actor) => {
                self.instances.remove(&actor);
                self.parked.retain(|_, (a, _)| *a != actor);
            }
            // The last handle may close a database, which is disk work.
            Work::CloseDb(actor) => {
                let held = self.local.slot(&actor).ok();
                self.local.close(&actor);
                self.restore.run(move || drop(held));
            }
            Work::CloseAll => {
                let local = self.local.clone();
                self.restore.run(move || local.close_all());
            }
        }
    }

    fn build(&mut self, work: u64, activation: Activation) {
        let actor = activation.actor.clone();
        let hook_actor = actor.clone();
        let epoch = activation.epoch;
        let slot = match self.local.slot(&actor) {
            Ok(slot) => slot,
            Err(error) => {
                Self::report(
                    &self.to_core,
                    Done::BuildFailed {
                        work,
                        activation,
                        error,
                    },
                );
                return;
            }
        };
        let hook_slot = slot.clone();
        let given = self.given.clone();
        let shared = self.shared.clone();
        let board = self.board.clone();
        let hook = spawn::task(&self.handlers(), async move {
            let now_ms = Now::sample().wall_ms;
            let ctx = Ctx::hook(hook_actor, epoch, slot, now_ms, shared, board);
            let built = run::activate::<A>(given, ctx).await;
            (built, run::read_change(&hook_slot))
        });
        self.tasks.insert(work, hook.abort_handle());
        let to_core = self.to_core.clone();
        spawn::task(&self.control(), async move {
            let (result, instance) = match hook.await {
                Ok((Ok(Ok(instance)), Ok(change))) => {
                    let said = instance.said_at_start();
                    let pace = instance.fire_pace();
                    (Ok((change, said, pace)), Some((actor, instance)))
                }
                Ok((_, Err(error))) => (Err(error), None),
                Ok((Ok(Err(error)), _)) => (Err(error.into()), None),
                Ok((Err(Panicked(error)), _)) => (Err(run::hook_panicked(&error).into()), None),
                Err(_) => (Err("the activation hook was cancelled".into()), None),
            };
            let done = match result {
                Ok((change, said, pace)) => Done::Built {
                    work,
                    activation,
                    change,
                    said,
                    pace,
                },
                Err(error) => Done::BuildFailed {
                    work,
                    activation,
                    error,
                },
            };
            let _ = to_core.send(Msg::Done { done, instance });
        });
    }

    fn start(&mut self, work: u64, epoch: u64, message: Message) {
        let actor = message.actor.clone();
        let failed = |error: String, to_core: &Sender<Msg<A>>| {
            Self::report(
                to_core,
                Done::Returned {
                    work,
                    result: RunResult::Err(error),
                    sends: vec![],
                    notes: vec![],
                    timers: TimerReport::default(),
                },
            );
            Self::report(to_core, Done::Ended { work });
        };
        let slot = match self.local.slot(&actor) {
            Ok(slot) => slot,
            Err(error) => {
                failed(error.into(), &self.to_core);
                return;
            }
        };
        self.finishing.insert(work, slot.clone());
        let Some(instance) = self.instances.remove(&actor) else {
            failed(format!("no instance for {actor}"), &self.to_core);
            return;
        };
        let body = message.body;
        let name = actor.clone();
        let shared = self.shared.clone();
        let board = self.board.clone();
        let given = self.given.clone();
        // Taking the lock for `begin` may wait, so this happens on the handler's own thread.
        let handler = spawn::task(&self.handlers(), async move {
            slot.begin()
                .map_err(|error| Stopped::CouldNotBegin(error.into()))?;
            let now_ms = Now::sample().wall_ms;
            run::start(
                instance,
                given,
                body,
                Ctx::handler(name, epoch, slot, now_ms, shared, board),
            )
            .await
            .map_err(Stopped::Panicked)
        });
        self.tasks.insert(work, handler.abort_handle());
        let to_core = self.to_core.clone();
        spawn::task(&self.control(), async move {
            let mut notes = Vec::new();
            let (result, sends, change, instance) = match handler.await {
                Ok(Ok(Ok((mut instance, mut ctx, reply)))) => {
                    notes = instance.told();
                    let sends = ctx.take_sends();
                    let change = ctx.take_change();
                    (RunResult::Ok(reply), sends, change, Some((actor, instance)))
                }
                Ok(Ok(Err((_, error)))) | Ok(Err(Stopped::CouldNotBegin(error))) => {
                    (RunResult::Err(error), vec![], None, None)
                }
                Ok(Err(Stopped::Panicked(Panicked(text)))) => {
                    (RunResult::Panicked(text), vec![], None, None)
                }
                Err(_) => (RunResult::Cancelled, vec![], None, None),
            };
            let _ = to_core.send(Msg::Done {
                done: Done::Returned {
                    work,
                    result,
                    sends,
                    notes,
                    timers: TimerReport {
                        change,
                        firing: None,
                    },
                },
                instance,
            });
            let _ = to_core.send(Msg::Done {
                done: Done::Ended { work },
                instance: None,
            });
        });
    }

    /// A timer run. Its row is chosen inside its transaction on the handler's own thread.
    fn start_timer(&mut self, work: u64, actor: &str, epoch: u64, now_ms: u64) {
        let failed = |error: String, to_core: &Sender<Msg<A>>| {
            Self::report(
                to_core,
                Done::Returned {
                    work,
                    result: RunResult::Err(error),
                    sends: vec![],
                    notes: vec![],
                    timers: TimerReport::default(),
                },
            );
            Self::report(to_core, Done::Ended { work });
        };
        let slot = match self.local.slot(actor) {
            Ok(slot) => slot,
            Err(error) => {
                failed(error.into(), &self.to_core);
                return;
            }
        };
        self.finishing.insert(work, slot.clone());
        let Some(instance) = self.instances.remove(actor) else {
            failed(format!("no instance for {actor}"), &self.to_core);
            return;
        };
        let name = actor.to_owned();
        let owner = actor.to_owned();
        // Kept here so that a panic or a cancel does not lose which timer this run fired.
        let chosen: Arc<Mutex<Option<temperd_execution::Firing>>> = Arc::default();
        let choosing = chosen.clone();
        let shared = self.shared.clone();
        let board = self.board.clone();
        let given = self.given.clone();
        let handler = spawn::task(&self.handlers(), async move {
            let row = run::begin_firing(&slot, now_ms).map_err(Stopped::CouldNotBegin)?;
            let Some(row) = row else {
                let change = run::summary(&slot).map_err(Stopped::CouldNotBegin)?;
                return Ok(Firing::Nothing(instance, change));
            };
            if let Ok(mut held) = choosing.lock() {
                *held = Some(temperd_execution::Firing {
                    name: row.name.clone(),
                    generation: row.generation,
                });
            }
            // The time that made this timer due, so a handler never sees one before its deadline.
            run::fire(
                instance,
                given,
                row,
                Ctx::handler(name, epoch, slot, now_ms, shared, board),
            )
            .await
            .map(Firing::Ran)
            .map_err(Stopped::Panicked)
        });
        self.tasks.insert(work, handler.abort_handle());
        let to_core = self.to_core.clone();
        spawn::task(&self.control(), async move {
            let mut report = TimerReport::default();
            let mut notes = Vec::new();
            let (result, sends, instance) = match handler.await {
                Ok(Ok(Firing::Nothing(instance, change))) => {
                    report.change = Some(change);
                    (RunResult::NothingDue, vec![], Some((owner, instance)))
                }
                Ok(Ok(Firing::Ran(Ok((mut instance, mut ctx, reply))))) => {
                    report.change = ctx.take_change();
                    notes = instance.told();
                    let sends = ctx.take_sends();
                    (RunResult::Ok(reply), sends, Some((owner, instance)))
                }
                Ok(Ok(Firing::Ran(Err((_, error))))) => (RunResult::Err(error), vec![], None),
                Ok(Err(Stopped::CouldNotBegin(error))) => (RunResult::Err(error), vec![], None),
                Ok(Err(Stopped::Panicked(Panicked(text)))) => {
                    (RunResult::Panicked(text), vec![], None)
                }
                Err(_) => (RunResult::Cancelled, vec![], None),
            };
            report.firing = chosen.lock().ok().and_then(|mut held| held.take());
            let _ = to_core.send(Msg::Done {
                done: Done::Returned {
                    work,
                    result,
                    sends,
                    notes,
                    timers: report,
                },
                instance,
            });
            let _ = to_core.send(Msg::Done {
                done: Done::Ended { work },
                instance: None,
            });
        });
    }
}

/// How a timer run went on its thread.
enum Firing<A> {
    Nothing(A, temperd_execution::TimerChange),
    Ran(run::Finished<A>),
}

/// Why a handler has no result of its own.
enum Stopped {
    CouldNotBegin(String),
    Panicked(Panicked),
}

fn capture(
    work: u64,
    activation: Activation,
    txid: u64,
    snapshot: bool,
    slot: Result<Arc<Slot>, Failure>,
) -> Done {
    let result = slot.and_then(|held| {
        held.release()?;
        held.acquire()?;
        held.pass(txid, snapshot, Now::sample().wall_ms)
    });
    match result {
        Ok(Some(file)) => Done::CaptureBuilt {
            work,
            activation,
            file,
        },
        Ok(None) => Done::NoFile { work, activation },
        Err(reason) => Done::CaptureFailed {
            work,
            activation,
            reason,
        },
    }
}

/// Whose take-up's work on the restore lane this was, and whether it was done or failed (v2's own patch, decision 188).
fn on_the_lane(done: &Done) -> Option<(String, &'static str)> {
    match done {
        Done::Installed { activation, .. }
        | Done::CaptureBuilt { activation, .. }
        | Done::NoFile { activation, .. } => Some((activation.actor.clone(), "done")),
        Done::InstallFailed { activation, .. } | Done::CaptureFailed { activation, .. } => {
            Some((activation.actor.clone(), "failed"))
        }
        _ => None,
    }
}

/// Says how long that work waited for its lane and ran there, once its result is on its way to the core.
fn say_on_the_lane(
    whose: Option<(String, &'static str)>,
    lane: &str,
    what: &str,
    sent: Now,
    began: Now,
) {
    let Some((actor, ended)) = whose else {
        return;
    };
    let ended_ms = Now::sample().mono_ms;
    said::line(format_args!(
        "take-up {actor} {what} {}ms, {ended}: {lane} lane wait {}ms, run {}ms",
        ended_ms.saturating_sub(sent.mono_ms),
        began.mono_ms.saturating_sub(sent.mono_ms),
        ended_ms.saturating_sub(began.mono_ms)
    ));
}
