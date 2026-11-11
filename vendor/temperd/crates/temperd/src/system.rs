//! Starting a node, and calling an actor from outside. A `System` wraps a `Runtime` on Messaging with `Dispatch` as its actor type,
//! and one thread takes what the node reports: how each call ended, and how each handler's message ended, which `Requests`
//! may turn into a `Response`.
use crate::RefuseReason;
use crate::dispatch::{Dispatch, Table};
use crate::requests::{self, Effect, Requests};
use crate::{ActorRef, CallError, Delivery, Deps, Message, Registered, UnknownNames};
use prost::Message as _;
use std::{
    any::{Any, type_name},
    collections::{BTreeMap, BTreeSet},
    fmt,
    future::{Future, IntoFuture},
    marker::PhantomData,
    path::PathBuf,
    pin::Pin,
    sync::{
        Arc, Mutex, PoisonError, Weak,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver},
    },
    time::Duration,
};
use temperd_execution::Config as ExecutionConfig;
use temperd_execution::actor::Shared;
use temperd_messaging::retry::send_with_budget;
use temperd_messaging::router::Input;
use temperd_messaging::{CALLER_LIMIT, NeverRan, SendError};
use temperd_ownership::boot::{Next, Raise};
use temperd_ownership::store::{ObjectStore, Response};
use temperd_ownership::{Process, REQUEST_MS, RETRY_MS};
use temperd_runtime::{Event, MessagingOptions, Options, Runtime, Threads, net, spawn};
use tokio::sync::{oneshot, watch};

/// Why a node did not start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartError {
    /// Two actor types declare one name, which is the design's failure F3.
    TwoTypesOneName {
        /// The name.
        name: String,
        /// The two Rust types.
        types: (String, String),
    },
    /// Two items on one actor's list have one name, and one of their handlers could never run.
    TwoItemsOneName {
        /// The actor's name.
        actor: String,
        /// The frame name they share.
        tag: String,
    },
    /// The builder lacks a setting the node cannot run without.
    Missing(&'static str),
    /// The node's threads or files could not start.
    Io(String),
    /// The bucket gave this start no boot number.
    NoBootNumber(String),
    /// A setting holds a value the node cannot run with.
    BadSetting(String),
}

impl fmt::Display for StartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TwoTypesOneName { name, types } => {
                write!(
                    f,
                    "{} and {} both declare the actor name {name:?}",
                    types.0, types.1
                )
            }
            Self::TwoItemsOneName { actor, tag } => {
                write!(
                    f,
                    "actor {actor:?} has two items on its list named {tag}, so one handler could never run"
                )
            }
            Self::Missing(what) => write!(f, "a node cannot start without {what}"),
            Self::Io(error) => write!(f, "the node could not start: {error}"),
            Self::BadSetting(why) => write!(f, "a bad setting: {why}"),
            Self::NoBootNumber(error) => write!(
                f,
                "the node could not raise its boot number in the bucket: {error}"
            ),
        }
    }
}

impl std::error::Error for StartError {}

/// Why a node stopped by itself. It has closed its port, has ended its calls, and won't run again, so a process that hears this should
/// exit for its supervisor to start it again. A planned [`System::shutdown`] isn't a stop.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stopped {
    /// The node's number.
    pub node: u64,
    /// The run that stopped.
    pub boot: u64,
    /// What the node said of it, such as `could not establish the node lease` or `lease expired`.
    pub reason: String,
}

impl fmt::Display for Stopped {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "node {} boot {} stopped: {}",
            self.node, self.boot, self.reason
        )
    }
}

impl std::error::Error for Stopped {}

/// Where a node is in its one run.
#[derive(Clone, Debug)]
enum Life {
    Starting,
    /// It holds its lease and takes messages.
    Ready,
    /// It has closed and every call has ended.
    Stopped(Stopped),
}

/// How a node finds timers that come due on actors nobody has loaded. One node at a time is the scanner, and it lists what
/// is due and wakes those actors, so `every` is how late such a timer can be, on top of a dead node's lease. The defaults are
/// production's, and a test that wants to see a timer soon shortens them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimerScan {
    /// How often the scanner lists what is due.
    pub every: Duration,
    /// How often the scanner renews its record, and every other node reads it.
    pub scanner_renew: Duration,
    /// How old the record gets before another node takes over. It must be longer than `scanner_renew`.
    pub scanner_expiry: Duration,
    /// How long a wake waits before a later scan sends it again, doubling up to `rewake_cap`.
    pub rewake: Duration,
    /// The most a wake waits. It must not be less than `rewake`.
    pub rewake_cap: Duration,
}

impl Default for TimerScan {
    fn default() -> Self {
        let timers = ExecutionConfig::default().timers;
        Self {
            every: Duration::from_millis(timers.scan_ms),
            scanner_renew: Duration::from_millis(timers.scanner_renew_ms),
            scanner_expiry: Duration::from_millis(timers.scanner_expiry_ms),
            rewake: Duration::from_millis(timers.rewake_ms),
            rewake_cap: Duration::from_millis(timers.rewake_cap_ms),
        }
    }
}

/// What an author decides about each actor's database. The defaults are production's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Storage {
    /// A transaction that would grow an actor's database past this fails its handler.
    pub max_actor_bytes: u64,
    /// Upload a fresh snapshot after this many change files. Fewer makes a restore faster and costs more uploads.
    pub snapshot_after_files: u64,
    /// Or after this many bytes of change files.
    pub snapshot_after_bytes: u64,
}

impl Default for Storage {
    fn default() -> Self {
        let storage = temperd_storage::Config::default();
        Self {
            max_actor_bytes: storage.max_db_bytes,
            snapshot_after_files: storage.snapshot_files,
            snapshot_after_bytes: storage.snapshot_bytes,
        }
    }
}

#[derive(Debug)]
struct Entry {
    rust_type: &'static str,
    state_version: u32,
    tags: Vec<String>,
}

/// Sets up a node.
#[derive(Default)]
pub struct Builder {
    types: Vec<(&'static str, Entry)>,
    table: Option<Table>,
    deps: Deps,
    node: Option<u64>,
    bucket: Option<Arc<dyn ObjectStore>>,
    messaging: Option<MessagingOptions>,
    data_dir: Option<PathBuf>,
    message_limit: Option<usize>,
    execution: ExecutionConfig,
    storage: temperd_storage::Config,
    threads: Threads,
    /// Set only by `max_loaded_actors`, because it has to reach Messaging's settings too.
    loaded_limit: Option<usize>,
}

impl fmt::Debug for Builder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Builder")
            .field("types", &self.types)
            .field("node", &self.node)
            .finish_non_exhaustive()
    }
}

impl Builder {
    /// Add an actor type this node runs.
    #[must_use]
    pub fn register<A: Registered>(mut self) -> Self {
        self.types.push((
            A::NAME,
            Entry {
                rust_type: type_name::<A>(),
                state_version: A::STATE_VERSION,
                tags: A::tags(),
            },
        ));
        self.table.get_or_insert_with(Table::new).register::<A>();
        self
    }
    /// Provide a value handlers reach through `ctx.dep::<T>()`.
    #[must_use]
    pub fn provide<T: Any + Send + Sync>(mut self, value: T) -> Self {
        self.deps.provide(value);
        self
    }
    /// This node's number, which the operator chooses and which stays with the node across restarts. Each start raises a
    /// counter for this number in the bucket, which gives the run its boot number.
    ///
    /// Give each running node its own number. A start cannot tell a second process with one number from a restart, so the
    /// second takes over the lease and the first stops, which is safe and leaves one of them running. A supervisor that
    /// restarts whichever stopped makes them take turns. Each start and each stop logs a line naming the number and the boot
    /// number, and a node number whose boot number keeps climbing is what this looks like. See `docs/ownership.md`.
    #[must_use]
    pub const fn node(mut self, node: u64) -> Self {
        self.node = Some(node);
        self
    }
    /// The store that holds all durable state: an S3 [`Bucket`](crate::Bucket), or any other [`ObjectStore`], an
    /// `Arc<dyn ObjectStore>` among them.
    #[must_use]
    pub fn bucket<S: ObjectStore + 'static>(mut self, store: S) -> Self {
        self.bucket = Some(Arc::new(store));
        self
    }
    /// This node's port and certificates. Its lease gives the port's address to other nodes.
    #[must_use]
    pub fn messaging(mut self, messaging: MessagingOptions) -> Self {
        self.messaging = Some(messaging);
        self
    }
    /// The directory that holds each actor's files.
    #[must_use]
    pub fn data_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.data_dir = Some(dir.into());
        self
    }
    /// The most bytes one message may hold on this node, for a harness that has no `messaging` to read it from.
    #[doc(hidden)]
    #[must_use]
    pub const fn message_limit(mut self, limit: usize) -> Self {
        self.message_limit = Some(limit);
        self
    }
    /// How long an actor stays loaded with nothing to do. Five minutes by default.
    #[must_use]
    pub const fn idle_after(mut self, idle: Duration) -> Self {
        self.execution.idle_ms = millis(idle);
        self
    }
    /// The most actors this node holds loaded. 10,000 by default. Past it an idle actor is put out, and with none idle a message
    /// that needs another actor goes to a node with room, or waits here if no node has any.
    #[must_use]
    pub const fn max_loaded_actors(mut self, limit: usize) -> Self {
        self.execution.loaded_limit = limit;
        self.loaded_limit = Some(limit);
        self
    }
    /// The most messages that wait for one actor. 1,000 by default. Past it, a send ends as never-ran with `MailboxFull`.
    #[must_use]
    pub const fn mailbox_limit(mut self, limit: usize) -> Self {
        self.execution.mailbox_limit = limit;
        self
    }
    /// How this node finds timers due on actors nobody has loaded.
    #[must_use]
    pub const fn timer_scan(mut self, scan: TimerScan) -> Self {
        let timers = &mut self.execution.timers;
        timers.scan_ms = millis(scan.every);
        timers.scanner_renew_ms = millis(scan.scanner_renew);
        timers.scanner_expiry_ms = millis(scan.scanner_expiry);
        timers.rewake_ms = millis(scan.rewake);
        timers.rewake_cap_ms = millis(scan.rewake_cap);
        self
    }
    /// What this node allows each actor's database.
    #[must_use]
    pub const fn storage(mut self, storage: Storage) -> Self {
        self.storage.max_db_bytes = storage.max_actor_bytes;
        self.storage.snapshot_files = storage.snapshot_after_files;
        self.storage.snapshot_bytes = storage.snapshot_after_bytes;
        self
    }
    /// How many threads each group has. `handlers` is the one an author usually changes, since a handler that blocks holds
    /// one of them.
    #[must_use]
    pub const fn threads(mut self, threads: Threads) -> Self {
        self.threads = threads;
        self
    }
    /// What stops a node before it asks the bucket for anything.
    fn check_settings(&self) -> Result<(), StartError> {
        let bad = |why: &str| Err(StartError::BadSetting(why.to_owned()));
        let timers = &self.execution.timers;
        let threads = &self.threads;
        if self.execution.idle_ms == 0 {
            return bad("`idle_after` must be at least a millisecond");
        }
        if self.execution.loaded_limit == 0 {
            return bad("`max_loaded_actors` must be at least 1");
        }
        if self.execution.mailbox_limit == 0 {
            return bad("`mailbox_limit` must be at least 1");
        }
        if timers.scan_ms == 0 || timers.scanner_renew_ms == 0 || timers.rewake_ms == 0 {
            return bad("each time in `timer_scan` must be at least a millisecond");
        }
        if timers.scanner_expiry_ms <= timers.scanner_renew_ms {
            return bad("`TimerScan::scanner_expiry` must be longer than `scanner_renew`");
        }
        if timers.rewake_cap_ms < timers.rewake_ms {
            return bad("`TimerScan::rewake_cap` must not be less than `rewake`");
        }
        if self.storage.max_db_bytes == 0
            || self.storage.snapshot_files == 0
            || self.storage.snapshot_bytes == 0
        {
            return bad("each value in `storage` must be at least 1");
        }
        if threads.control == 0
            || threads.files == 0
            || threads.handlers == 0
            || threads.commit == 0
            || threads.restore == 0
        {
            return bad("each group in `threads` must have at least one thread");
        }
        Ok(())
    }
    /// The state version of each actor type, which is what the ownership record's check will read.
    #[must_use]
    pub fn state_versions(&self) -> BTreeMap<&'static str, u32> {
        self.types
            .iter()
            .map(|(name, entry)| (*name, entry.state_version))
            .collect()
    }
    /// The checks a start makes. A compiler sees one list at a time and cannot see these.
    ///
    /// # Errors
    /// Two actor types declare one name, or two items on one list have one name.
    pub fn check(&self) -> Result<(), StartError> {
        let mut names: BTreeMap<&str, &str> = BTreeMap::new();
        for (name, entry) in &self.types {
            if let Some(first) = names.insert(name, entry.rust_type) {
                return Err(StartError::TwoTypesOneName {
                    name: (*name).to_owned(),
                    types: (first.to_owned(), entry.rust_type.to_owned()),
                });
            }
            let mut tags = BTreeSet::new();
            for tag in &entry.tags {
                if !tags.insert(tag) {
                    return Err(StartError::TwoItemsOneName {
                        actor: (*name).to_owned(),
                        tag: tag.clone(),
                    });
                }
            }
        }
        Ok(())
    }
    /// What every context on a node reaches: the values the author provided, with the table of actor types among them. A
    /// harness that runs `Dispatch` by itself starts from this.
    ///
    /// # Errors
    /// A check failed.
    #[doc(hidden)]
    pub fn into_shared(mut self) -> Result<Shared, StartError> {
        Ok(self.shared_values()?.0)
    }
    fn shared_values(&mut self) -> Result<(Shared, Arc<Table>), StartError> {
        self.check()?;
        let mut table = self.table.take().unwrap_or_else(Table::new);
        let limit = self
            .messaging
            .as_ref()
            .map(|messaging| messaging.config.max_message_bytes)
            .or(self.message_limit);
        if let Some(limit) = limit {
            table.set_message_limit(limit);
        }
        let table = Arc::new(table);
        let mut deps = std::mem::take(&mut self.deps);
        deps.provide_arc(table.clone());
        Ok((Arc::new(deps), table))
    }
    /// Start the node. This blocks for the bucket's answers while it raises the boot number, so a node that cannot reach its
    /// bucket does not start. A start does not wait for the node's lease, so a call straight after one can end as never-ran.
    ///
    /// # Errors
    /// A check failed, a setting is missing, the bucket gave no boot number, or the node's threads or its port could not start.
    pub fn start(mut self) -> Result<System, StartError> {
        self.check_settings()?;
        let (shared, table) = self.shared_values()?;
        let node_number = self.node.ok_or(StartError::Missing("`node`"))?;
        let bucket = self.bucket.ok_or(StartError::Missing("`bucket`"))?;
        let mut messaging = self.messaging.ok_or(StartError::Missing("`messaging`"))?;
        let dir = self.data_dir.ok_or(StartError::Missing("`data_dir`"))?;
        let root = dir
            .to_str()
            .ok_or_else(|| StartError::Io(format!("{} is not text", dir.display())))?
            .to_owned();
        let address = messaging
            .listener
            .local_addr()
            .map_err(|e| StartError::Io(e.to_string()))?
            .to_string();
        if let Some(limit) = self.loaded_limit {
            messaging.config.loaded_limit = limit;
        }
        let config = messaging.config;
        // The S3 client turns on a second provider of cryptography, and the transport needs one chosen.
        net::use_ring();
        // Last of what can fail for a reason the operator can fix before anything runs, so a bad setting spends no number.
        let process = Process {
            node: node_number,
            boot: raise_boot(&bucket, node_number)?,
        };
        let options = Options {
            process,
            address,
            root,
            execution: self.execution,
            storage: self.storage,
            threads: self.threads,
            record: false,
            shared,
        };
        let mut runtime = Runtime::<Dispatch>::start_with_messaging(options, bucket, messaging)
            .map_err(|e| StartError::Io(e.to_string()))?;
        let events = runtime
            .take_events()
            .ok_or_else(|| StartError::Io("the node's events are already taken".to_owned()))?;
        let node = Arc::new(Node {
            runtime: Mutex::new(Some(runtime)),
            calls: Mutex::new(BTreeMap::new()),
            next_call: AtomicU64::new(0),
            requests: Mutex::new(Requests::new(
                config.max_message_bytes,
                config.handler_budget_ms,
            )),
            budget_ms: config.handler_budget_ms,
            table,
            process,
            life: watch::channel(Life::Starting).0,
        });
        let watching = Arc::downgrade(&node);
        spawn::thread(format!("temperd-system-{}", process.node), move || {
            take_events(&events, &watching);
        })
        .map_err(|e| StartError::Io(e.to_string()))?;
        eprintln!(
            "temperd: node {} boot {} started",
            process.node, process.boot
        );
        Ok(System { node })
    }
}

/// Raise this node's counter in the bucket, on a thread of its own, because a caller may be on a runtime already. Its runtime
/// is gone before this returns, so the bucket's client holds no connection to a runtime nothing polls.
fn raise_boot(bucket: &Arc<dyn ObjectStore>, node: u64) -> Result<u64, StartError> {
    let (answer, answered) = mpsc::channel();
    let bucket = Arc::clone(bucket);
    spawn::thread(format!("temperd-boot-{node}"), move || {
        let raised = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| StartError::Io(e.to_string()))
            .and_then(|runtime| runtime.block_on(raise(bucket.as_ref(), node)));
        let _ = answer.send(raised);
    })
    .map_err(|e| StartError::Io(e.to_string()))?;
    answered
        .recv()
        .map_err(|_| StartError::Io("the thread that asks the bucket stopped".to_owned()))?
}

/// Carry out what `Raise` asks. Its requests have the limit a node's own requests have, and it waits as they do before a retry.
async fn raise(bucket: &dyn ObjectStore, node: u64) -> Result<u64, StartError> {
    let limit = Duration::from_millis(REQUEST_MS);
    let mut raise = Raise::new(node);
    let mut operation = raise.read();
    loop {
        let response = tokio::time::timeout(limit, bucket.execute(&operation))
            .await
            .unwrap_or_else(|_| Response::Failed(format!("no answer within {limit:?}")));
        let retrying = matches!(
            response,
            Response::Failed(_) | Response::Conflict | Response::Contended
        );
        match raise.step(response) {
            Next::Send(next) => operation = next,
            Next::Boot(boot) => return Ok(boot),
            Next::Failed(why) => return Err(StartError::NoBootNumber(why)),
        }
        if retrying {
            tokio::time::sleep(Duration::from_millis(RETRY_MS)).await;
        }
    }
}

/// Take what the node reports, until it stops. The channel closes with the runtime, so this holds no strong reference to it.
fn take_events(events: &Receiver<Event>, node: &Weak<Node>) {
    while let Ok(event) = events.recv() {
        let Some(node) = node.upgrade() else {
            return;
        };
        let stopped = match &event {
            Event::Stopped(why) => Some(why.clone()),
            _ => None,
        };
        node.take(event);
        if let Some(why) = stopped {
            // The core thread has gone by now, so all it had to say is here, and no other answer is coming.
            while let Ok(event) = events.try_recv() {
                node.take(event);
            }
            node.end_waiting_calls();
            node.tell_of_stop(why);
        }
    }
}

/// Where a call's ending goes.
type Waiting = oneshot::Sender<Result<Vec<u8>, SendError>>;

/// What a `System` and its references share.
pub(crate) struct Node {
    /// `Runtime` holds a `Receiver` even after its events are taken, so it cannot be shared bare. `call` only queues. It is
    /// gone once the node has stopped.
    runtime: Mutex<Option<Runtime<Dispatch>>>,
    calls: Mutex<BTreeMap<u64, Waiting>>,
    next_call: AtomicU64,
    requests: Mutex<Requests>,
    budget_ms: u64,
    table: Arc<Table>,
    process: Process,
    life: watch::Sender<Life>,
}

impl fmt::Debug for Node {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Node").finish_non_exhaustive()
    }
}

impl Node {
    /// False if the node has stopped, and nothing will come of this.
    fn input(&self, input: Input) -> bool {
        let runtime = self.runtime.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(runtime) = runtime.as_ref() {
            runtime.call(input);
        }
        runtime.is_some()
    }
    /// The node has let go of everything and will not run again. Its threads and its port go too. A port left open answers each
    /// peer that it is shutting down, and a peer with a connection to this node number keeps using it, even once the lease names
    /// the process that replaced this one.
    fn stopped(&self) {
        let runtime = self
            .runtime
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        drop(runtime);
    }
    /// A call with no answer coming may have run. Dropping its sender says so.
    fn end_waiting_calls(&self) {
        self.calls
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }
    fn tell_of_stop(&self, reason: String) {
        self.life.send_replace(Life::Stopped(Stopped {
            node: self.process.node,
            boot: self.process.boot,
            reason,
        }));
    }
    fn requests(&self) -> std::sync::MutexGuard<'_, Requests> {
        self.requests.lock().unwrap_or_else(PoisonError::into_inner)
    }
    fn take(&self, event: Event) {
        let finished = match event {
            Event::Finished { call, result } if Requests::owns(call) => {
                requests::Event::ResponseEnded { call, result }
            }
            Event::Finished { call, result } => {
                let waiting = self
                    .calls
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .remove(&call);
                // A caller that dropped its future no longer wants this.
                if let Some(waiting) = waiting {
                    let _ = waiting.send(result);
                }
                return;
            }
            Event::DeliveryEnded {
                from,
                message,
                kept,
                result,
            } => requests::Event::Ended {
                from,
                message,
                kept,
                result,
            },
            Event::LeaseReady => {
                self.life.send_replace(Life::Ready);
                return;
            }
            Event::Stopped(why) => {
                eprintln!(
                    "temperd: node {} boot {} stopped: {why}",
                    self.process.node, self.process.boot
                );
                self.stopped();
                return;
            }
            // Under Messaging the router takes what Execution says of a message, and nothing here waits for a handoff.
            _ => return,
        };
        let effects = self.requests().step(finished);
        for effect in effects {
            if let Effect::Respond {
                call,
                to,
                body,
                budget_ms,
            } = effect
            {
                let _ = self.input(send_with_budget(call, to, body, None, budget_ms));
            }
            // The rest are in the core's counts, and no crate here has a logger.
        }
    }
    /// Send a body and wait for how it ended. The node dropping its side before an answer says only that a handler may have run.
    async fn call(&self, input: impl FnOnce(u64) -> Input) -> Result<Vec<u8>, SendError> {
        let call = self.next_call.fetch_add(1, Ordering::Relaxed);
        let (done, answer) = oneshot::channel();
        self.calls
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(call, done);
        if !self.input(input(call)) {
            self.calls
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(&call);
            return Err(SendError::NeverRan(NeverRan::Refused(
                RefuseReason::ShuttingDown,
            )));
        }
        answer
            .await
            .unwrap_or_else(|_| Err(SendError::Unknown("the node stopped".to_owned())))
    }
}

/// A running node, seen from application code. Clones and the references it hands out share the node, and dropping the last
/// of them stops it.
#[derive(Debug, Clone)]
pub struct System {
    node: Arc<Node>,
}

impl System {
    /// Set up a node.
    #[must_use]
    pub fn builder() -> Builder {
        Builder::default()
    }
    /// The address of an actor, by its key, which can take calls through this node.
    #[must_use]
    pub fn actor<A: Registered>(&self, key: &str) -> ActorRef<A> {
        ActorRef::through(key, self.node.clone())
    }
    /// This run's boot number, which the bucket gave it. It rises with each start of this node number.
    #[must_use]
    pub fn boot(&self) -> u64 {
        self.node.process.boot
    }
    /// Start a planned handoff of every actor on this node.
    pub fn shutdown(&self) {
        if let Some(runtime) = self
            .node
            .runtime
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
        {
            runtime.shutdown();
        }
    }
    /// Wait for this node to stop by itself, and say why. If it already has, this returns at once. It never returns for a node that
    /// keeps running, or for a planned [`shutdown`](Self::shutdown).
    ///
    /// ```text
    /// let stopped = system.stopped().await;
    /// eprintln!("{stopped}");
    /// std::process::exit(3);
    /// ```
    pub async fn stopped(&self) -> Stopped {
        match self
            .life_past(|life| matches!(life, Life::Stopped(_)))
            .await
        {
            Life::Stopped(stopped) => stopped,
            Life::Starting | Life::Ready => unreachable!("it waited for a stop"),
        }
    }
    /// Wait for this node to hold its lease, so that it takes messages and other nodes can find it. `start` returns before that. If
    /// the node stops first, or has stopped since, this says why. It says nothing of any other node, so a call to an actor on
    /// another node can still end as never-ran while that node starts.
    ///
    /// ```text
    /// let system = builder.start()?;
    /// system.ready().await?;
    /// ```
    ///
    /// # Errors
    ///
    /// Why the node stopped.
    pub async fn ready(&self) -> Result<(), Stopped> {
        match self.life_past(|life| !matches!(life, Life::Starting)).await {
            Life::Stopped(stopped) => Err(stopped),
            Life::Starting | Life::Ready => Ok(()),
        }
    }
    async fn life_past(&self, done: impl FnMut(&Life) -> bool) -> Life {
        let mut life = self.node.life.subscribe();
        // The node holds the sender, and this holds the node.
        life.wait_for(done)
            .await
            .expect("this System holds the sender")
            .clone()
    }
    /// What has happened to this node's requests and their `Response`s. A lost `Response` leaves no other trace.
    #[must_use]
    pub fn request_counts(&self) -> requests::Counts {
        self.node.requests().counts()
    }
    /// Frames that reached this node with a name it has no handler for.
    #[must_use]
    pub fn unknown_names(&self) -> UnknownNames {
        self.node.table.unknown_names()
    }
}

/// A call that has not been sent. Nothing leaves until it is first polled, so a future that is never polled sends nothing.
#[derive(Debug)]
#[must_use = "a call sends nothing until it is awaited"]
pub struct Call<M: Message> {
    node: Option<Arc<Node>>,
    actor_type: &'static str,
    address: String,
    address_fits: bool,
    message: M,
    timeout: Option<Duration>,
    retrying: bool,
    reply: PhantomData<fn() -> M::Reply>,
}

impl<M: Message> Call<M> {
    pub(crate) const fn new(
        node: Option<Arc<Node>>,
        actor_type: &'static str,
        address: String,
        address_fits: bool,
        message: M,
    ) -> Self {
        Self {
            node,
            actor_type,
            address,
            address_fits,
            message,
            timeout: None,
            retrying: false,
            reply: PhantomData,
        }
    }
    /// Stop waiting after this long, which ends with `TimedOut`, and the message may still run. If Messaging can prove no
    /// attempt left, it ends with `NeverRan`.
    pub const fn timeout(mut self, wait: Duration) -> Self {
        self.timeout = Some(wait);
        self
    }
    /// Keep trying through never-ran reasons that can clear up, within Messaging's budget.
    pub const fn retrying(mut self) -> Self {
        self.retrying = true;
        self
    }
}

const fn millis(wait: Duration) -> u64 {
    let ms = wait.as_millis();
    if ms > u64::MAX as u128 {
        u64::MAX
    } else {
        ms as u64
    }
}

impl<M: Message + Delivery> IntoFuture for Call<M> {
    type Output = Result<M::Reply, CallError>;
    type IntoFuture = Pin<Box<dyn Future<Output = Self::Output> + Send>>;
    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move {
            let Some(node) = self.node else {
                return Err(CallError::NotRegistered(format!(
                    "{}: this reference came from no `System`, and a handler uses `Ctx::send` or `Ctx::request`",
                    self.address
                )));
            };
            if !node.table.runs(self.actor_type) {
                return Err(CallError::NotRegistered(self.actor_type.to_owned()));
            }
            if !self.address_fits {
                return Err(CallError::NeverRan(NeverRan::TooLarge));
            }
            let body = crate::frame::encode(&<M as Delivery>::tag(), &self.message.encode_to_vec())
                .map_err(|_| CallError::NeverRan(NeverRan::TooLarge))?;
            let limit_ms = M::LIMIT.map(millis);
            let wait_ms = self.timeout.map(millis);
            let retry_ms = self.retrying.then_some(node.budget_ms);
            let address = self.address;
            let ended = node
                .call(|call| Input::Send {
                    call,
                    actor: address,
                    body,
                    limit_ms,
                    wait_ms,
                    has_caller: true,
                    retry_ms,
                })
                .await;
            read_ending::<M>(ended)
        })
    }
}

/// What application code hears of how a call ended, here and in a harness that runs its own nodes.
///
/// # Errors
/// The call did not end with a reply of its type.
#[doc(hidden)]
pub fn read_ending<M: Message>(ended: Result<Vec<u8>, SendError>) -> Result<M::Reply, CallError> {
    match ended {
        Ok(reply) => {
            M::Reply::decode(reply.as_slice()).map_err(|e| CallError::BadReply(e.to_string()))
        }
        Err(SendError::Unknown(why)) if why == CALLER_LIMIT => Err(CallError::TimedOut),
        Err(error) => Err(error.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a_node() -> Arc<Node> {
        Arc::new(Node {
            runtime: Mutex::new(None),
            calls: Mutex::new(BTreeMap::new()),
            next_call: AtomicU64::new(0),
            requests: Mutex::new(Requests::new(1_024, 1_000)),
            budget_ms: 1_000,
            table: Arc::new(Table::new()),
            process: Process { node: 7, boot: 3 },
            life: watch::channel(Life::Starting).0,
        })
    }
    /// A call that went to a core that has gone, which only the thread that takes a node's events can end.
    fn a_waiting_call(node: &Node, call: u64) -> oneshot::Receiver<Result<Vec<u8>, SendError>> {
        let (done, answer) = oneshot::channel();
        node.calls.lock().unwrap().insert(call, done);
        answer
    }
    /// What the thread that takes a node's events does with these, and it ends when they do.
    fn take_all(node: &Arc<Node>, reported: Vec<Event>) {
        let (report, events) = mpsc::channel();
        for event in reported {
            report.send(event).unwrap();
        }
        drop(report);
        take_events(&events, &Arc::downgrade(node));
    }

    /// `Runtime::call` drops a call to a core that has gone without a word, so a call that comes after the core failed what it held,
    /// and before the node has closed, has nobody to answer it. It may not wait forever, and it can't say it never ran.
    #[test]
    fn a_call_nothing_will_answer_ends_when_the_node_stops() {
        let node = a_node();
        let mut unanswered = a_waiting_call(&node, 1);
        take_all(&node, vec![Event::Stopped("lease expired".to_owned())]);
        assert_eq!(
            unanswered.try_recv(),
            Err(oneshot::error::TryRecvError::Closed)
        );
        assert!(node.calls.lock().unwrap().is_empty());
    }

    /// What the core said before it went comes first, because it knows more than a dropped call does: this one never ran.
    #[test]
    fn a_call_the_core_answered_keeps_its_answer_when_the_node_stops() {
        let node = a_node();
        let mut answered = a_waiting_call(&node, 1);
        let mut unanswered = a_waiting_call(&node, 2);
        let never_ran = Err(SendError::NeverRan(NeverRan::Refused(
            RefuseReason::ShuttingDown,
        )));
        take_all(
            &node,
            vec![
                Event::Stopped("lease expired".to_owned()),
                Event::Finished {
                    call: 1,
                    result: never_ran.clone(),
                },
            ],
        );
        assert_eq!(answered.try_recv(), Ok(never_ran));
        assert_eq!(
            unanswered.try_recv(),
            Err(oneshot::error::TryRecvError::Closed)
        );
    }

    /// An application hears each way a node can stop in the node's own words, once its calls have ended. Real threads drive the
    /// stops they can reach, and the simulator the two that a real node's timer would get to first. Both end in this event.
    #[test]
    fn an_application_hears_each_reason_a_node_stops_for() {
        for reason in [
            "lease expired",
            "lease response arrived after expiry",
            "lease revision exhausted",
            "could not establish the node lease",
            "the lease record names another node",
            "S3 startup conditional-write probe failed",
        ] {
            let node = a_node();
            let mut unanswered = a_waiting_call(&node, 1);
            take_all(&node, vec![Event::Stopped(reason.to_owned())]);
            let system = System { node };
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_time()
                .build()
                .unwrap();
            let soon = Duration::from_secs(5);
            let expected = Stopped {
                node: 7,
                boot: 3,
                reason: reason.to_owned(),
            };
            let heard =
                runtime.block_on(async { tokio::time::timeout(soon, system.stopped()).await });
            assert_eq!(heard, Ok(expected.clone()), "{reason}");
            let ready =
                runtime.block_on(async { tokio::time::timeout(soon, system.ready()).await });
            assert_eq!(ready, Ok(Err(expected)), "{reason}");
            assert_eq!(
                unanswered.try_recv(),
                Err(oneshot::error::TryRecvError::Closed)
            );
        }
    }

    /// What a node runs with when the author says nothing is what production runs with.
    #[test]
    fn the_defaults_are_productions() {
        let builder = System::builder();
        assert_eq!(builder.execution, ExecutionConfig::default());
        assert_eq!(builder.storage, temperd_storage::Config::default());
        assert_eq!(
            format!("{:?}", builder.threads),
            format!("{:?}", Threads::default())
        );
        assert_eq!(builder.loaded_limit, None);

        let same = System::builder()
            .timer_scan(TimerScan::default())
            .storage(Storage::default());
        assert_eq!(same.execution, ExecutionConfig::default());
        assert_eq!(same.storage, temperd_storage::Config::default());
        assert!(same.check_settings().is_ok());
    }

    #[test]
    fn a_setting_changes_only_what_it_names() {
        let builder = System::builder()
            .idle_after(Duration::from_secs(9))
            .mailbox_limit(5)
            .max_loaded_actors(6)
            .timer_scan(TimerScan {
                every: Duration::from_secs(1),
                scanner_renew: Duration::from_secs(2),
                scanner_expiry: Duration::from_secs(3),
                rewake: Duration::from_secs(4),
                rewake_cap: Duration::from_secs(5),
            })
            .storage(Storage {
                max_actor_bytes: 7,
                snapshot_after_files: 8,
                snapshot_after_bytes: 9,
            });
        let defaults = ExecutionConfig::default();
        assert_eq!(
            builder.execution,
            ExecutionConfig {
                idle_ms: 9_000,
                mailbox_limit: 5,
                loaded_limit: 6,
                timers: temperd_timers::Config {
                    scan_ms: 1_000,
                    scanner_renew_ms: 2_000,
                    scanner_expiry_ms: 3_000,
                    rewake_ms: 4_000,
                    rewake_cap_ms: 5_000,
                    ..defaults.timers
                },
                ..defaults
            }
        );
        assert_eq!(builder.loaded_limit, Some(6));
        assert_eq!(
            builder.storage,
            temperd_storage::Config {
                max_db_bytes: 7,
                snapshot_files: 8,
                snapshot_bytes: 9,
                ..temperd_storage::Config::default()
            }
        );
    }

    #[test]
    fn a_setting_a_node_cannot_run_with_says_which() {
        let tiny = Duration::from_micros(10);
        let scan = TimerScan::default();
        let cases = [
            (System::builder().idle_after(tiny), "idle_after"),
            (System::builder().max_loaded_actors(0), "max_loaded_actors"),
            (System::builder().mailbox_limit(0), "mailbox_limit"),
            (
                System::builder().timer_scan(TimerScan {
                    every: tiny,
                    ..scan
                }),
                "timer_scan",
            ),
            (
                System::builder().timer_scan(TimerScan {
                    scanner_expiry: scan.scanner_renew,
                    ..scan
                }),
                "scanner_expiry",
            ),
            (
                System::builder().timer_scan(TimerScan {
                    rewake_cap: Duration::from_millis(1),
                    ..scan
                }),
                "rewake_cap",
            ),
            (
                System::builder().storage(Storage {
                    max_actor_bytes: 0,
                    ..Storage::default()
                }),
                "storage",
            ),
            (
                System::builder().threads(Threads {
                    handlers: 0,
                    ..Threads::default()
                }),
                "threads",
            ),
        ];
        for (builder, name) in cases {
            let error = builder.start().unwrap_err();
            assert!(
                matches!(&error, StartError::BadSetting(why) if why.contains(name)),
                "{name}: {error:?}"
            );
        }
    }
}
