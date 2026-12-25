//! One node as a program runs it, on plain settings: what that program would otherwise have to
//! say in threads, channels and a clock, kept here where those belong.
//!
//! [`Node::start`] makes a real [`Runtime`] on a real store and real disk and takes its events, and
//! [`Node::ask`] sends one message and waits for how it ended. A refused message never reached a
//! handler, so it goes again until its time is up. Nothing else is sent twice, since a handler may
//! have run.
use std::collections::BTreeMap;
use std::future::{Future, poll_fn};
use std::io;
use std::net::TcpListener;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll, Wake, Waker};
use std::time::Duration;
use temperd_execution::Config;
use temperd_execution::actor::Actor;
use temperd_execution::core::View;
use temperd_execution::facts::{self, Looked, NodeReads, WithFiles, Woken};
use temperd_messaging::SendError;
use temperd_messaging::retry::send_with_budget;
use temperd_ownership::boot::{Next, Raise};
use temperd_ownership::store::{ObjectStore, Operation, Response};
use temperd_ownership::{Now, Process, REQUEST_MS, RETRY_MS};
use temperd_s3::{Bucket, PlainSettings};
use temperd_storage::names::{Listed, Listing};
use tokio::runtime::Handle;

use crate::{Event, Failure, MessagingOptions, Options, Runtime, Threads, Tls, said, spawn};
use temperd_execution::FailureKind;

/// How long one ask waits, its goes again included, and how long past that its caller waits to hear so: the budget its
/// send goes with, defined beside that send in `temperd_messaging::retry`, so there is one of each.
pub use temperd_messaging::retry::{ASK_WITHIN_MS, HEAR_ITS_END_MS};
/// How long at most a thread that holds a wait's steps waits before it looks again, if nothing it waits on wakes it.
const TURN_AGAIN_MS: u64 = 200;

/// All a node is started on.
#[derive(Clone, Debug)]
pub struct NodeSettings {
    pub node: u64,
    /// The directory that holds each actor's files.
    pub root: String,
    /// The S3 bucket that is this node's store, the one [`ObjectStore`] a node here starts on.
    pub bucket_endpoint: String,
    pub bucket_name: String,
    pub bucket_keys: PlainSettings,
    /// How often this node, if it is the elected scanner, lists what is due.
    pub scan_ms: u64,
    /// How it takes part in Messaging, which carries what an actor's handler sends, to whichever node holds its receiver.
    pub messaging: NodeMessaging,
    /// The most files its program holds open beside its actors' stores and its bucket's connections: its other
    /// connections, its logs, what it keeps for its apps. The rest of what the process may open is its actors', and it
    /// keeps no more loaded than those hold (`temperd_execution::Config::of_a_node_holding`, v2's own patch, W-kernel-a).
    pub files_beside_actors: u64,
    /// The most requests its bucket client has out at once. Past it a request waits for one to end, so the client,
    /// which opens a connection only when none it holds is free, never holds more connections than this (v2's own
    /// patch, W-kernel-a).
    pub bucket_requests_at_once: u64,
    /// The most bytes each actor's database may hold ([`temperd_storage::Config::max_db_bytes`]), with its reason where
    /// the program that starts the node keeps its limits (v2's own patch, W-db-cap).
    pub actor_database_bytes: u64,
    /// SQLite's own cap on each actor's database ([`temperd_storage::Config::sqlite_max_db_bytes`]), past the one
    /// above, with its reason there too (v2's own patch, t-v2-actor-at-its-cap-stops).
    pub sqlite_database_bytes: u64,
}

/// The node's bucket, with at most so many requests out at once: each holds a connection, a file of the process's
/// table that the node's actors' stores share.
#[derive(Debug)]
struct AtMost {
    bucket: Arc<dyn ObjectStore>,
    room: tokio::sync::Semaphore,
}

impl ObjectStore for AtMost {
    fn execute<'a>(&'a self, op: &'a Operation) -> temperd_ownership::store::Answer<'a> {
        Box::pin(async move {
            // The semaphore is never closed, so this wait ends only with room.
            let Ok(_room) = self.room.acquire().await else {
                return Response::Failed("the bucket's room for requests was closed".into());
            };
            self.bucket.execute(op).await
        })
    }
}

/// How a node reaches the others and they it: over mutual TLS, under its operator's own authority.
#[derive(Clone, Debug)]
pub struct NodeMessaging {
    /// Where it takes their calls, which its lease tells them. A port alone is that port on loopback.
    pub listen: String,
    /// The PEM files that prove it: the operator's authority, the only one it trusts, and its own certificate and key.
    pub authority: Vec<u8>,
    pub certificate: Vec<u8>,
    pub key: Vec<u8>,
}

/// How an ask ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asked {
    /// Its handler's reply, past the reply's check.
    Replied(Vec<u8>),
    /// Its handler failed, and the actor is as it was.
    HandlerFailed,
    /// It never reached a handler, for as long as it was tried.
    NeverRan,
    /// The node lost sight of it, so a handler may have run.
    MayHaveRun,
}

/// What is open on one actor of a node, and how an actor stands in the store: the node's facts, whose rules are
/// `temperd_execution::facts`'s (v2's own patch, decision 188).
pub use temperd_execution::facts::OpenWork;
pub use temperd_storage::db::Pages;

/// The path of this under that directory, for what a program keeps beside its node.
#[must_use]
pub fn file_under(directory: &str, names: &[&str]) -> String {
    let mut path = std::path::PathBuf::from(directory);
    path.extend(names);
    path.to_string_lossy().into_owned()
}

/// One value any thread of a program may read, as its last writer left it, and a clone is the same one.
#[derive(Debug)]
pub struct Latest<T>(Arc<Mutex<Option<T>>>);

impl<T> Clone for Latest<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> Default for Latest<T> {
    fn default() -> Self {
        Self(Arc::default())
    }
}

impl<T: Clone> Latest<T> {
    #[must_use]
    pub fn read(&self) -> Option<T> {
        held(&self.0).clone()
    }
    pub fn write(&self, value: T) {
        *held(&self.0) = Some(value);
    }
    /// Reads and writes it as one step, so no other thread's write comes between.
    pub fn change<R>(&self, change: impl FnOnce(&mut Option<T>) -> R) -> R {
        change(&mut held(&self.0))
    }
}

impl<T: Default> Latest<T> {
    /// Reads and writes it as one step, as its default until something is written, so no other thread's write comes
    /// between. A value no thread clones out, such as a map that is reached one entry at a time, is kept so.
    pub fn with<R>(&self, change: impl FnOnce(&mut T) -> R) -> R {
        change(held(&self.0).get_or_insert_with(T::default))
    }
    /// The same, but if a thread panicked while it held it, nothing is read or written and this is `None`.
    pub fn with_unbroken<R>(&self, change: impl FnOnce(&mut T) -> R) -> Option<R> {
        let mut held = self.0.lock().ok()?;
        Some(change(held.get_or_insert_with(T::default)))
    }
}

/// What came of one send.
type Heard = Result<Vec<u8>, SendError>;

type Waiting = Arc<Mutex<BTreeMap<u64, Sender<Heard>>>>;

/// A commit this node confirmed: of this actor, which it holds under this epoch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Confirmed {
    pub actor: String,
    pub epoch: u64,
    /// What the run behind the commit noted (`Actor::told`), told once and only once it is confirmed.
    pub notes: Vec<Vec<u8>>,
    /// When its run started, returned, asked to commit, committed and was confirmed (wall-clock ms).
    pub times: temperd_execution::core::CommitTimes,
    /// Its actor's database's pages and the most it may hold, after its last commit here: none if none said.
    pub pages: Option<Pages>,
}

/// What a failure of a start or of its store came to, as a node's program may read it: the store's own kind, and what
/// it said.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartFailed {
    pub kind: FailedAs,
    pub said: String,
}

/// Which kind of failure it was: a stored file that does not read as one, a disk that refused, a database at its size
/// cap, or anything else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailedAs {
    FileUnreadable,
    DiskRefused,
    AtItsCap,
    Other,
}

impl StartFailed {
    fn of(failure: &Failure) -> Self {
        let kind = match failure.kind {
            FailureKind::FileUnreadable => FailedAs::FileUnreadable,
            FailureKind::DiskRefused => FailedAs::DiskRefused,
            FailureKind::AtItsCap => FailedAs::AtItsCap,
            FailureKind::Other => FailedAs::Other,
        };
        Self {
            kind,
            said: failure.said.clone(),
        }
    }
}

/// How one start of an actor on this node ended, as a node's program hears it: what its activation hook said, or why
/// there is no instance, or that the store gave up on it under that epoch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartHeard {
    Ended {
        actor: String,
        epoch: u64,
        ended: Result<Vec<u8>, StartFailed>,
    },
    StoreFailed {
        actor: String,
        epoch: u64,
        reason: StartFailed,
    },
    /// This node holds the actor no more: it closed its activation under this epoch, or handed it to another node,
    /// which the runtime tells with no epoch.
    Unloaded { actor: String, epoch: Option<u64> },
}

/// How this node holds one actor it has a place for, as its program may read it of the runtime's view: the epoch of
/// its activation here if it has one, whether that activation serves, and whether its activation hook is running.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActorHeld {
    pub actor: String,
    pub epoch: Option<u64>,
    pub serving: bool,
    pub in_its_hook: bool,
}

/// Who hears how each start ended and each unload, handed to the node as it starts, so none goes before it can hear.
type StartHearing = Arc<Mutex<Option<Box<dyn FnMut(StartHeard) + Send>>>>;

/// What a node's work off any handler is told.
enum Told {
    Commit(Confirmed),
    /// Something it waits on has come.
    Turn,
}

type Telling = Arc<Mutex<Option<Sender<Told>>>>;

/// Wakes a node's work off any handler. At most one turn waits to be told at a time: a wake while one waits says
/// nothing the turn it asked for won't see, so thousands of wakes never queue thousands of sweeps ahead of a commit.
struct Turns {
    tell: Sender<Told>,
    queued: AtomicBool,
}

impl Wake for Turns {
    fn wake(self: Arc<Self>) {
        self.wake_by_ref();
    }
    fn wake_by_ref(self: &Arc<Self>) {
        if !self.queued.swap(true, Ordering::AcqRel) {
            let _ = self.tell.send(Told::Turn);
        }
    }
}

fn held<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A running node, as what asks it sees it. Any thread may ask, and a clone is the same node.
pub struct Node<A: Actor>(Arc<Running<A>>);

impl<A: Actor> std::fmt::Debug for Node<A> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Node").finish_non_exhaustive()
    }
}

impl<A: Actor> Clone for Node<A> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

struct Running<A: Actor> {
    runtime: Mutex<Runtime<A>>,
    waiting: Waiting,
    telling: Telling,
    next: AtomicU64,
    /// What its actors' code starts with, which a request handler reads as well.
    given: Arc<A::Given>,
    /// The store the runtime holds, which an actor listing asks.
    store: Arc<dyn ObjectStore>,
    /// The node's own pool, where an actor listing runs while the thread that asks waits. A runtime of
    /// its own here, on the same client, left a connection it opened with nobody to drive it once the
    /// listing was over, and the node's next store call that took it never heard back.
    listing: Handle,
    /// The actors this node has seen a file of, by the rule a simulated node's request handler keeps too, and which its events
    /// thread marks for each commit the node confirms.
    with_files: Arc<Mutex<WithFiles>>,
    /// How the latest wake of each actor it holds went, which its events thread keeps.
    woken: Arc<Mutex<Woken>>,
    /// This start of the node, as its owner records name it.
    life: Process,
    /// The number the last look at every actor was asked under, and that look while it is unanswered.
    looking: Mutex<Looking>,
}

/// The number the last look at every actor was asked under, and that look while it is unanswered.
type Looking = (u64, Option<Receiver<BTreeMap<String, View>>>);

/// A node that stopped holds nothing and never will again, so its process goes, for whatever
/// restarts it to start a new one.
fn hear_events(
    events: &Receiver<Event>,
    waiting: &Waiting,
    telling: &Telling,
    starts: &StartHearing,
    (with_files, woken): (&Mutex<WithFiles>, &Mutex<Woken>),
) {
    let tell_start = |heard: StartHeard| {
        if let Some(hear) = held(starts).as_mut() {
            hear(heard);
        }
    };
    while let Ok(event) = events.recv() {
        match event {
            Event::Confirmed {
                actor,
                epoch,
                notes,
                times,
                pages,
            } => {
                held(with_files).confirmed(&actor);
                if let Some(tell) = &*held(telling) {
                    let _ = tell.send(Told::Commit(Confirmed {
                        actor,
                        epoch,
                        notes,
                        times,
                        pages,
                    }));
                }
            }
            Event::Finished { call, result } => {
                if let Some(asker) = held(waiting).remove(&call) {
                    let _ = asker.send(result);
                }
            }
            Event::DeliveryEnded {
                from,
                message,
                result: Err(why),
                ..
            } => said::line(format_args!("message {message} from {from} ended: {why:?}")),
            Event::Stopped(reason) => {
                said::line(format_args!("stopped: {reason}"));
                std::process::exit(1);
            }
            Event::StoreFailed {
                actor,
                epoch,
                reason,
            } => {
                said::line(format_args!("the store gave up on {actor}: {reason}"));
                tell_start(StartHeard::StoreFailed {
                    actor,
                    epoch,
                    reason: StartFailed::of(&reason),
                });
            }
            Event::StartEnded {
                actor,
                epoch,
                ended,
            } => {
                if let Err(why) = &ended {
                    said::line(format_args!("the start of {actor} failed: {why}"));
                }
                tell_start(StartHeard::Ended {
                    actor,
                    epoch,
                    ended: ended.map_err(|failure| StartFailed::of(&failure)),
                });
            }
            Event::Woke { actor, times, .. } => held(woken).woke(&actor, times),
            Event::HandedOff(actor) => {
                held(woken).unloaded(&actor);
                tell_start(StartHeard::Unloaded { actor, epoch: None });
            }
            Event::Unloaded { actor, epoch } => {
                held(woken).unloaded(&actor);
                tell_start(StartHeard::Unloaded {
                    actor,
                    epoch: Some(epoch),
                });
            }
            Event::LeaseReady
            | Event::Reply { .. }
            | Event::Refuse { .. }
            | Event::Deliver { .. }
            | Event::DeliveryEnded { .. } => {}
        }
    }
}

/// Carry out what `Raise` asks. Its requests have the limit a node's own requests have, and it waits as they do before a retry.
pub async fn raise_counter(bucket: &dyn ObjectStore, mut raise: Raise) -> Result<u64, String> {
    let limit = Duration::from_millis(REQUEST_MS);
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
            Next::Failed(why) => return Err(why),
        }
        if retrying {
            tokio::time::sleep(Duration::from_millis(RETRY_MS)).await;
        }
    }
}

/// Serve used wall milliseconds before the counter. Read the lease on every
/// start, including when a counter already exists from another entry point.
/// The lease CAS and boot fence protect the interval after this read.
fn serve_boot(store: Arc<dyn ObjectStore>, node: u64) -> io::Result<u64> {
    let (tx, rx) = mpsc::channel();
    spawn::thread(format!("temperd-boot-{node}"), move || {
        let raised = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .and_then(|rt| {
                rt.block_on(async {
                    raise_counter(store.as_ref(), Raise::above_lease(node))
                        .await
                        .map_err(io::Error::other)
                })
            });
        let _ = tx.send(raised);
    })?;
    rx.recv().map_err(io::Error::other)?
}

/// Messaging's port, as its operator named it. A port alone is on loopback.
fn bound(listen: &str) -> io::Result<TcpListener> {
    match listen.strip_prefix(':') {
        Some(port) => TcpListener::bind(format!("127.0.0.1:{port}")),
        None => TcpListener::bind(listen),
    }
}

/// How many files this process may hold open, its soft limit as `/proc/self/limits` says it, said on the node's first
/// line so whoever runs it can see it. Its actors' stores get what `beside` leaves (v2's own patch, W-kernel-a): a node
/// keeps no more actors loaded than those files hold, and one that would have none left does not start.
fn files_for_actors(beside: u64) -> io::Result<u64> {
    let limits = std::fs::read_to_string("/proc/self/limits")?;
    let line = limits
        .lines()
        .find(|line| line.starts_with("Max open files"))
        .ok_or_else(|| io::Error::other("/proc/self/limits says nothing of open files"))?;
    let words: Vec<&str> = line.split_whitespace().collect();
    said::line(format_args!("{}", words.join(" ")));
    let soft = match words.get(3) {
        Some(&"unlimited") => u64::MAX,
        Some(number) => number
            .parse()
            .map_err(|_| io::Error::other(format!("open files: {line}")))?,
        None => return Err(io::Error::other(format!("open files: {line}"))),
    };
    let for_actors = soft.saturating_sub(beside);
    if for_actors < temperd_storage::FILES_PER_LOADED_ACTOR {
        return Err(io::Error::other(format!(
            "this process may open {soft} files, and the node's own work holds up to {beside} of them, which leaves \
             fewer than one actor's {}",
            temperd_storage::FILES_PER_LOADED_ACTOR
        )));
    }
    Ok(for_actors)
}

impl<A: Actor> Node<A> {
    /// A node on a real S3 bucket as its store and real disk, whose actors' code starts with `given`. Each start is
    /// a new boot of its node, allocated by the store.
    pub fn start(settings: NodeSettings, given: A::Given) -> io::Result<Self> {
        Self::start_hearing(settings, given, None)
    }

    /// The same, with `hear` told how each start of an actor on this node ends, and each unload, from the node's first
    /// start on. It runs on the thread that hears the runtime's events, so it must neither wait nor panic: a wait holds
    /// every event behind it, and a panic ends that thread.
    pub fn start_hearing(
        settings: NodeSettings,
        given: A::Given,
        hear: Option<Box<dyn FnMut(StartHeard) + Send>>,
    ) -> io::Result<Self> {
        Self::start_configured(
            settings,
            given,
            hear,
            &crate::store_choice::StoreChoice::S3,
            crate::RuntimeFeatures::default(),
        )
    }

    /// Start on an explicitly selected store with optional runtime features.
    /// The same request and file limits apply to either store.
    pub fn start_configured(
        settings: NodeSettings,
        given: A::Given,
        hear: Option<Box<dyn FnMut(StartHeard) + Send>>,
        choice: &crate::store_choice::StoreChoice,
        features: crate::RuntimeFeatures,
    ) -> io::Result<Self> {
        said::node_starts();
        let beside = settings
            .files_beside_actors
            .saturating_add(settings.bucket_requests_at_once);
        let mut execution = Config::of_a_node_holding(files_for_actors(beside)?);
        said::line(format_args!(
            "keeps at most {} actors loaded",
            execution.loaded_limit
        ));
        execution.timers.scan_ms = settings.scan_ms;
        let listener = bound(&settings.messaging.listen)?;
        let address = listener.local_addr()?.to_string();
        let messaging = MessagingOptions::new(
            listener,
            Tls {
                authority: settings.messaging.authority,
                certificate: settings.messaging.certificate,
                key: settings.messaging.key,
            },
        );
        features.peer_transport.validate(&messaging.tls)?;
        let bucket = crate::store_choice::open_store(choice, || {
            Ok(Arc::new(Bucket::new(
                settings.bucket_keys,
                settings.bucket_name,
                Some(&settings.bucket_endpoint),
            )))
        })
        .map_err(io::Error::other)?;
        let store: Arc<dyn ObjectStore> = Arc::new(AtMost {
            bucket,
            room: tokio::sync::Semaphore::new(
                usize::try_from(settings.bucket_requests_at_once).unwrap_or(usize::MAX),
            ),
        });
        let options = Options {
            process: Process {
                node: settings.node,
                boot: serve_boot(Arc::clone(&store), settings.node)?,
            },
            address,
            root: settings.root,
            execution,
            storage: temperd_storage::Config {
                max_db_bytes: settings.actor_database_bytes,
                sqlite_max_db_bytes: settings.sqlite_database_bytes,
                ..temperd_storage::Config::default()
            },
            threads: Threads::default(),
            record: false,
            shared: Arc::new(()),
        };
        let (given, life) = (Arc::new(given), options.process);
        let mut runtime = Runtime::start_configured(
            options,
            Arc::clone(&store),
            given.clone(),
            messaging,
            features,
        )?;
        let listing = runtime.control_handle();
        let events = runtime
            .take_events()
            .ok_or_else(|| io::Error::other("a new node's events were taken"))?;
        let waiting = Waiting::default();
        let telling = Telling::default();
        let ended: StartHearing = Arc::new(Mutex::new(hear));
        let (hearing, tells) = (waiting.clone(), telling.clone());
        let with_files = Arc::new(Mutex::new(WithFiles::default()));
        let woken = Arc::new(Mutex::new(Woken::default()));
        let (marking, waking) = (Arc::clone(&with_files), Arc::clone(&woken));
        spawn::thread("node-events".to_owned(), move || {
            hear_events(&events, &hearing, &tells, &ended, (&marking, &waking));
        })?;
        Ok(Self(Arc::new(Running {
            runtime: Mutex::new(runtime),
            waiting,
            telling,
            next: AtomicU64::new(1),
            given,
            store,
            listing,
            with_files,
            woken,
            life,
            looking: Mutex::new((0, None)),
        })))
    }

    /// What this node's actors' code starts with.
    #[must_use]
    pub fn given(&self) -> &A::Given {
        &self.0.given
    }

    /// Whether this node has seen a file of this actor in its life, so [`Self::has_files`] would ask the store nothing.
    #[must_use]
    pub fn knows_files(&self, actor: &str) -> bool {
        held(&self.0.with_files).seen(actor)
    }

    /// Whether the store holds any file of this actor, read-only, for a request handler to ask before anything claims it, or
    /// nothing if the listing failed, which says nothing of what is there. A page the store failed to answer is asked
    /// again after the listing's wait, on this thread, which waits for it anyway.
    #[must_use]
    pub fn has_files(&self, actor: &str) -> Option<bool> {
        if held(&self.0.with_files).seen(actor) {
            return Some(true);
        }
        let mut listing = Listing::of(actor);
        let any = loop {
            let answer = self
                .0
                .listing
                .block_on(self.0.store.execute(&listing.next_ask()));
            match listing.heard(answer) {
                Listed::GoesOn => {}
                Listed::AskAgainAfter(ms) => Self::wait_ms(ms),
                Listed::Ended(ended) => break ended?,
            }
        };
        held(&self.0.with_files).listed(actor, any);
        Some(any)
    }

    /// How the latest wake of this actor went here, if this node holds it, for the one ask a request handler tells it under: the
    /// first to end whose time holds its claim (`Woken::told_within`). Telemetry reads it; nothing decides by it.
    #[must_use]
    pub fn woke(
        &self,
        actor: &str,
        within: (u64, u64),
    ) -> Option<temperd_execution::core::WakeTimes> {
        held(&self.0.woken).told_within(actor, within)
    }

    /// How this node holds each actor its runtime has a place for now, as the runtime's views say, or nothing if the
    /// runtime did not say within an ask's time: which is not that it holds none.
    #[must_use]
    pub fn actors_held(&self) -> Option<Vec<ActorHeld>> {
        let hears = held(&self.0.runtime).look();
        let views = hears
            .recv_timeout(Duration::from_millis(ASK_WITHIN_MS))
            .ok()?;
        Some(
            views
                .into_iter()
                .map(|(actor, view)| ActorHeld {
                    actor,
                    epoch: view.epoch(),
                    serving: view.serving(),
                    in_its_hook: view.in_its_hook(),
                })
                .collect(),
        )
    }

    /// Runs `work` off any handler, on a thread of its own, one call at a time: once with none as it begins, so work that
    /// waits on no commit still starts on a node none come to; then with every commit this node confirmed since the last
    /// call, in order, or none when only something it waits on has come. Its context wakes it for that, so nothing looks
    /// again on a clock. Each call takes all that is told by then, so no commit waits behind wakes or other commits for
    /// more than one call (a production node, 9 December: one call per commit and per wake left this thread 6.5 hours behind).
    pub fn run_off_handlers(
        &self,
        mut work: impl FnMut(Vec<Confirmed>, &mut Context<'_>) + Send + 'static,
    ) -> io::Result<()> {
        let (tell, told) = mpsc::channel();
        *held(&self.0.telling) = Some(tell.clone());
        let turns = Arc::new(Turns {
            tell,
            queued: AtomicBool::new(false),
        });
        let waker = Waker::from(turns.clone());
        waker.wake_by_ref();
        spawn::thread("node-work".to_owned(), move || {
            let mut turn = Context::from_waker(&waker);
            while let Ok(first) = told.recv() {
                let commits: Vec<Confirmed> = core::iter::once(first)
                    .chain(told.try_iter())
                    .filter_map(|next| match next {
                        Told::Commit(commit) => Some(commit),
                        Told::Turn => None,
                    })
                    .collect();
                // Cleared after all that was told is taken and before the work polls: a wake from here on tells a turn
                // again, and one before it is seen by this call. A swap, not a store: as a read of the flag it orders
                // this call's polls after any wake whose swap it follows, so none is lost in a store buffer.
                turns.queued.swap(false, Ordering::AcqRel);
                work(commits, &mut turn);
            }
        })?;
        Ok(())
    }

    /// Sends this to this actor, wherever it is, for the node's own work, and the core goes on sending it while what
    /// stops it can clear up, until it ends or its time is up.
    pub fn ask(&self, actor: &str, body: &[u8]) -> Asked {
        self.asked(actor, body, false)
    }

    /// [`Self::ask`] for a request at the node's edge, which waits on it: its load goes before the loads of the
    /// nodes' own work (v2's own patch, P0-C).
    pub fn ask_for_a_request(&self, actor: &str, body: &[u8]) -> Asked {
        self.asked(actor, body, true)
    }

    fn asked(&self, actor: &str, body: &[u8], live: bool) -> Asked {
        let call = self.0.next.fetch_add(1, Ordering::Relaxed);
        let (asker, ended) = mpsc::channel();
        held(&self.0.waiting).insert(call, asker);
        held(&self.0.runtime).call(send_with_budget(
            call,
            actor,
            body.to_vec(),
            None,
            ASK_WITHIN_MS,
            live,
        ));
        let within = ASK_WITHIN_MS.saturating_add(HEAR_ITS_END_MS);
        match ended.recv_timeout(Duration::from_millis(within)) {
            Ok(Ok(reply)) => Asked::Replied(reply),
            Ok(Err(SendError::Handler(why))) => {
                said::line(format_args!("a handler of {actor} failed: {why}"));
                Asked::HandlerFailed
            }
            Ok(Err(SendError::NeverRan(why))) => {
                said::line(format_args!("an ask of {actor} never ran: {why:?}"));
                Asked::NeverRan
            }
            Ok(Err(SendError::Unknown(why))) => {
                said::line(format_args!(
                    "the end of an ask of {actor} is unknown: {why}"
                ));
                Asked::MayHaveRun
            }
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => {
                held(&self.0.waiting).remove(&call);
                Asked::MayHaveRun
            }
        }
    }

    /// Runs `work` for as long as this node does, on a thread of its own, this long after each time it ends.
    pub fn keep_running(
        &self,
        every_ms: u64,
        mut work: impl FnMut(&Self) + Send + 'static,
    ) -> io::Result<()> {
        let node = self.clone();
        spawn::thread("node-turns".to_owned(), move || {
            loop {
                work(&node);
                Self::wait_ms(every_ms);
            }
        })?;
        Ok(())
    }

    /// Every row this life of the node has on its board.
    #[must_use]
    pub fn board_rows(&self) -> Vec<(Vec<u8>, Vec<u8>)> {
        held(&self.0.runtime).board().rows()
    }

    /// What this life of the node has on its board under this key.
    #[must_use]
    pub fn board_get(&self, key: &[u8]) -> Option<Vec<u8>> {
        held(&self.0.runtime).board().get(key)
    }

    /// Whatever drives this node writes this on its board.
    pub fn board_put(&self, key: &[u8], value: &[u8]) {
        held(&self.0.runtime).board().put(key, value);
    }

    /// Whatever drives this node takes this off its board, which wakes what waits on it.
    pub fn board_remove(&self, key: &[u8]) {
        held(&self.0.runtime).board().remove(key);
    }

    /// Loads this actor, with no message.
    pub fn load(&self, actor: &str) {
        held(&self.0.runtime).load(actor.to_owned());
    }

    /// Keeps this actor loaded however long it is idle, or stops doing so, its idle time starting now: for work this node
    /// carries out for it off any handler, which nothing in the actor's own state holds it loaded for. An actor not loaded
    /// here is not loaded by this, and one this node lets go or loses is let go of as ever.
    pub fn keep_loaded(&self, actor: &str, keep: bool) {
        held(&self.0.runtime).keep_loaded(actor.to_owned(), keep);
    }

    /// What is open on this actor now.
    #[must_use]
    pub fn open_work(&self, actor: &str) -> OpenWork {
        facts::open_work(self, actor)
    }

    /// The actors this node holds whose names start with this.
    #[must_use]
    pub fn held_under(&self, start: &str) -> Vec<String> {
        facts::held_under(self, start)
    }

    /// The actors the store has an owner record for, whose names start with this. A listing that failed
    /// names none, and so settles nothing for whoever asked it to wait for them: see [`Self::standing`].
    #[must_use]
    pub fn stored_under(&self, start: &str) -> Vec<String> {
        facts::stored_under(self, start)
    }

    /// This node's wall clock, in milliseconds.
    #[must_use]
    pub fn now_ms() -> u64 {
        Now::sample().wall_ms
    }

    /// Ends this long from now.
    pub fn wait_ms(ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }
}

/// What this node's facts read of it, each asked of its runtime and waited on for as long as an ask is: its clock, its
/// execution's views and its store (`temperd_execution::facts`).
impl<A: Actor> NodeReads for Node<A> {
    fn now_ms(&self) -> u64 {
        Now::sample().wall_ms
    }

    fn view_of(&self, actor: &str) -> Option<View> {
        let hears = held(&self.0.runtime).look_at(actor);
        hears
            .recv_timeout(Duration::from_millis(ASK_WITHIN_MS))
            .ok()
            .flatten()
    }

    fn views(&self) -> Option<BTreeMap<String, View>> {
        let hears = held(&self.0.runtime).look();
        hears
            .recv_timeout(Duration::from_millis(ASK_WITHIN_MS))
            .ok()
    }

    fn views_answered(&self, issued_after: u64) -> Looked {
        let mut looking = self
            .0
            .looking
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let hears = match looking.1.take() {
            Some(hears) if looking.0 > issued_after => hears,
            _ => {
                looking.0 = looking.0.max(issued_after).saturating_add(1);
                held(&self.0.runtime).look()
            }
        };
        let issued = looking.0;
        match hears.try_recv() {
            Ok(views) => Looked {
                issued,
                views: Some(views),
            },
            Err(TryRecvError::Empty) => {
                looking.1 = Some(hears);
                Looked {
                    issued,
                    views: None,
                }
            }
            Err(TryRecvError::Disconnected) => Looked {
                issued,
                views: None,
            },
        }
    }

    fn of_store(&self, operation: Operation) -> Option<Response> {
        let hears = held(&self.0.runtime).of_store(operation);
        hears
            .recv_timeout(Duration::from_millis(ASK_WITHIN_MS))
            .ok()
    }

    fn life(&self) -> Option<Process> {
        Some(self.0.life)
    }
}

/// Where a thread's work lands.
struct Landing<T> {
    done: Option<T>,
    turn: Option<Waker>,
}

/// This work, on a thread of its own from the first time anyone asks how it is going, so that whatever waits for it can
/// stop waiting. Dropped first, it runs on to its end and nothing reads what it comes to. With no thread to be had, it
/// runs here.
pub fn on_a_thread<T, F>(work: F) -> impl Future<Output = T> + Send
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
{
    let unstarted = Arc::new(Mutex::new(Some(work)));
    let landing = Arc::new(Mutex::new(Landing {
        done: None,
        turn: None,
    }));
    let mut started = false;
    poll_fn(move |turn| {
        {
            let mut held_now = held(&landing);
            if let Some(done) = held_now.done.take() {
                return Poll::Ready(done);
            }
            held_now.turn = Some(turn.waker().clone());
        }
        if !started {
            started = true;
            let (work, lands) = (unstarted.clone(), landing.clone());
            let spawned = spawn::thread("node-wait".to_owned(), move || {
                let Some(work) = held(&work).take() else {
                    return;
                };
                let done = work();
                let mut held_now = held(&lands);
                held_now.done = Some(done);
                if let Some(turn) = held_now.turn.take() {
                    turn.wake();
                }
            });
            if spawned.is_err()
                && let Some(work) = held(&unstarted).take()
            {
                return Poll::Ready(work());
            }
        }
        Poll::Pending
    })
}

/// Wakes the thread `run_here` holds parked.
struct Unpark(std::thread::Thread);

impl Wake for Unpark {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

/// This work to its end, on this thread, whose steps hold it: what a thread of its own runs. Between looks the thread
/// is parked until what the work waits on wakes it, as `on_a_thread` does when its work lands, or `TURN_AGAIN_MS` at
/// most, for a step that wakes nothing. A wake that comes before the park leaves its token, so the park ends at once.
pub fn run_here<T>(mut work: Pin<Box<dyn Future<Output = T> + Send>>) -> T {
    let waker = Waker::from(Arc::new(Unpark(std::thread::current())));
    let mut turn = Context::from_waker(&waker);
    loop {
        if let Poll::Ready(done) = work.as_mut().poll(&mut turn) {
            return done;
        }
        std::thread::park_timeout(Duration::from_millis(TURN_AGAIN_MS));
    }
}
