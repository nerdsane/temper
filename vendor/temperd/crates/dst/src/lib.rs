//! Deterministic simulation of a temperd cluster.
//!
//! One thread and no real I/O. A schedule of [`Step`]s decides when each request
//! reaches the store and, separately, when its response reaches the process that
//! sent it. Each node has its own clock, installed through the determinism SDK
//! while that node runs, and schedule choices come from the SDK's seeded entropy.
//! The same seed or the same list of steps reproduces a run exactly.
//!
//! `Ownership`, `Storage`, `Node`, `ActorDb` and SQLite are production code. Only the
//! disk (`temperd-simdisk`), the bucket and the clocks are simulated. SQLite's default
//! VFS and random generator are process-wide, so one `Cluster` may exist at a time.
mod audit;
mod bucket;
mod checks;
mod conditions;
mod disk;
pub mod exec;
pub mod execution_mbt;
pub mod execution_observations;
pub mod mbt;
pub mod messaging;
pub mod messaging_mbt;
pub mod messaging_observations;
pub mod net;
pub mod observations;
pub mod replay;
pub mod scenarios;
mod schedule;
pub mod storage_mbt;
pub mod storage_observations;
pub mod timers_audit;
pub mod timers_mbt;
pub mod timers_observations;
pub mod timers_scenarios;

pub use audit::{Audit, Call, Ended};
pub use bucket::{MemoryBucket, PAGE_KEYS, sha256_base64};
pub use checks::{
    ENTRY_LIMIT_HELD, ENTRY_LIMIT_NOT_HELD, ProbeBits, all_probes, messaging_probes, timer_probes,
};
pub use conditions::Bitten;
pub use disk::local_disk;
pub use schedule::{Schedule, stream_seed};

use exec::{SimActor, TestActor};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use temper_sdk::determinism::{Clock, Config, Entropy, install, scope};
use temperd_execution::actor::{BoardRow, NodeBoard, Shared};
use temperd_execution::engine::{Engine, Input as EngineInput};
use temperd_messaging::router::{Input as RouterInput, Router};
use temperd_ownership::store::{Condition, Operation, Response};
use temperd_ownership::{
    Activation, Effect, Event, Now, Owner, OwnerLookup, Process, RequestId, Timing, actor_prefix,
    lease_key,
};
use temperd_simdisk::{RunGuard, SimDisk, begin_run};
use temperd_storage::core::Built;
pub use temperd_storage::core::Status;
use temperd_storage::local::LocalActors;
use temperd_storage::names::{Listed, Listing};
use temperd_storage::node::{Input, Node, Output};
pub use temperd_storage::node::{IoId, Notice};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Step {
    Boot(u64),
    Crash(u64),
    Pause(u64),
    Resume(u64),
    /// Global time moves. A paused node's monotonic clock stands still.
    Advance(u64),
    SkewWall(u64, i64),
    Timer(u64),
    Claim(u64, String),
    Handoff(u64, String),
    Invoke {
        node: u64,
        actor: String,
        id: u64,
        write: bool,
    },
    Handle(u64),
    /// This node boots on this release from now on. A step, so that a replay does the same.
    UseRelease {
        node: u64,
        release: u64,
    },
    /// The store applies the request.
    Apply(IoId),
    /// The process receives the store's response.
    Deliver(IoId),
    /// The store applied the request, but its response was lost.
    Lose(IoId),
    /// The request never reached the store, and the client saw an error.
    Drop(IoId),
    /// The store refuses the request for good and applies nothing: S3's 4xx, such as AccessDenied for a key this
    /// deployment may not write.
    Refuse(IoId),
    /// An object written outside the cluster appears where there was none: another deployment's, or an operator's.
    Plant(String, Vec<u8>),
    /// The sender gives up on a request that stays in the network and may still land.
    Timeout(IoId),
    /// One pass of the capturer. True asks for a snapshot.
    Capture(u64, String, bool),
    /// Stop admitting handlers and build the final snapshot.
    Close(u64, String),
    /// What nodes booted from now on use. A step, so that a replay uses it too.
    Configure(Tuning),
    /// Start a handler and leave it running.
    Begin(u64),
    /// The running handler writes enough that SQLite spills uncommitted pages to the log.
    Spill(u64),
    /// The running handler fails, and rolls back.
    Abort(u64),
    /// The capturer's three parts, for schedules that commit between them.
    CaptureRelease(u64, String),
    CaptureAcquire(u64, String),
    CapturePass(u64, String, bool),
    Checkpoint(u64, String),
    /// Power fails. Each file keeps its synced image and a seeded choice of the rest.
    PowerLoss(u64, u64),
    /// Unload a closed actor, keeping its owner record and the local file.
    Evict(u64, String),
    /// Damage an upload's bytes on the way, leaving its checksum as it was.
    Corrupt(IoId),
    /// Run a listing as if these objects had not landed yet. Each must have landed after
    /// the listing's first page was sent. The design promises nothing about such an
    /// object, since S3 shows it or not depending on whether the listing had passed its place.
    ApplyHiding(IoId, Vec<String>),
    /// Nodes booted from now on run an `Engine`, under these limits.
    UseEngine(exec::ExecTuning),
    /// A message reaches a node's engine. It carries the test actor's program.
    Receive {
        node: u64,
        actor: String,
        id: u64,
        program: Vec<exec::Op>,
        limit_ms: Option<u64>,
    },
    /// A message reaches the engine under a router, with Messaging not knowing. Nothing in the crates
    /// does this: a timer's load comes through the router as a wake. It sets up one race by hand.
    LoadDirectly {
        node: u64,
        actor: String,
        id: u64,
        program: Vec<exec::Op>,
    },
    /// Poll a handler or hook future once.
    Poll(u64, u64),
    /// The outside call that future waits on completes.
    Wake(u64, u64),
    /// The handler holds its thread, so it can be neither polled nor cancelled.
    Block(u64, u64),
    Unblock(u64, u64),
    /// One piece of disk work, or one part of a capture.
    Work(u64, u64),
    /// The next result of one piece of work reaches the engine.
    Report(u64, u64),
    /// Start a planned handoff.
    Shutdown(u64),
    /// The hook fails where it stands, whatever it was doing.
    FailHook(u64, u64),
    /// A capture or a checkpoint gets an error from the disk.
    FailDisk(u64, u64),
    /// Run one scan on this node now, regardless of time.
    Scan(u64),
    /// A wake a scan sent reaches this node, for a schedule with no router on the node. Storms over
    /// the router carry wakes as frames and never use this.
    DeliverWake {
        node: u64,
        actor: String,
        entry: String,
    },
    /// A wake reaches this node, with no scan having sent it. A schedule places one exactly.
    WakeArrives {
        node: u64,
        actor: String,
        entry: String,
    },
    /// This node asks the bucket whether this actor has any files, as a node's request handler does before anything claims it. Each
    /// page of that listing is in the network like any other request, for the seed to carry, lose or drop.
    ListFiles {
        node: u64,
        sequence: u64,
        actor: String,
    },
    /// The next timer run of this actor, on whichever node, delivers this timer whatever its row says,
    /// as a host may: "the code may run again after a crash". `again` is the row this name last ran
    /// with, whatever became of it since, and otherwise it is the row set now, due or not.
    DeliverTimer {
        actor: String,
        timer: String,
        again: bool,
    },
    /// This node loads this actor, with no message to do it.
    Load(u64, String),
    /// A wake a scan sent is lost.
    LoseWake {
        actor: String,
        entry: String,
    },
    /// Nodes booted from now on run a `Router` under these limits, as well as an engine.
    UseRouter(Option<messaging::MessagingTuning>),
    /// Code on this node sends a message to an actor, wherever it is.
    Send {
        node: u64,
        actor: String,
        id: u64,
        program: Vec<exec::Op>,
        limit_ms: Option<u64>,
        wait_ms: Option<u64>,
        has_caller: bool,
        retry_ms: Option<u64>,
        /// A request at this node's edge waits on it (Execution's `Message::live`). A trace from before it reads false.
        #[serde(default)]
        live: bool,
    },
    /// A connection this node asked for opens, if its peer is there to take it.
    NetOpen(u64, u64),
    /// The connection fails to open, whatever the peer is doing.
    NetRefuseOpen(u64, u64),
    /// A connection breaks, and its sender hears at once. Frames on their way may still arrive.
    NetBreak(u64, u64),
    /// A peer stops answering pings. The connection counts as broken once keepalive runs out.
    NetStall(u64, u64),
    /// A peer that stopped answering pings answers them again, before keepalive has run out.
    NetAnswersAgain(u64, u64),
    /// A frame reaches its node.
    NetCarry(u64),
    /// A frame on a broken connection never arrives.
    NetLose(u64),
    /// An answer reaches the sender.
    NetAnswer(u64),
    /// From now on this node's disk loses what it syncs, or stops losing it.
    LoseSyncs(u64, bool),
    /// This disk work runs on a disk that fails after so many changes, and the node dies with it. With
    /// a seed the machine loses power, and otherwise a process dies.
    CrashInWork(u64, u64, u32, Option<u64>),
    /// A second copy of a frame is on its way.
    NetCopy(u64),
    /// A frame reaches its node ahead of earlier ones on its connection.
    NetPass(u64),
    /// From now on each commit's trip to the store costs more, drawn from this seed.
    SlowStore(u64),
    /// From now on each frame costs more, drawn from this seed.
    SlowNetwork(u64),
    /// A read of the bucket reaches its process with only the first part of what it holds.
    TearRead(IoId),
    /// This piece of disk work runs on a disk whose reads fail part way through.
    TearDiskWork(u64, u64),
    /// This node's disk has no room at all, for so long on the run's clock if it says.
    NoRoom(u64, Option<u64>),
    /// This node's disk has room again, whatever filled it, as `FillDisk` with `None` gives it.
    FreeDisk(u64),
    /// This node keeps this actor loaded, however long it is idle, until it lets it go.
    Pin(u64, String),
    /// This node stops keeping this actor loaded, and its idle time starts now.
    Unpin(u64, String),
    /// This node lets this actor go as soon as it has nothing to do.
    LetGo(u64, String),
    /// The machine on this node has adopted this change for this app. Its memory of that outlives
    /// the process, as the start hook's read of the pointer does.
    Adopt {
        node: u64,
        app: String,
        change: u64,
    },
    /// This process takes that node's lease away.
    Revoke {
        by: u64,
        node: u64,
    },
    /// Whoever took this node's lease away tells it.
    Revoked(u64),
    /// These operations reach the bucket from outside any node.
    Outside(Vec<Operation>),
    /// These nodes reach no others, and the others reach none of them. No nodes ends the split.
    NetSplit(Vec<u64>),
    /// This frame, and those behind it on its connection, wait until this time on global time.
    NetHold(u64, u64),
    /// This node's wall clock now reads this far ahead of where it would. Zero puts it back.
    ClockAhead(u64, u64),
    /// The node dies and its disk goes with it. A node booted after this starts with an empty disk.
    LoseNode(u64),
    /// From now on each node's process holds at most this many files open at once, as a file table of that size does
    /// (`ulimit -n`), or with `None` any number: its disk refuses an open past it, as an OS does (EMFILE). A disk made
    /// later, for a node lost with its own, is held to it too. v2's own patch (W-kernel-a, 21 November).
    HoldOpenFiles(Option<u64>),
    /// From now on this node's disk has this much room left, or with `None` it has room again, whatever
    /// filled it, as `FreeDisk` gives it.
    FillDisk(u64, Option<u64>),
    /// One byte of this node's disk changes where it lies, chosen by this seed.
    CorruptDisk(u64, u64),
    /// The last of these bytes changes where they first lie in each file of this node's disk, but its logs.
    CorruptDiskBytes(u64, Vec<u8>),
    /// From now on reads of this node's disk fail, or they stop failing.
    FailReads(u64, bool),
    /// The next read of this node's disk is refused, or with `false` it no longer is.
    RefuseNextRead(u64, bool),
    /// The next this many timer entries this node writes meet another write in progress at the
    /// bucket, which writes nothing and answers with S3's 409.
    ContendEntries(u64, u32),
}

/// One row of an actor's database, as its key and its value.
pub type Row = (Vec<u8>, Vec<u8>);

/// One actor's database files on a node's disk as an observer last read them (`Cluster::observed_rows_or_failure`):
/// how many changes the disk had seen then (`SimDisk::changes`), the database file, its write-ahead log, every row
/// of `_temperd_kv` they held, in key order, and each row's value's sum (`temperd_storage::written::sum`), worked out
/// once the files are read.
#[derive(Debug, Default)]
struct ObservedFiles {
    changes: Option<u64>,
    db: Vec<u8>,
    log: Vec<u8>,
    rows: Vec<Row>,
    sums: Vec<u64>,
}
/// A panic of a handler or a start hook, caught at its poll as the runtime catches it (`run::CatchPanic`), so its run
/// failed and the node went on: on which node, in which actor, and what it said.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HandlerPanic {
    pub node: u64,
    pub actor: String,
    pub said: String,
}
/// How a committed read of a node's database failed, as the storage has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReadFailed {
    /// A handler's panic poisoned this database's lock, so every call on it fails until a rollback: a bug of what ran.
    Poisoned(temperd_storage::failure::Failure),
    /// The storage's own failure, whose kind says whether the disk refused the read.
    Storage(temperd_storage::failure::Failure),
    /// The database read back what its process never wrote to it, so nothing more of it is served or stored
    /// (`temperd_storage::written`): its activation fails, and the next claim restores the actor from the bucket.
    Damaged(temperd_storage::failure::Failure),
}

/// What a fault did to the system, recorded where it happened. A fault that changed nothing leaves
/// none of these, whatever step asked for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Harm {
    /// A crash killed a node that was serving or on its way there.
    Killed,
    /// A node died during its own recovery: not serving yet, or restoring an actor.
    KilledRecovering,
    /// A write of a commit failed, and the node died with it.
    DiedInCommit,
    /// A change to the disk failed in other work, and the node died with it.
    DiedInWork,
    /// A holder woke with time gone by that it had not seen.
    HolderStalled,
    /// A store's reply was lost after it applied the request.
    ReplyLost,
    /// A power loss left a file with part of what it had not synced.
    Torn,
    /// A power loss took what a sync had promised.
    SyncLost,
    /// A clock moved against the others.
    Skewed,
    /// A network split refused a connection, broke one once its keepalive ran out, or held a frame
    /// back for as long as it lasted.
    SplitApart,
    /// A frame on a broken connection never arrived.
    FrameLost,
    /// A frame arrived after waiting for its time.
    FrameLate,
    /// A second copy of a frame arrived.
    FrameTwice,
    /// A frame arrived ahead of an earlier one on its connection.
    FramePassed,
    /// A node whose clock had jumped ahead took an actor from a holder that was serving.
    LiveHolderReplaced,
    /// A node died and its disk went with it.
    LostWithDisk,
    /// A store refused an upload damaged on its way.
    UploadRefused,
    /// A capture or a checkpoint got an error from the disk.
    DiskError,
    /// A full disk refused a write.
    DiskFull,
    /// A byte of a node's disk changed where it lay.
    DiskCorrupted,
    /// A read of a node's disk failed, or was refused.
    ReadFailed,
}

/// One piece of harm, at which step of the run, on which node, and whether it hit that node during
/// its own recovery: on its way up, or restoring an actor. A fault on a healthy node beside a recovering
/// one is not a fault in recovery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Landed {
    pub harm: Harm,
    pub at_step: usize,
    pub node: u64,
    pub recovering: bool,
}

/// A crash that came inside a piece of disk work: what work it was, and the changes to the disk that
/// landed before the one that failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorkCrash {
    pub node: u64,
    pub kind: exec::JobKind,
    pub writes_landed: u64,
}

/// The size of the change files in a bucket.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StoredFiles {
    pub files: u64,
    pub snapshots: u64,
    /// As stored: headers, compressed pages, index and trailer.
    pub bytes: u64,
    /// Whole pages, at 4 KiB each before compression.
    pub pages: u64,
}

/// The settings a storm varies.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tuning {
    pub snapshot_files: u64,
    pub snapshot_bytes: u64,
    pub checkpoint_pages: usize,
    /// A failed request can be sent again at the next `Step::Timer`, with no clock move.
    pub instant_retries: bool,
    /// Every other node's lease reads as absent. The models have no leases and let any
    /// node claim at any moment, so a run following one needs this.
    pub peers_look_dead: bool,
    /// The ownership core's timeouts. Absent from schedules saved before it existed.
    #[serde(default)]
    pub timing: Timing,
    /// Seeds SQLite's random generator on each node's disk, mixed with the node. Without
    /// it, a disk's seed is its node number, as in schedules saved before it existed.
    #[serde(default)]
    pub disk_seed: Option<u64>,
    /// Seeds what each life of each node draws through the determinism SDK (random values, hash keys), mixed with the
    /// node and the life. Without it, those draws are seeded by the node and the life alone, as in schedules saved
    /// before it existed.
    #[serde(default)]
    pub draw_seed: Option<u64>,
}
impl Tuning {
    /// For a run following a model, or a journal a model will read. No clock moves in
    /// such a run, and the model decides when a snapshot happens.
    pub const MODEL: Self = Self {
        snapshot_files: u64::MAX,
        snapshot_bytes: u64::MAX,
        checkpoint_pages: 1000,
        instant_retries: true,
        peers_look_dead: true,
        timing: Timing {
            lease_ms: temperd_ownership::LEASE_MS,
            renew_ms: temperd_ownership::RENEW_MS,
            request_ms: temperd_ownership::REQUEST_MS,
            retry_ms: temperd_ownership::RETRY_MS,
        },
        disk_seed: None,
        draw_seed: None,
    };
}

/// Injected defects. A run under any of them must fail its audit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// Every ownership-check response is rewritten to pass.
    ForgePassingChecks,
    /// A restore ignores the stored history.
    RestoreEmpty,
    /// A release also returns every other handled reply of the activation.
    ReleaseUncheckedReads,
}

/// What a clock read outside every node's scope says, under the simulator: it would have read the machine the run is on.
const NO_CLOCK_HERE: &str =
    "a clock was read outside every node's scope under the simulator, which reads the real one";

/// The clock of no node: what reads it is code the simulator runs outside a node, which has no clock to read.
#[derive(Debug)]
struct NoClockHere;
impl Clock for NoClockHere {
    fn monotonic(&self) -> Duration {
        panic!("{NO_CLOCK_HERE}")
    }
    fn now(&self) -> SystemTime {
        panic!("{NO_CLOCK_HERE}")
    }
}

/// Where each node keeps its actors' files, on its own disk, and where a copy of them is opened to be read as the node
/// would read them (`Cluster::reopened_rows_or_failure`).
const NODE_ROOT: &str = "data";

/// What a draw outside every node's scope says, under the simulator: it would have drawn from the machine the run is on.
const NO_ENTROPY_HERE: &str = "entropy was drawn outside every node's scope under the simulator, which draws from the machine";

/// The entropy of no node: what draws from it is code the simulator runs outside a node, which has no seed to draw from.
#[derive(Debug)]
struct NoEntropyHere;
impl Entropy for NoEntropyHere {
    fn fill(&self, _dst: &mut [u8]) {
        panic!("{NO_ENTROPY_HERE}")
    }
}

/// From now on, in this process, a clock read or a draw (a random value, a seeded collection's hash keys) outside a
/// node's scope panics: what reads time or draws does it on a node, under that node's own clock and seed, and anything
/// else would read the real ones, which no seed drives. A draw straight from the machine panics anywhere, a node
/// included, since the patched getrandom asks these sources first (`temper_sdk::determinism::the_machine_may_draw`).
/// Installed once; a later call changes nothing.
pub fn forbid_clocks_and_entropy_outside_a_node() {
    let nowhere: Arc<dyn Entropy> = Arc::new(NoEntropyHere);
    let _ = install(
        Config::passthrough()
            .with_clock(Arc::new(NoClockHere))
            .with_entropy(Arc::clone(&nowhere))
            .with_hash_entropy(nowhere),
    );
}

/// A node's clock. Reads go through `Now::sample` under the SDK's scope.
#[derive(Debug)]
struct NodeClock {
    wall_ms: AtomicU64,
    mono_ms: AtomicU64,
    /// How far skew has put this machine's wall clock from the others', which a restart keeps.
    skew_ms: AtomicI64,
    /// The farthest skew has ever put this machine's wall clock from the others', ahead or behind: a lease it wrote then
    /// may still name an expiry that far off.
    peak_skew_ms: AtomicU64,
    /// How far ahead its wall clock has jumped for now.
    ahead_ms: AtomicU64,
}
impl Clock for NodeClock {
    fn monotonic(&self) -> Duration {
        Duration::from_millis(self.mono_ms.load(Ordering::Relaxed))
    }
    fn now(&self) -> SystemTime {
        UNIX_EPOCH + Duration::from_millis(self.wall_ms.load(Ordering::Relaxed))
    }
}

/// What a host runs: the cores alone, as existing suites do, or those and Execution.
#[derive(Debug)]
enum Runner {
    Plain(Box<Node>),
    Engine(Box<Engine>),
    Router(Box<Router>),
}
impl std::ops::Deref for Runner {
    type Target = Node;
    fn deref(&self) -> &Node {
        match self {
            Self::Plain(node) => node,
            Self::Engine(engine) => engine.node(),
            Self::Router(router) => router.engine().node(),
        }
    }
}
impl Runner {
    fn plain(&mut self) -> Result<&mut Node, String> {
        match self {
            Self::Plain(node) => Ok(node),
            Self::Engine(_) | Self::Router(_) => Err("the engine decides that on this node".into()),
        }
    }
    const fn engine(&self) -> Option<&Engine> {
        match self {
            Self::Plain(_) => None,
            Self::Engine(engine) => Some(engine),
            Self::Router(router) => Some(router.engine()),
        }
    }
    const fn router(&self) -> Option<&Router> {
        match self {
            Self::Router(router) => Some(router),
            _ => None,
        }
    }
}

#[derive(Debug)]
struct Host<A: SimActor> {
    node: Runner,
    /// What this node's actors' contexts reach.
    shared: Shared,
    /// The release that gave it that, if a step chose one.
    release: Option<u64>,
    local: LocalActors,
    exec: exec::Exec<A>,
    clock: Arc<NodeClock>,
    /// What this life's code reads time and draws through: its node's clock, and a seed of its own for this node and
    /// this life, which continues from poll to poll.
    sources: Config,
    /// What this node's program started its actors' code with.
    given: Arc<A::Given>,
    /// What this life of the node keeps for its actors' code.
    board: Arc<NodeBoard>,
    paused: bool,
    /// The test actor's log as of its last commit here, read from the real database.
    views: BTreeMap<String, Vec<u64>>,
    /// The handler left running on each actor by `Step::Begin`.
    running: BTreeMap<String, u64>,
    /// Global time when this node was last paused.
    paused_at_ms: u64,
    /// The log's generation at the capturer's last look, read from its file header.
    log_generation: BTreeMap<String, Vec<u8>>,
    /// How many reads this node's disk had served when this process booted.
    disk_reads_at_boot: u64,
}
impl<A: SimActor> Host<A> {
    /// Storage wants a capture, and the database it would read is here.
    fn wants_capture(&self, actor: &str) -> bool {
        self.node.wants_capture(actor) && self.local.has(actor)
    }
    /// One capture for `Step::Capture`: the file it made, if it made one.
    fn capture(&mut self, a: &Activation, force_snapshot: bool) -> Result<Option<Built>, String> {
        let (txid, snapshot) = self
            .node
            .next_file(a, force_snapshot)
            .ok_or("this activation is not loaded")?;
        Ok(self.local.capture(a, txid, snapshot, self.now().wall_ms)?)
    }
    fn now(&self) -> Now {
        scope(self.sources.clone(), Now::sample)
    }
}

#[derive(Debug)]
struct Flight {
    op: Operation,
    result: Option<Response>,
    /// How many steps had run when this was sent, or for a later page of a listing,
    /// when its first page was sent.
    sent_at: usize,
    /// The run's clock when this was sent.
    sent_wall: u64,
    /// The sending node's wall clock when this was sent, which a presigned write is signed with.
    stamp_ms: u64,
    /// What a slow store charges for this trip.
    store_price: u64,
    /// The run's clock before which this is not yet sent: an actor listing that asks a failed page again waits first.
    not_before: u64,
}

/// Fields drop in order: connections close before their disks go, and the run ends last.
///
/// Every node runs the actor type `A`. The test actor is the default, so that `Cluster` alone
/// and `Cluster::new()` name a cluster of it. Any other type starts from `with_shared`.
#[derive(Debug)]
pub struct Cluster<A: SimActor = TestActor> {
    nodes: BTreeMap<u64, Host<A>>,
    /// Each node's disk and clock outlive its processes.
    disks: BTreeMap<u64, SimDisk>,
    /// The most files each node's process may hold open, as `Step::HoldOpenFiles` set it.
    open_files_most: Option<u64>,
    /// Opens each node's disk refused because its file table was full.
    refused_opens: BTreeMap<u64, u64>,
    clocks: BTreeMap<u64, Arc<NodeClock>>,
    /// What every life of every node's program starts its actors' code with.
    given: Arc<A::Given>,
    /// What this node's next life starts them with instead, for a run that gives each life its own.
    given_to: BTreeMap<u64, Arc<A::Given>>,
    bucket: MemoryBucket,
    /// Each actor's owner record, as it read when the bucket had seen this many changes.
    owners_read: RefCell<BTreeMap<String, (u64, Option<Owner>)>>,
    /// What an observer last read of each node's database of each actor (`observed_rows_or_failure`): the files it
    /// read and the rows they held, read again only once a file is not as it was.
    observed: RefCell<BTreeMap<(u64, String), ObservedFiles>>,
    /// The probe bits `coverage` has the names of, for each node.
    probes_noted: BTreeMap<u64, ProbeBits>,
    boots: BTreeMap<u64, u64>,
    io: BTreeMap<IoId, Flight>,
    wall: u64,
    fault: Option<Fault>,
    config: temperd_storage::Config,
    /// When each object landed, in steps.
    landed_at: BTreeMap<String, usize>,
    /// When the bucket took each object, on its own clock, as an object's last-modified time says.
    landed_ms: BTreeMap<String, u64>,
    /// Uploads whose last attempt reported a failure, and ones that met a conflict.
    failed_puts: BTreeSet<(Process, String)>,
    conflicted: BTreeSet<(Process, String)>,
    /// The commit in each activation's newest file.
    built_seq: BTreeMap<(String, u64), u64>,
    /// The commit each install's database holds, by node, actor and epoch, from the install itself: storage forgets an
    /// actor when its node stops, which can come later in the same step, before the install's notice is read.
    install_seq: BTreeMap<(u64, String, u64), u64>,
    /// Nodes whose disk has lost power since their last restore.
    lost_power: BTreeSet<u64>,
    /// How many writes each disk has refused since a schedule last asked.
    refused: BTreeMap<u64, u64>,
    /// Every core's own rules are checked every this many steps.
    validate_every: u64,
    steps_unvalidated: u64,
    /// When each listing in progress sent its first page, by process and prefix.
    listing_began: BTreeMap<(Process, String), usize>,
    peers_look_dead: bool,
    /// See [`Tuning::disk_seed`].
    disk_seed: Option<u64>,
    /// See [`Tuning::draw_seed`].
    draw_seed: Option<u64>,
    /// Whether the last `Step::Checkpoint` was allowed to run.
    checkpoint_ran: bool,
    /// What every actor's context on every node reaches, unless its node runs one of `releases`.
    shared: Shared,
    /// What a node on each release reaches, for a run with two releases side by side.
    releases: BTreeMap<u64, Shared>,
    /// The release each node boots on from now on, as `Step::UseRelease` said.
    node_release: BTreeMap<u64, u64>,
    /// Nodes booted from now on run an engine under these limits.
    exec_tuning: Option<exec::ExecTuning>,
    /// Nodes booted from now on run a router under these limits.
    messaging_tuning: Option<messaging::MessagingTuning>,
    /// What each node's machine has adopted, which outlives its processes.
    adopted: BTreeMap<u64, Vec<(String, u64)>>,
    /// The conditions this run is under.
    conditions: conditions::Conditions,
    /// The simulated network, and what the senders saw of it.
    pub net: net::Net,
    pub sends: messaging::SendAudit,
    /// Reported as the log's length at the next commit, so a run following a model can use
    /// the model's count of frames.
    pub(crate) next_commit_frames: Option<u64>,
    /// Messages handlers sent that left, which a schedule can hand to their targets.
    pub outbox: Vec<(String, temperd_execution::Outgoing)>,
    /// The name and the kept value of each handler's message that ended with one, in order.
    pub kept_back: Vec<(u64, Vec<u8>)>,
    /// How messages ended, for whoever runs a type that writes no programs to take. Others never
    /// fill it.
    pub ends: Vec<messaging::End>,
    /// Wakes a scan sent, which a schedule hands to a node.
    pub wakes: Vec<(String, String)>,
    /// The node ownership last named for an actor a wake could not load, as a route cache would.
    pub wake_routes: BTreeMap<String, u64>,
    /// What each actor's next timer run delivers in place of what its transaction chose.
    deliver_timer: BTreeMap<String, (String, bool)>,
    /// The row each timer last ran with, by actor and name.
    timer_rows_run: BTreeMap<(String, String), temperd_storage::db::TimerRow>,
    /// The actor behind each message that came out of the outbox.
    sender_of: BTreeMap<u64, String>,
    journal: Option<observations::Journal>,
    storage_journal: Option<storage_observations::StorageJournal>,
    pipeline_journal: Option<storage_observations::PipelineJournal>,
    execution_journal: Option<execution_observations::ExecutionJournal>,
    messaging_journal: Option<messaging_observations::MessagingJournal>,
    /// What every router said, in order, for a journal to read.
    router_log: Option<Vec<(u64, temperd_messaging::router::Output)>>,
    timer_journal: Option<timers_observations::TimerJournal>,
    /// What the engine put out in this step, while a journal wants to know.
    engine_log: Option<Vec<(u64, temperd_execution::engine::Output)>>,
    pub trace: Vec<Step>,
    pub audit: Audit,
    pub notices: Vec<(u64, Effect)>,
    /// What storage did, in order.
    pub stored: Vec<(u64, Notice)>,
    /// Protocol paths this run reached. Storm tests assert on the union.
    pub coverage: BTreeSet<&'static str>,
    /// Each panic of a handler or a start hook that a poll caught, in order (v2's own patch, decision 188).
    pub panics: Vec<HandlerPanic>,
    /// How many of its timer entries each node has yet to hear a 409 for.
    contending: BTreeMap<u64, u32>,
    /// Whether the bucket refuses a write handed to it past its signature's expiry, as a presigned request is refused
    /// (v2's own patch, decision 188): past the stamp it is signed with and the time its operation is signed to expire
    /// after ([`Operation::signed_to_expire_ms`]), on the bucket's own clock, the run's.
    refuses_expired_writes: bool,
    /// How many timer entries have heard a 409.
    entries_contended: u64,
    /// What faults did, in order.
    pub landed: Vec<Landed>,
    /// Every row each holder held when its database was ready, while outputs are being recorded.
    pub restored_rows: Vec<(Activation, Vec<Row>)>,
    /// The listings nodes' request handlers have out, by the request of the page each is on, as a real node's own loop holds one.
    listings: BTreeMap<IoId, Listing>,
    /// What came of those that ended, for whatever asked to read.
    listings_ended: BTreeMap<IoId, Option<bool>>,
    /// Each crash that came inside a piece of work, in order.
    pub work_crashes: Vec<WorkCrash>,
    /// The most writes any commit took.
    pub largest_commit_writes: u64,
    _run: RunGuard,
}

impl Default for Cluster {
    fn default() -> Self {
        Self::new()
    }
}

impl Cluster {
    /// A cluster of the test actor, which reaches nothing through its context's shared value.
    ///
    /// # Panics
    /// As [`Self::with_shared`] does.
    #[must_use]
    pub fn new() -> Self {
        Self::with_shared(Arc::new(()))
    }
    #[must_use]
    pub fn with_fault(fault: Fault) -> Self {
        let mut c = Self::new();
        c.fault = Some(fault);
        c
    }
}

impl<A: SimActor> Cluster<A> {
    /// A cluster of a type that reaches nothing through its context's shared value.
    ///
    /// # Panics
    /// As [`Self::with_shared`] does.
    #[must_use]
    pub fn of_actor() -> Self {
        Self::with_shared(Arc::new(()))
    }
    /// A cluster whose actors reach this value through their contexts.
    ///
    /// # Panics
    /// If another `Cluster` exists in this process, since the two would share SQLite's
    /// random generator. Run simulator tests with `--test-threads=1`.
    #[must_use]
    pub fn with_shared(shared: Shared) -> Self {
        replay::forget_images_read();
        Self {
            nodes: BTreeMap::new(),
            disks: BTreeMap::new(),
            open_files_most: None,
            refused_opens: BTreeMap::new(),
            clocks: BTreeMap::new(),
            given: Arc::default(),
            given_to: BTreeMap::new(),
            bucket: MemoryBucket::default(),
            owners_read: RefCell::default(),
            observed: RefCell::default(),
            probes_noted: BTreeMap::new(),
            boots: BTreeMap::new(),
            io: BTreeMap::new(),
            wall: 0,
            fault: None,
            config: temperd_storage::Config::default(),
            landed_at: BTreeMap::new(),
            landed_ms: BTreeMap::new(),
            failed_puts: BTreeSet::new(),
            conflicted: BTreeSet::new(),
            built_seq: BTreeMap::new(),
            install_seq: BTreeMap::new(),
            lost_power: BTreeSet::new(),
            refused: BTreeMap::new(),
            validate_every: 1,
            steps_unvalidated: 0,
            listing_began: BTreeMap::new(),
            peers_look_dead: false,
            disk_seed: None,
            draw_seed: None,
            checkpoint_ran: false,
            shared,
            releases: BTreeMap::new(),
            node_release: BTreeMap::new(),
            exec_tuning: None,
            messaging_tuning: None,
            adopted: BTreeMap::new(),
            conditions: conditions::Conditions::default(),
            net: net::Net::default(),
            sends: messaging::SendAudit::default(),
            next_commit_frames: None,
            outbox: vec![],
            kept_back: vec![],
            ends: vec![],
            wakes: vec![],
            wake_routes: BTreeMap::new(),
            deliver_timer: BTreeMap::new(),
            timer_rows_run: BTreeMap::new(),
            sender_of: BTreeMap::new(),
            journal: None,
            storage_journal: None,
            pipeline_journal: None,
            execution_journal: None,
            messaging_journal: None,
            router_log: None,
            timer_journal: None,
            engine_log: None,
            trace: vec![],
            audit: Audit::for_actor(A::OPAQUE),
            notices: vec![],
            stored: vec![],
            coverage: BTreeSet::new(),
            panics: vec![],
            contending: BTreeMap::new(),
            refuses_expired_writes: false,
            entries_contended: 0,
            landed: vec![],
            restored_rows: vec![],
            listings: BTreeMap::new(),
            listings_ended: BTreeMap::new(),
            work_crashes: vec![],
            largest_commit_writes: 0,
            _run: begin_run(0).expect("one simulator run at a time"),
        }
    }
    /// Some node that has run is down or not serving, or some node is restoring an actor.
    #[must_use]
    pub fn recovering(&self) -> bool {
        self.boots.keys().any(|n| !self.nodes.contains_key(n))
            || self.nodes.values().any(|h| {
                !h.node.ownership().is_live()
                    || h.node
                        .storage()
                        .actors()
                        .any(|a| !h.node.status(&a.actor).active)
            })
    }
    /// Harm a schedule has seen the fault do, where the harness can't see it from one step, as with what
    /// a cut holds back.
    pub fn harmed(&mut self, node: u64, harm: Harm) {
        let recovering = self.node_recovering(node);
        let at_step = self.trace.len();
        self.landed.push(Landed {
            harm,
            at_step,
            node,
            recovering,
        });
    }
    /// This node is on its way up, not stopped, or is restoring an actor.
    #[must_use]
    pub fn node_recovering(&self, node: u64) -> bool {
        self.nodes.get(&node).is_some_and(|h| {
            (!h.node.ownership().is_live() && !self.stopped(node))
                || h.node.storage().any_inactive()
        })
    }
    /// What every node booted from here on starts its actors' code with.
    pub fn start_nodes_with(&mut self, given: Arc<A::Given>) {
        self.given = given;
    }
    /// What this node's next life starts its actors' code with.
    pub fn start_node_with(&mut self, node: u64, given: Arc<A::Given>) {
        self.given_to.insert(node, given);
    }
    /// What this node's life, once booted, starts its actors' code with, which its request handler reads too.
    #[must_use]
    pub fn given_of(&self, node: u64) -> Arc<A::Given> {
        self.given_to
            .get(&node)
            .cloned()
            .unwrap_or_else(|| self.given.clone())
    }
    /// How many processes this node has had.
    #[must_use]
    pub fn boots(&self, node: u64) -> u64 {
        self.boots.get(&node).copied().unwrap_or(0)
    }
    /// What actors' contexts reach from now on. A test that runs a new release against the same
    /// bucket stops its nodes and changes this, and it is not a step, so a replay has to do the same.
    pub fn set_shared(&mut self, shared: Shared) {
        self.shared = shared;
    }
    /// A build a node can run, under this number. `Step::UseRelease` chooses it, and this is not a step, so a replay has to do the
    /// same.
    pub fn add_release(&mut self, release: u64, shared: Shared) {
        self.releases.insert(release, shared);
    }
    /// What the bucket holds under this key, if it reads as this type.
    #[must_use]
    pub fn peek<T: serde::de::DeserializeOwned>(&self, key: &str) -> Option<T> {
        self.bucket.peek(key)
    }
    /// The release a node runs now, or boots on next if it is down. None is the build the cluster started with.
    #[must_use]
    pub fn release_of(&self, node: u64) -> Option<u64> {
        self.nodes
            .get(&node)
            .map_or_else(|| self.node_release.get(&node).copied(), |h| h.release)
    }
    /// Negative control: make the store ignore these conditions from now on.
    pub const fn ignore_conditions(&mut self, absent: bool, matches: bool) {
        self.bucket.ignore_absent = absent;
        self.bucket.ignore_matches = matches;
    }
    /// The process running on this node now.
    #[must_use]
    pub fn process_on(&self, node: u64) -> Option<Process> {
        Some(self.nodes.get(&node)?.node.process())
    }
    /// Simulated time since the run began, in milliseconds.
    #[must_use]
    pub const fn elapsed_ms(&self) -> u64 {
        self.wall
    }
    /// From now on the bucket refuses a write, an upload or a delete, it is handed past the stamp its sender signed it
    /// with, the sending node's wall clock when it sent it, and the time its operation says it is signed to expire after
    /// ([`Operation::signed_to_expire_ms`]), the number the bucket client signs with: as a store refuses a presigned
    /// request past its X-Amz-Date and X-Amz-Expires (v2's own patch, decision 188).
    pub const fn refuse_expired_writes(&mut self) {
        self.refuses_expired_writes = true;
    }
    /// The stamp a store operation still held or answered was signed with: the sending node's wall clock when it sent
    /// it, its X-Amz-Date (v2's own patch, decision 188).
    #[must_use]
    pub fn signed_at_ms(&self, id: IoId) -> Option<u64> {
        self.io.get(&id).map(|f| f.stamp_ms)
    }
    /// The ownership timeouts that nodes booted from now on use.
    #[must_use]
    pub const fn timing(&self) -> Timing {
        self.config.timing
    }
    #[must_use]
    pub fn next_wakeup_ms(&self, node: u64) -> Option<u64> {
        let h = self.nodes.get(&node)?;
        match (h.node.router(), h.node.engine()) {
            (Some(router), _) => router.next_wakeup_ms(h.now()),
            (None, Some(engine)) => engine.next_wakeup_ms(h.now()),
            (None, None) => h.node.next_wakeup_ms(h.now()),
        }
    }
    #[must_use]
    pub fn booted(&self, node: u64) -> bool {
        self.nodes.contains_key(&node)
    }
    /// The farthest skew has ever put any machine's wall clock from the run's, ahead or behind. A lease written under it
    /// can look live that much longer to a reader, so a wait for a dead peer's lease to lapse waits this out too.
    #[must_use]
    pub fn widest_skew_ms(&self) -> u64 {
        self.clocks
            .values()
            .map(|c| c.peak_skew_ms.load(Ordering::Relaxed))
            .max()
            .unwrap_or(0)
    }
    #[must_use]
    pub fn live(&self, node: u64) -> bool {
        self.nodes
            .get(&node)
            .is_some_and(|h| h.node.ownership().is_live())
    }
    /// Booted but not serving, with none of its own requests in flight.
    #[must_use]
    pub fn stopped(&self, node: u64) -> bool {
        self.nodes.get(&node).is_some_and(|h| {
            !h.node.ownership().is_live()
                && !self.io.keys().any(|id| id.process() == h.node.process())
        })
    }
    #[must_use]
    pub fn paused(&self, node: u64) -> bool {
        self.nodes.get(&node).is_some_and(|h| h.paused)
    }
    /// The activation on `node`, in any stage.
    #[must_use]
    pub fn activation(&self, node: u64, actor: &str) -> Option<&Activation> {
        self.nodes.get(&node)?.node.activation(actor)
    }
    /// The local history, when this node may handle messages for `actor`.
    #[must_use]
    pub fn view(&self, node: u64, actor: &str) -> Option<&[u64]> {
        let h = self.nodes.get(&node)?;
        let a = h.node.activation(actor)?;
        h.node
            .may_handle(a)
            .then(|| h.views.get(actor))
            .flatten()
            .map(Vec::as_slice)
    }
    /// Every reply released and every file stored, so `actor` may close.
    #[must_use]
    pub fn settled(&self, node: u64, actor: &str) -> bool {
        self.nodes.get(&node).is_some_and(|h| {
            h.node
                .activation(actor)
                .is_some_and(|a| h.node.may_close(a) && !h.local.in_handler(actor))
        })
    }
    /// The final snapshot is stored, so `actor` may be handed off or evicted.
    #[must_use]
    pub fn closed(&self, node: u64, actor: &str) -> bool {
        self.nodes.get(&node).is_some_and(|h| {
            h.node
                .activation(actor)
                .is_some_and(|a| h.node.may_finish_closing(a))
        })
    }
    #[must_use]
    pub fn status(&self, node: u64, actor: &str) -> Status {
        self.nodes
            .get(&node)
            .map(|h| h.node.status(actor))
            .unwrap_or_default()
    }
    /// The handler left running on this actor, if any.
    #[must_use]
    pub fn running(&self, node: u64, actor: &str) -> Option<u64> {
        self.nodes.get(&node)?.running.get(actor).copied()
    }
    /// The capturer holds a read transaction.
    #[must_use]
    pub fn reading(&self, node: u64, actor: &str) -> bool {
        self.nodes
            .get(&node)
            .is_some_and(|h| h.local.capture_reading(actor))
    }
    #[must_use]
    pub fn wants_checkpoint(&self, node: u64, actor: &str) -> bool {
        self.nodes
            .get(&node)
            .is_some_and(|h| h.local.wants_checkpoint(h.now(), actor))
    }
    /// The size of this actor's log file.
    #[must_use]
    pub fn log_bytes(&self, node: u64, actor: &str) -> usize {
        self.log_file(node, actor).len()
    }
    fn log_file(&self, node: u64, actor: &str) -> Vec<u8> {
        match (self.nodes.get(&node), self.disks.get(&node)) {
            (Some(h), Some(disk)) => disk.read(&h.local.log_path(actor)),
            _ => vec![],
        }
    }
    /// Each disk's contents, as a hash. The same schedule gives the same hashes.
    #[must_use]
    pub fn disk_hashes(&self) -> BTreeMap<u64, u64> {
        self.disks
            .iter()
            .map(|(n, disk)| (*n, disk.content_hash()))
            .collect()
    }
    /// The objects a listing in flight may leave out.
    #[must_use]
    pub fn hideable(&self, id: IoId) -> Vec<String> {
        let Some(f) = self.io.get(&id) else {
            return vec![];
        };
        let Operation::List { prefix, .. } = &f.op else {
            return vec![];
        };
        self.landed_at
            .range(prefix.clone()..)
            .take_while(|(key, _)| key.starts_with(prefix.as_str()))
            .filter(|(_, at)| **at > f.sent_at)
            .map(|(key, _)| key.clone())
            .collect()
    }
    /// What one epoch's objects in the bucket rebuild to. `None` when it has no TXID 1.
    pub fn epoch_history(&self, actor: &str, epoch: u64) -> Result<Option<Vec<u64>>, String> {
        let prefix = format!("{}/e{epoch}/", actor_prefix(actor));
        let files = self
            .bucket
            .under(&prefix)
            .filter_map(|(key, bytes)| Some((replay::parse_file_key(key)?.txid, bytes.to_vec())))
            .collect();
        Ok(replay::rebuild_state(&files)?.map(|state| state.log))
    }
    /// The bucket's copy of this actor's change files rots, and its owner record stays. Says how many files did.
    pub fn rot_stored_files(&mut self, actor: &str) -> usize {
        // Under the actor's own folder: an actor whose name starts with this one's is another actor.
        let prefix = format!("{}/", actor_prefix(actor));
        self.bucket
            .rot(&prefix, |key| replay::parse_file_key(key).is_some())
    }
    /// The bucket holds this object before any node boots, as one an earlier run of the cluster left there, landed at
    /// time zero.
    pub fn preload(&mut self, key: &str, bytes: &[u8]) {
        self.bucket.preload(key, bytes);
        self.landed_at.insert(key.to_owned(), 0);
        self.landed_ms.insert(key.to_owned(), 0);
        self.timers_preloaded(key);
    }
    /// Every object in the bucket under this prefix, as stored.
    pub fn stored_objects<'a>(
        &'a self,
        prefix: &'a str,
    ) -> impl Iterator<Item = (&'a str, &'a [u8])> {
        self.bucket.under(prefix)
    }
    /// The objects under this prefix that the bucket held at this time on its own clock, if it has
    /// deleted none of them since.
    pub fn stored_by<'a>(
        &'a self,
        prefix: &'a str,
        at_ms: u64,
    ) -> impl Iterator<Item = (&'a str, &'a [u8])> {
        let by_then = move |key: &str| self.landed_ms.get(key).is_some_and(|ms| *ms <= at_ms);
        self.bucket
            .under(prefix)
            .filter(move |(key, _)| by_then(key))
    }
    /// What the bucket's change files add up to, read by the replay's own parser.
    pub fn stored_files(&self) -> Result<StoredFiles, String> {
        let mut total = StoredFiles::default();
        for (key, bytes) in self.bucket.under("actors/") {
            if let Some(name) = replay::parse_file_key(key) {
                total.files += 1;
                total.snapshots += u64::from(name.snapshot);
                total.bytes += bytes.len() as u64;
                total.pages += replay::page_count(bytes)? as u64;
            }
        }
        Ok(total)
    }
    pub fn operations(&self) -> impl Iterator<Item = (IoId, &Operation, bool)> {
        self.io
            .iter()
            .map(|(id, f)| (*id, &f.op, f.result.is_some()))
    }
    fn deliverable(&self, id: IoId) -> bool {
        let p = id.process();
        !self
            .nodes
            .get(&p.node)
            .is_some_and(|h| h.node.process() == p && h.paused)
    }
    /// A process in the middle of a restore, when a journal is being recorded.
    ///
    /// `ownership.qnt` models a restore as one atomic read. So that one restore can equal
    /// one read, these runs apply no other request between its listing and its last GET.
    fn atomic_restore(&self) -> Option<Process> {
        self.journal.as_ref()?;
        self.nodes
            .values()
            .find(|h| {
                !h.paused
                    && h.node
                        .storage()
                        .actors()
                        .any(|a| !h.node.status(&a.actor).active)
            })
            .map(|h| h.node.process())
    }
    /// Every enabled Apply and Deliver, and every capture a node wants.
    #[must_use]
    pub fn io_steps(&self) -> Vec<Step> {
        let restoring = self.atomic_restore();
        let mut steps: Vec<Step> = self
            .io
            .iter()
            .filter_map(|(&id, f)| {
                if f.result.is_some() {
                    self.deliverable(id).then_some(Step::Deliver(id))
                } else {
                    let mine = matches!(id, IoId::Storage(r) if Some(r.process) == restoring);
                    ((restoring.is_none() || mine) && self.wall >= f.not_before)
                        .then_some(Step::Apply(id))
                }
            })
            .collect();
        for (&n, h) in self
            .nodes
            .iter()
            .filter(|(_, h)| !h.paused && h.node.engine().is_none())
        {
            for a in h.node.storage().actors() {
                if h.wants_capture(&a.actor) {
                    steps.push(Step::Capture(n, a.actor.clone(), false));
                }
            }
        }
        steps
    }
    /// Every enabled Lose and Drop.
    #[must_use]
    pub fn loss_steps(&self) -> Vec<Step> {
        self.io
            .iter()
            .filter(|(id, f)| self.deliverable(**id) && self.wall >= f.not_before)
            .map(|(&id, f)| {
                if f.result.is_some() {
                    Step::Lose(id)
                } else {
                    Step::Drop(id)
                }
            })
            .collect()
    }
    /// Run all outstanding I/O to completion in a seeded order.
    pub fn drain(&mut self, rng: &mut Schedule) -> Result<(), String> {
        for _ in 0..1000 {
            let options = self.io_steps();
            if options.is_empty() {
                return Ok(());
            }
            self.step(options[rng.choose(options.len())].clone())?;
        }
        Err("I/O did not quiesce after 1000 steps".into())
    }
    pub fn replay(&mut self, steps: &[Step]) -> Result<(), String> {
        for step in steps {
            self.step(step.clone())?;
        }
        Ok(())
    }
    /// Keep everything each router says from now on, for whoever checks a run from outside.
    pub fn record_outputs(&mut self) {
        self.router_log = Some(vec![]);
    }
    /// What the routers have said since the last time this was asked.
    pub fn take_outputs(&mut self) -> Vec<(u64, temperd_messaging::router::Output)> {
        self.router_log
            .as_mut()
            .map(std::mem::take)
            .unwrap_or_default()
    }
    /// The rows this node's database holds under a prefix, as committed. `None` while a handler
    /// has it open or the database is not here.
    pub fn committed_rows(
        &self,
        node: u64,
        actor: &str,
        prefix: &[u8],
    ) -> Result<Option<Vec<Row>>, String> {
        let Some(slot) = self.slot_to_read(node, actor)? else {
            return Ok(None);
        };
        Ok(Some(slot.observe(|txn| txn.list(prefix))?))
    }
    /// The epoch the next claim of this actor (by its runtime name) takes: one above the owner record's, as ownership
    /// proposes it (`Ownership::propose_owner`), or 1 where no record is written yet.
    #[must_use]
    pub fn next_claim_epoch(&self, actor: &str) -> u64 {
        self.owner_of(actor)
            .map_or(0, |owner| owner.epoch)
            .saturating_add(1)
    }
    /// This node's next claim of this actor (by its runtime name) would reuse the local files its process let go, by
    /// production's own rule (`Storage::reuses`): its process evicted the actor at the epoch just below the next
    /// claim's, so nobody claimed it since. A node that is not up has no process, and a process starts with nothing to
    /// reuse (a stop clears it), so its next claim restores from the bucket.
    #[must_use]
    pub fn next_claim_reuses(&self, node: u64, actor: &str) -> bool {
        self.nodes
            .get(&node)
            .is_some_and(|h| h.node.storage().reuses(actor, self.next_claim_epoch(actor)))
    }
    /// This node's last copy of this actor (by its runtime name) is gone for good (v2's own patch, decision 188; hub
    /// for Rita, 28 November): the node holds no database of the actor open and has no claim of it under way (its
    /// ownership claims or holds it, or its storage is bringing it in), and its next claim would not reuse what it let
    /// go ([`Self::next_claim_reuses`]), so that claim restores from the bucket over it and no read of that copy there
    /// is to come. One rule, production's: a copy the node dropped as bad, one its node's
    /// process ended under (stopped, crashed or lost with its disk) and one another claim has fenced off since are
    /// all such copies.
    #[must_use]
    pub fn gone_for_good(&self, node: u64, actor: &str) -> bool {
        let in_use = self.nodes.get(&node).is_some_and(|h| {
            h.local.has(actor)
                || h.node.activation(actor).is_some()
                || h.node.ownership().claims(actor)
        });
        !in_use && !self.next_claim_reuses(node, actor)
    }
    /// A fault has changed this node's disk where it lay since the disk was last lost, by the records of what landed.
    #[must_use]
    pub fn disk_changed(&self, node: u64) -> bool {
        let mut changed = false;
        for record in self.landed.iter().filter(|record| record.node == node) {
            match record.harm {
                Harm::DiskCorrupted => changed = true,
                Harm::LostWithDisk => changed = false,
                _ => {}
            }
        }
        changed
    }
    /// Every row of this database, read by the harness as an observer, which marks nothing, so what the node finds is
    /// its own reads' alone. None, with `changed` covered, when that read met what this process never wrote on a disk a
    /// landed fault changed ([`Self::disk_changed`]): the run put that change there, and the node's own reads mark it
    /// and restore the actor from the bucket. Any other failed read ends the run.
    fn rows_read_back(
        &mut self,
        node: u64,
        slot: &temperd_storage::local::Slot,
        changed: &'static str,
    ) -> Result<Option<Vec<Row>>, String> {
        let (read, seen) = slot.observe_seen(|txn| txn.list(b""));
        match read {
            Ok(rows) => Ok(Some(rows)),
            Err(_) if seen && self.disk_changed(node) => {
                self.coverage.insert(changed);
                Ok(None)
            }
            Err(failure) => Err(failure.into()),
        }
    }
    /// As [`Self::committed_rows`], with how the read failed as the storage has it (a lock a handler's panic poisoned,
    /// which fails every call on this database until a rollback; the storage's own failure, whose kind says whether
    /// the disk refused the read; or `ReadFailed::Damaged`, below), read as an observer of the node reads it (v2's own
    /// patch, decision 217):
    /// from the node's disk, outside every connection the node has, so that no read is counted against the disk, no
    /// fault is taken, and no page of any connection is read, warmed or pushed out of SQLite's cache, which every
    /// connection in the process shares. What it reads is the database file and the committed part of its write-ahead
    /// log, by SQLite's own rules for which frames count (`temperd_storage::wal::Wal`), which is what a reader of the
    /// database sees, and SQLite reads the rows from that image in memory (`replay::read_rows`). It reads them again
    /// only once a file is not as it was. A read the disk would fail now fails here too, as SQLite reports a failed
    /// read (`SimDisk::reads_go_wrong`), though the disk's own cache-less read is all it has: so it fails wherever the
    /// disk fails reads, where a node's connection fails only on a page it has to fetch.
    pub fn observed_rows_or_failure(
        &self,
        node: u64,
        actor: &str,
        prefix: &[u8],
    ) -> Result<Option<Vec<Row>>, ReadFailed> {
        let Some(slot) = self
            .slot_to_read(node, actor)
            .map_err(ReadFailed::Storage)?
        else {
            return Ok(None);
        };
        if slot.is_closed() {
            return Ok(None);
        }
        if let Err(failure) = slot.writer() {
            return Err(ReadFailed::Poisoned(failure));
        }
        let (Some(h), Some(disk)) = (self.nodes.get(&node), self.disks.get(&node)) else {
            return Ok(None);
        };
        use temperd_storage::failure::{Failure, FailureKind};
        if let Some(failed) = read_goes_wrong(disk) {
            return Err(failed);
        }
        let mut observed = self.observed.borrow_mut();
        let seen = observed.entry((node, actor.to_owned())).or_default();
        // The files are as they were when the disk has seen no change since; else they are looked at whole, by their
        // paths, which only then are worked out.
        let changes = disk.changes();
        if seen.changes != Some(changes) {
            let db = temperd_storage::db::ActorDb::path(&h.local.dir(actor));
            let log = h.local.log_path(actor);
            let same = seen.changes.is_some()
                && disk.image_is(&db, &seen.db)
                && disk.image_is(&log, &seen.log);
            if !same {
                let (db_now, log_now) = (disk.image(&db), disk.image(&log));
                let rows = match replay::read_rows_apart(committed_image(&db_now, &log_now)) {
                    Ok(rows) => rows,
                    // SQLite calls the image corrupt, or its schema is not temperd's own, on a disk a landed fault
                    // changed: the run flipped that byte, and the node's own reads and open take such an answer as
                    // damage (`temperd_storage::written::corrupt`, `temperd_storage::db::foreign_schema`).
                    Err(unread) if unread.corrupt && self.disk_changed(node) => {
                        let failure = Failure::new(FailureKind::DiskRefused, unread.said);
                        return Err(ReadFailed::Damaged(failure));
                    }
                    Err(unread) => {
                        let failure = Failure::new(FailureKind::Other, unread.said);
                        return Err(ReadFailed::Storage(failure));
                    }
                };
                let sums = rows
                    .iter()
                    .map(|(_, value)| temperd_storage::written::sum(value));
                *seen = ObservedFiles {
                    changes: None,
                    db: db_now,
                    log: log_now,
                    sums: sums.collect(),
                    rows,
                };
            }
            seen.changes = Some(changes);
        }
        let picked = seen.rows.iter().zip(&seen.sums);
        let picked: Vec<(&Row, u64)> = picked
            .filter(|((key, _), _)| key.starts_with(prefix))
            .map(|(row, sum)| (row, *sum))
            .collect();
        let read: Vec<(&[u8], u64)> = picked
            .iter()
            .map(|((key, _), sum)| (key.as_slice(), *sum))
            .collect();
        // Held to what the node's process committed (DST-FINDINGS 6), from its record in memory, which reads no disk
        // and no page cache: rows it never wrote, on a disk this run's record says a fault changed, are `Damaged`; on
        // any other disk they are the program's own doing, and the rows are given as read, as main gave them.
        let held = slot
            .writer()
            .map_err(ReadFailed::Poisoned)?
            .holds_committed(prefix, &read);
        let rows: Vec<Row> = picked.into_iter().map(|(row, _)| row.clone()).collect();
        drop(observed);
        match held {
            Err(failure) if self.disk_changed(node) => Err(ReadFailed::Damaged(failure)),
            _ => Ok(Some(rows)),
        }
    }
    /// This node's rows of this actor under a prefix, as the node would read them on its next claim of the actor (v2's own
    /// patch, decision 188; t-v2-corrupt-is-damage). The node's database file and log, as its disk holds them now, are
    /// copied to a disk of their own, which draws no fault, opened there by production's reuse
    /// (`LocalActors::reuse_held_to`), and read.
    ///
    /// - A copy the node holds now is read so. On a disk a landed fault changed where it lay (`Self::disk_changed`), the
    ///   reuse is held at its first snapshot to the pages the node's capturer keeps, as a reuse is held to what its
    ///   database kept when it was let go, and where the reuse or the read finds the copy damaged (it fails as the
    ///   disk's, on a disk that draws no fault, or the read met what was never written), the actor is restored from the
    ///   bucket by production's plan and install, as the next claim restores it, and read there; what that restore holds
    ///   must be what the node's process committed under the prefix (`Writer::holds_committed`), or the read is
    ///   `Damaged`. On any other disk nothing is excused: the files are opened as they lie, held to nothing kept, and any
    ///   failure is the read's, as on a changed disk a failure that is not damage is.
    /// - A copy that left the node, its files still on a disk a landed fault changed, is read so where its next claim
    ///   would reuse it (`Storage::activate`): its reuse marker says nobody claimed the actor since it let the copy go
    ///   (the owner record's epoch is the one it evicted at). Its files are reused, held to the pages it kept when it
    ///   let them go, and restored from the bucket where they read as damage; no record of what the process committed is
    ///   left to hold that restore to. Any other copy that left is `None`, as the node shows no log of it: whether such
    ///   a copy is gone for good is `World::let_go_for_good`'s to say, not this read's.
    ///
    /// `None` where the node has no files of the actor to reuse, or a handler on them now; a read the node's disk fails now fails
    /// as [`Self::observed_rows_or_failure`]'s does. It reads the node's disk images, its kept pages, its record of what
    /// it committed, its reuse marker, the owner record and the bucket, and the copy is gone once read.
    pub fn reopened_rows_or_failure(
        &self,
        node: u64,
        actor: &str,
        prefix: &[u8],
    ) -> Result<Option<Vec<Row>>, ReadFailed> {
        use temperd_storage::failure::{Failure, FailureKind};
        let (Some(h), Some(disk), Some(clock)) = (
            self.nodes.get(&node),
            self.disks.get(&node),
            self.clocks.get(&node),
        ) else {
            return Ok(None);
        };
        if h.local.in_handler(actor) {
            return Ok(None);
        }
        let changed = self.disk_changed(node);
        let held = self
            .slot_to_read(node, actor)
            .map_err(ReadFailed::Storage)?;
        let files = [
            temperd_storage::db::ActorDb::path(&h.local.dir(actor)),
            h.local.log_path(actor),
        ];
        let (activation, kept) = if let Some(slot) = &held {
            if slot.is_closed() {
                return Ok(None);
            }
            if let Err(failure) = slot.writer() {
                return Err(ReadFailed::Poisoned(failure));
            }
            let Some(activation) = h.node.activation(actor).cloned() else {
                return Ok(None);
            };
            let kept = if changed { slot.kept_pages() } else { None };
            (activation, kept)
        } else {
            if !changed || disk.image(&files[0]).is_empty() {
                return Ok(None);
            }
            if !self.next_claim_reuses(node, actor) {
                return Ok(None);
            }
            // Its next claim's, as the owner record stands once claims have settled (the run's end, after its quiet
            // phase): a claim in flight that the record does not show yet is not read here.
            let activation = Activation {
                actor: actor.to_owned(),
                holder: h.node.process(),
                epoch: self.next_claim_epoch(actor),
            };
            (activation, h.local.let_go_pages(actor))
        };
        if let Some(failed) = read_goes_wrong(disk) {
            return Err(failed);
        }
        let clock: Arc<dyn Clock> = clock.clone();
        let copy = SimDisk::new("temperd-dst-reopened", node, clock);
        let local = LocalActors::new(local_disk(&copy), NODE_ROOT, self.config);
        for path in &files {
            let bytes = disk.image(path);
            if !bytes.is_empty() {
                copy.write(path, &bytes);
            }
        }
        let reused = local
            .reuse_held_to(&activation, kept, self.wall)
            .and_then(|_| {
                let (rows, seen) = local.slot(actor)?.observe_seen(|txn| txn.list(prefix));
                match rows {
                    Err(failure) if seen => {
                        Err(Failure::new(FailureKind::DiskRefused, failure.said))
                    }
                    rows => rows,
                }
            });
        let rows = match reused {
            Err(failure) if changed && failure.kind == FailureKind::DiskRefused => self
                .restored_rows(&local, &activation, prefix)
                .and_then(|rows| {
                    if let Some(slot) = &held {
                        let sums: Vec<u64> = rows
                            .iter()
                            .map(|(_, value)| temperd_storage::written::sum(value))
                            .collect();
                        let read: Vec<(&[u8], u64)> = rows
                            .iter()
                            .zip(&sums)
                            .map(|((key, _), sum)| (key.as_slice(), *sum))
                            .collect();
                        slot.writer()?.holds_committed(prefix, &read)?;
                    }
                    Ok(rows)
                })
                .map_err(|failure| match failure.kind {
                    FailureKind::DiskRefused => ReadFailed::Damaged(failure),
                    _ => ReadFailed::Storage(failure),
                }),
            reused => reused.map_err(ReadFailed::Storage),
        };
        local.close_all();
        rows.map(Some)
    }
    /// This actor's rows under a prefix, restored into `local` from the bucket as a claim restores it: production's plan
    /// over the bucket's listing of the actor's files, the objects it names, and production's install.
    fn restored_rows(
        &self,
        local: &LocalActors,
        activation: &Activation,
        prefix: &[u8],
    ) -> std::result::Result<Vec<Row>, temperd_storage::failure::Failure> {
        use temperd_storage::names::{list_prefix, object_key, parse_key, plan_restore};
        let actor = activation.actor.as_str();
        let listed: Vec<_> = self
            .bucket
            .under(&list_prefix(actor))
            .filter_map(|(key, _)| parse_key(actor, key))
            .collect();
        let plan = plan_restore(&listed);
        let objects: Vec<Vec<u8>> = plan
            .iter()
            .flat_map(|plan| plan.objects.iter())
            .filter_map(|name| {
                let key = object_key(actor, *name);
                self.bucket
                    .under(&key)
                    .find(|(at, _)| *at == key)
                    .map(|(_, bytes)| bytes.to_vec())
            })
            .collect();
        local.install(activation, plan.as_ref(), &objects, self.wall)?;
        local.slot(actor)?.observe(|txn| txn.list(prefix))
    }
    /// As [`Self::committed_rows`], read as an observer reads it ([`Self::observed_rows_or_failure`]).
    pub fn observed_rows(
        &self,
        node: u64,
        actor: &str,
        prefix: &[u8],
    ) -> Result<Option<Vec<Row>>, String> {
        match self.observed_rows_or_failure(node, actor, prefix) {
            Ok(rows) => Ok(rows),
            Err(
                ReadFailed::Poisoned(failure)
                | ReadFailed::Storage(failure)
                | ReadFailed::Damaged(failure),
            ) => Err(failure.to_string()),
        }
    }
    /// The database of this actor on this node, if it is here and no handler has it open.
    fn slot_to_read(
        &self,
        node: u64,
        actor: &str,
    ) -> Result<Option<Arc<temperd_storage::local::Slot>>, temperd_storage::failure::Failure> {
        let Some(h) = self.nodes.get(&node) else {
            return Ok(None);
        };
        if !h.local.has(actor) || h.local.in_handler(actor) {
            return Ok(None);
        }
        h.local.slot(actor).map(Some)
    }
    /// The timers this node's database holds, as committed, by name. `None` while a handler has it
    /// open or the database is not here.
    pub fn committed_timers(&self, node: u64, actor: &str) -> Result<Option<Vec<String>>, String> {
        let Some(h) = self.nodes.get(&node) else {
            return Ok(None);
        };
        if !h.local.has(actor) || h.local.in_handler(actor) {
            return Ok(None);
        }
        let rows = h.local.slot(actor)?.observe(|txn| txn.timers())?;
        Ok(Some(rows.into_iter().map(|row| row.name).collect()))
    }
    /// This, run under this node's own clock and this life's draws, as what runs on that node reads time and draws. A
    /// node that is down runs nothing, and then what reads a clock or draws panics, as anywhere outside a node.
    pub fn on_its_clock<T>(&self, node: u64, work: impl FnOnce() -> T) -> T {
        match self.nodes.get(&node) {
            Some(h) => scope(h.sources.clone(), work),
            None => work(),
        }
    }
    /// What this node's code draws now through the determinism SDK, as anything the node runs draws it: the next value of
    /// its life's own stream. None while the node is down, since nothing runs there.
    #[must_use]
    pub fn drawn_on(&self, node: u64) -> Option<u64> {
        let h = self.nodes.get(&node)?;
        Some(scope(
            h.sources.clone(),
            temper_sdk::determinism::rand::random::<u64>,
        ))
    }
    /// What this node's listing of an actor's files found, once it has ended: `None` inside if it failed. Told once.
    pub fn listing_ended(&mut self, id: IoId) -> Option<Option<bool>> {
        self.listings_ended.remove(&id)
    }
    /// This request is out and may reach the bucket now: it has been sent, its wait is over, and nothing has answered it.
    #[must_use]
    pub fn unanswered(&self, id: IoId) -> bool {
        self.io
            .get(&id)
            .is_some_and(|f| f.result.is_none() && self.wall >= f.not_before)
    }
    /// Every object the bucket holds for this actor, under its own folder: an actor whose name starts with this
    /// one's is another actor.
    #[must_use]
    pub fn stored_keys(&self, actor: &str) -> Vec<String> {
        let prefix = format!("{}/", actor_prefix(actor));
        self.bucket
            .under(&prefix)
            .map(|(key, _)| key.to_owned())
            .collect()
    }
    /// The first page of a listing under this prefix, as the bucket answers a request for it now. What a node's request handler
    /// reads before anything claims an actor (`temperd_runtime::node::Node::has_files`).
    #[must_use]
    pub fn first_page(&self, prefix: &str) -> Response {
        self.bucket.list_page(prefix, None)
    }
    /// What the bucket answers this read with now, as `MemoryBucket::execute` would, for a reader that only
    /// looks (a node's facts, `temperd_execution::facts`). Nothing for an operation that writes.
    #[must_use]
    pub fn read_now(&self, operation: &Operation) -> Option<Response> {
        self.bucket.read_now(operation)
    }
    /// The actor a key's `actors/<segment>` names: the segment read back as `actor_segment` wrote it, or for a
    /// shortened one, which names it only by a digest, the name its owner record holds: the record being written, if
    /// this is its write, or else the bucket's.
    #[must_use]
    pub fn actor_in_key(&self, prefix: &str, written: Option<&[u8]>) -> Option<String> {
        let segment = prefix.strip_prefix("actors/")?;
        if temperd_ownership::is_shortened(segment) {
            let key = format!("{prefix}/owner.json");
            let stored = || {
                self.bucket
                    .under(&key)
                    .find(|(at, _)| *at == key)
                    .map(|(_, bytes)| bytes)
            };
            return temperd_ownership::named_in(segment, written.or_else(stored)?);
        }
        let mut bytes = vec![];
        let mut rest = segment.bytes();
        while let Some(byte) = rest.next() {
            if byte == b'%' {
                let (high, low) = (char::from(rest.next()?), char::from(rest.next()?));
                bytes.push(u8::try_from(high.to_digit(16)? * 16 + low.to_digit(16)?).ok()?);
            } else {
                bytes.push(byte);
            }
        }
        String::from_utf8(bytes).ok()
    }
    /// The actors whose names start with this, that the bucket has an owner record for.
    #[must_use]
    pub fn actors_under(&self, start: &str) -> Vec<String> {
        let start = actor_prefix(start);
        let records = self.bucket.under(&start).filter_map(|(key, bytes)| {
            let segment = key.strip_prefix("actors/")?.strip_suffix("/owner.json")?;
            temperd_ownership::named_in(segment, bytes)
        });
        records.collect()
    }
    /// Every row this life of the node has on its board.
    #[must_use]
    pub fn board_rows(&self, node: u64) -> Vec<BoardRow> {
        self.nodes
            .get(&node)
            .map_or_else(Vec::new, |h| h.board.rows())
    }
    /// What this life of the node has on its board under this key.
    #[must_use]
    pub fn board_get(&self, node: u64, key: &[u8]) -> Option<Vec<u8>> {
        self.nodes.get(&node).and_then(|h| h.board.get(key))
    }
    /// Whether this life of the node has this row on its board.
    #[must_use]
    pub fn board_has(&self, node: u64, key: &[u8]) -> bool {
        self.board_get(node, key).is_some()
    }
    /// Whatever drives a node writes this on its board.
    pub fn board_put(&self, node: u64, key: &[u8], value: &[u8]) {
        if let Some(h) = self.nodes.get(&node) {
            h.board.put(key, value);
        }
    }
    /// Whatever drives a node takes this off its board.
    pub fn board_remove(&self, node: u64, key: &[u8]) {
        if let Some(h) = self.nodes.get(&node) {
            h.board.remove(key);
        }
    }
    /// Who the bucket's owner record names for this actor now.
    #[must_use]
    pub fn owner_of(&self, actor: &str) -> Option<Owner> {
        // Every check reads this on every step, and the bucket seldom changes between two.
        let changes = self.bucket.changes();
        let mut read = self.owners_read.borrow_mut();
        if let Some((at, owner)) = read.get(actor)
            && *at == changes
        {
            return owner.clone();
        }
        let owner: Option<Owner> = self.bucket.peek(&temperd_ownership::owner_key(actor));
        read.insert(actor.to_owned(), (changes, owner.clone()));
        owner
    }
    /// Capture model-level observations as this cluster executes. Begin on fresh state.
    pub fn record_observations(&mut self, actor: &str) -> Result<(), String> {
        if !self.trace.is_empty() || actor.is_empty() || self.journal.is_some() {
            return Err(
                "start one observation journal on a fresh cluster with a named actor".into(),
            );
        }
        self.journal = Some(observations::Journal::new(actor));
        Ok(())
    }
    #[must_use]
    pub const fn observations(&self) -> Option<&observations::Journal> {
        self.journal.as_ref()
    }
    /// Capture facts for `models/storage_observations.qnt`. Begin on fresh state.
    pub fn record_storage_observations(&mut self, actor: &str) -> Result<(), String> {
        if !self.trace.is_empty() {
            return Err("start a journal on a fresh cluster".into());
        }
        self.storage_journal = Some(storage_observations::StorageJournal::new(actor));
        Ok(())
    }
    #[must_use]
    pub const fn storage_observations(&self) -> Option<&storage_observations::StorageJournal> {
        self.storage_journal.as_ref()
    }
    /// Capture facts for `models/storage_pipeline_observations.qnt`. Begin on fresh state.
    pub fn record_pipeline_observations(&mut self, actor: &str) -> Result<(), String> {
        if !self.trace.is_empty() {
            return Err("start a journal on a fresh cluster".into());
        }
        self.pipeline_journal = Some(storage_observations::PipelineJournal::new(actor));
        Ok(())
    }
    #[must_use]
    pub const fn pipeline_observations(&self) -> Option<&storage_observations::PipelineJournal> {
        self.pipeline_journal.as_ref()
    }

    /// Capture facts for the Execution models. Begin on fresh state.
    pub fn record_execution_observations(&mut self) -> Result<(), String> {
        if !self.trace.is_empty() {
            return Err("start a journal on a fresh cluster".into());
        }
        self.execution_journal = Some(execution_observations::ExecutionJournal::new());
        Ok(())
    }
    #[must_use]
    pub const fn execution_observations(
        &self,
    ) -> Option<&execution_observations::ExecutionJournal> {
        self.execution_journal.as_ref()
    }

    /// Journal facts for `models/messaging_observations.qnt`.
    pub fn record_messaging_observations(&mut self) -> Result<(), String> {
        if !self.trace.is_empty() {
            return Err("start a journal on a fresh cluster".into());
        }
        self.messaging_journal = Some(messaging_observations::MessagingJournal::new());
        Ok(())
    }
    #[must_use]
    pub const fn messaging_observations(
        &self,
    ) -> Option<&messaging_observations::MessagingJournal> {
        self.messaging_journal.as_ref()
    }

    pub fn step(&mut self, s: Step) -> Result<(), String> {
        if let Some(mut journal) = self.journal.take() {
            let result = journal.record_step(self, &s);
            self.journal = Some(journal);
            result
        } else if let Some(mut journal) = self.storage_journal.take() {
            let result = journal.record_step(self, &s);
            self.storage_journal = Some(journal);
            result
        } else if let Some(mut journal) = self.pipeline_journal.take() {
            let result = journal.record_step(self, &s);
            self.pipeline_journal = Some(journal);
            result
        } else if let Some(mut journal) = self.execution_journal.take() {
            let result = journal.record_step(self, &s);
            self.execution_journal = Some(journal);
            result
        } else if let Some(mut journal) = self.messaging_journal.take() {
            let result = journal.record_step(self, &s);
            self.messaging_journal = Some(journal);
            result
        } else {
            self.apply_step(s)
        }
    }
    /// Check every core's own rules every this many steps and not on each, for a run of many thousands
    /// of actors, where each check reads every one of them that is loaded.
    pub const fn validate_cores_every(&mut self, steps: u64) {
        self.validate_every = steps;
    }
    /// Run one step, then check every core's own rules on every node.
    fn apply_step(&mut self, s: Step) -> Result<(), String> {
        let ran = self.run_step(s);
        let refused: Vec<(u64, u64)> = self
            .disks
            .iter()
            .map(|(node, disk)| (*node, disk.take_refused()))
            .filter(|(_, refused)| *refused > 0)
            .collect();
        for (node, refused) in refused {
            self.harmed(node, Harm::DiskFull);
            *self.refused.entry(node).or_default() += refused;
        }
        for (node, disk) in &self.disks {
            let opens = disk.take_refused_opens();
            if opens > 0 {
                *self.refused_opens.entry(*node).or_default() += opens;
            }
        }
        self.note_probes();
        ran?;
        self.steps_unvalidated += 1;
        if self.steps_unvalidated < self.validate_every {
            return Ok(());
        }
        self.steps_unvalidated = 0;
        self.validate_cores()
    }
    fn run_step(&mut self, s: Step) -> Result<(), String> {
        self.trace.push(s.clone());
        match s {
            Step::Boot(node) => self.boot(node),
            Step::UseRelease { node, release } => {
                if !self.releases.contains_key(&release) {
                    return Err(format!("no release {release}"));
                }
                self.node_release.insert(node, release);
                Ok(())
            }
            Step::Crash(n) => {
                if self.live(n) || self.node_recovering(n) {
                    self.harmed(n, Harm::Killed);
                }
                self.die(n, None)
            }
            Step::PowerLoss(n, seed) => self.die(n, Some(seed)),
            Step::LoseNode(n) => {
                if self.nodes.contains_key(&n) {
                    self.harmed(n, Harm::LostWithDisk);
                    self.die(n, None)?;
                }
                self.disks.remove(&n).ok_or("node never booted")?;
                // What an observer read of the lost disk goes with it: a new disk counts its changes from none.
                self.observed.borrow_mut().retain(|(node, _), _| *node != n);
                self.lost_power.remove(&n);
                self.coverage.insert("a node was lost with its disk");
                // A new machine comes up in its place, with a clock of its own.
                let clock = self.clocks.get(&n).ok_or("node never booted")?;
                clock.skew_ms.store(0, Ordering::Relaxed);
                clock.ahead_ms.store(0, Ordering::Relaxed);
                Ok(())
            }
            Step::CorruptDisk(n, seed) => {
                if self.disks.get(&n).ok_or("node never booted")?.corrupt(seed) {
                    self.harmed(n, Harm::DiskCorrupted);
                }
                Ok(())
            }
            Step::CorruptDiskBytes(n, bytes) => {
                if self
                    .disks
                    .get(&n)
                    .ok_or("node never booted")?
                    .corrupt_bytes(&bytes)
                    > 0
                {
                    self.harmed(n, Harm::DiskCorrupted);
                }
                Ok(())
            }
            Step::Pause(n) => {
                let wall = self.wall;
                let h = self.nodes.get_mut(&n).ok_or("node not booted")?;
                h.paused = true;
                h.paused_at_ms = wall;
                Ok(())
            }
            Step::Resume(n) => {
                let h = self.nodes.get_mut(&n).ok_or("node not booted")?;
                h.paused = false;
                let holds = h.node.storage().actors().next().is_some();
                if holds && self.wall > h.paused_at_ms {
                    self.harmed(n, Harm::HolderStalled);
                }
                Ok(())
            }
            Step::Advance(ms) => {
                self.advance(ms);
                Ok(())
            }
            Step::SkewWall(n, delta) => {
                self.audit.timers.skewed = true;
                let limit = self.skew_limit_ms();
                let run_wall = self.wall;
                let h = self.nodes.get(&n).ok_or("node not booted")?;
                // A jump ahead is its own and ends by itself, so skew is measured without it.
                let ahead = h.clock.ahead_ms.load(Ordering::Relaxed);
                let wall = h
                    .clock
                    .wall_ms
                    .load(Ordering::Relaxed)
                    .saturating_sub(ahead);
                let skewed = wall.saturating_add_signed(delta);
                let skewed = limit.map_or(skewed, |limit| {
                    skewed.clamp(
                        run_wall.saturating_sub(limit),
                        run_wall.saturating_add(limit),
                    )
                });
                let moved = skewed as i64 - wall as i64;
                h.clock
                    .wall_ms
                    .store(skewed.saturating_add(ahead), Ordering::Relaxed);
                let skew = h.clock.skew_ms.fetch_add(moved, Ordering::Relaxed) + moved;
                h.clock
                    .peak_skew_ms
                    .fetch_max(skew.unsigned_abs(), Ordering::Relaxed);
                if moved != 0 {
                    self.harmed(n, Harm::Skewed);
                }
                Ok(())
            }
            Step::ClockAhead(n, ms) => {
                self.audit.timers.skewed = true;
                let clock = self.clocks.get(&n).ok_or("node never booted")?;
                let before = clock.ahead_ms.swap(ms, Ordering::Relaxed);
                let wall = clock.wall_ms.load(Ordering::Relaxed);
                clock.wall_ms.store(
                    wall.saturating_sub(before).saturating_add(ms),
                    Ordering::Relaxed,
                );
                Ok(())
            }
            Step::Timer(n) => {
                self.dispatch(n, Input::Timer)?;
                match self.nodes.get(&n) {
                    Some(h) if h.node.engine().is_some() && self.next_wakeup_ms(n) == Some(0) => {
                        let now = h.now();
                        Err(format!(
                            "node {n} still asks for a timer after one ran: execution {:?}, \
                             ownership {:?}, storage {:?}",
                            h.node
                                .engine()
                                .and_then(|e| e.execution().next_wakeup_ms(now)),
                            h.node.ownership().next_wakeup_ms(now),
                            h.node.storage().next_wakeup_ms(now),
                        ))
                    }
                    _ => Ok(()),
                }
            }
            Step::Claim(n, a) => self.dispatch(
                n,
                Input::Owner(Event::Claim {
                    actor: a,
                    known: None,
                }),
            ),
            Step::Handoff(n, actor) => {
                let (h, a, now) = self.unpaused(n, &actor)?;
                let out = h.node.plain()?.hand_off(now, &a)?;
                self.process(n, out)
            }
            Step::Capture(n, actor, snapshot) => {
                let (h, a, _) = self.unpaused(n, &actor)?;
                h.node.plain()?;
                let file = h.capture(&a, snapshot)?;
                self.note_log(n, &actor);
                self.built(n, a, file)
            }
            Step::CaptureRelease(n, actor) => {
                let (h, _, _) = self.unpaused(n, &actor)?;
                h.node.plain()?;
                Ok(h.local.capture_release(&actor)?)
            }
            Step::CaptureAcquire(n, actor) => {
                let (h, _, _) = self.unpaused(n, &actor)?;
                h.node.plain()?;
                h.local.capture_acquire(&actor)?;
                self.note_log(n, &actor);
                Ok(())
            }
            Step::CapturePass(n, actor, snapshot) => {
                let (h, a, now) = self.unpaused(n, &actor)?;
                h.node.plain()?;
                let (txid, snapshot) = h
                    .node
                    .next_file(&a, snapshot)
                    .ok_or("this activation is not loaded")?;
                let file = h.local.capture_pass(&a, txid, snapshot, now.wall_ms)?;
                self.built(n, a, file)
            }
            Step::Checkpoint(n, actor) => {
                let (h, _, now) = self.unpaused(n, &actor)?;
                self.checkpoint_ran = h.local.checkpoint(now, &actor)?;
                if self.checkpoint_ran {
                    self.coverage.insert("checkpoint ran");
                }
                Ok(())
            }
            Step::Evict(n, actor) => {
                let (h, a, now) = self.unpaused(n, &actor)?;
                let out = h.node.plain()?.evict(now, &a)?;
                self.process(n, out)
            }
            Step::Configure(tuning) => {
                self.config = temperd_storage::Config {
                    snapshot_files: tuning.snapshot_files,
                    snapshot_bytes: tuning.snapshot_bytes,
                    checkpoint_pages: tuning.checkpoint_pages,
                    timing: tuning.timing,
                    ..temperd_storage::Config::default()
                };
                self.disk_seed = tuning.disk_seed;
                self.draw_seed = tuning.draw_seed;
                if tuning.instant_retries {
                    self.config.retry_base_ms = 0;
                    self.config.retry_max_ms = 0;
                }
                self.peers_look_dead = tuning.peers_look_dead;
                Ok(())
            }
            Step::Begin(id) => self.begin(id),
            Step::Spill(id) => self.spill(id),
            Step::Abort(id) => self.abort(id),
            Step::Corrupt(id) => self.corrupt(id),
            Step::ApplyHiding(id, hidden) => self.apply_hiding(id, &hidden),
            Step::Close(n, actor) => {
                let (h, a, now) = self.unpaused(n, &actor)?;
                if h.local.in_handler(&actor) {
                    return Err("the actor has work outstanding".into());
                }
                let out = h.node.plain()?.close(now, &a)?;
                self.process(n, out)
            }
            Step::Invoke {
                node,
                actor,
                id,
                write,
            } => self.audit.invoke(node, actor, id, write, self.trace.len()),
            Step::Handle(id) => self.handle(id),
            Step::ListFiles {
                node,
                sequence,
                actor,
            } => {
                let h = self.nodes.get(&node).ok_or("node not booted")?;
                if h.paused {
                    return Err("node paused".into());
                }
                let id = IoId::Listing(temperd_ownership::RequestId {
                    process: h.node.process(),
                    sequence,
                });
                let listing = Listing::of(&actor);
                let first = listing.next_ask();
                self.listings.insert(id, listing);
                self.process(node, vec![Output::Send(id, first)])
            }
            Step::Apply(id) => self.apply(id),
            Step::Deliver(id) => self.deliver(id, Outcome::Delivered),
            Step::Lose(id) => self.deliver(id, Outcome::Lost),
            Step::Drop(id) => self.deliver(id, Outcome::Dropped),
            Step::Refuse(id) => self.deliver(id, Outcome::Refused),
            Step::Plant(key, bytes) => {
                match self
                    .bucket
                    .execute(&Operation::put(key.clone(), Condition::Absent, bytes))
                {
                    Response::Stored { .. } => Ok(()),
                    r => Err(format!("planting {key}: {r:?}")),
                }
            }
            Step::Timeout(id) => {
                let f = self.io.get(&id).ok_or("unknown request")?;
                if f.result.is_some() {
                    return Err("the store already answered this request".into());
                }
                let response = Response::Failed("request timed out".into());
                self.dispatch(id.process().node, Input::Completed(id, response))
            }
            Step::UseEngine(tuning) => {
                self.exec_tuning = Some(tuning);
                Ok(())
            }
            Step::Receive {
                node,
                actor,
                id,
                program,
                limit_ms,
            } => self.receive(node, actor, id, &program, limit_ms),
            Step::Poll(n, work) => self.poll(n, work),
            Step::Wake(n, work) => self.wake(n, work),
            Step::Block(n, work) => self.set_blocked(n, work, true),
            Step::Unblock(n, work) => self.set_blocked(n, work, false),
            Step::Work(n, work) => self.run_job(n, work),
            Step::Report(n, work) => self.report(n, work),
            Step::LoadDirectly {
                node,
                actor,
                id,
                program,
            } => self.load_directly(node, actor, id, &program),
            Step::Shutdown(n) => self.engine_step(n, EngineInput::Shutdown),
            Step::FailHook(n, work) => self.fail_hook(n, work),
            Step::FailDisk(n, work) => self.fail_disk(n, work),
            Step::Scan(n) => self.engine_step(n, EngineInput::Scan),
            Step::DeliverWake { node, actor, entry } => {
                self.take_wake(&actor, &entry)?;
                self.engine_step(node, EngineInput::Wake { actor, entry })
            }
            Step::WakeArrives { node, actor, entry } => {
                self.engine_step(node, EngineInput::Wake { actor, entry })
            }
            Step::DeliverTimer {
                actor,
                timer,
                again,
            } => {
                self.deliver_timer.insert(actor, (timer, again));
                Ok(())
            }
            Step::Load(node, actor) => self.engine_step(node, EngineInput::Load { actor }),
            Step::LoseWake { actor, entry } => {
                self.coverage.insert("a wake was lost on its way");
                self.take_wake(&actor, &entry)
            }
            Step::UseRouter(tuning) => {
                self.messaging_tuning = tuning;
                Ok(())
            }
            Step::Send {
                node,
                actor,
                id,
                program,
                limit_ms,
                wait_ms,
                has_caller,
                retry_ms,
                live,
            } => self.send(
                node, actor, id, &program, limit_ms, wait_ms, has_caller, retry_ms, live,
            ),
            Step::NetOpen(from, to) => self.net_open(from, to),
            Step::NetRefuseOpen(from, to) => self.net_refuse_open(from, to),
            Step::NetBreak(from, to) => self.net_break(from, to),
            Step::NetStall(from, to) => self.net_stall(from, to),
            Step::NetAnswersAgain(from, to) => {
                self.net.answers_again((from, to));
                Ok(())
            }
            Step::NetCarry(frame) => {
                self.pay_for_network();
                self.net_carry(frame, false)
            }
            Step::NetPass(frame) => {
                self.pay_for_network();
                self.net_carry(frame, true)
            }
            Step::NetCopy(frame) => self.net.duplicate(frame),
            Step::LoseSyncs(n, on) => {
                self.disks
                    .get(&n)
                    .ok_or("node never booted")?
                    .lose_syncs(on);
                Ok(())
            }
            Step::CrashInWork(n, work, writes, power_loss) => {
                let kind = self.job_kind(n, work).ok_or("no such work")?;
                let disk = self.disks.get(&n).ok_or("node never booted")?.clone();
                let before = disk.writes();
                disk.fail_after_writes(writes);
                let ran = self.run_job(n, work);
                if disk.take_ran_out() {
                    self.coverage.insert("a crash came between two writes");
                    self.work_crashes.push(WorkCrash {
                        node: n,
                        kind,
                        writes_landed: disk.writes() - before,
                    });
                    let harm = match kind {
                        exec::JobKind::Commit => Harm::DiedInCommit,
                        _ => Harm::DiedInWork,
                    };
                    self.harmed(n, harm);
                } else {
                    ran?;
                }
                self.die(n, power_loss)
            }
            Step::NetLose(frame) => {
                let to = self.net.frames.get(&frame).map(|f| f.to.node);
                self.net.lose(frame)?;
                if let Some(to) = to {
                    self.harmed(to, Harm::FrameLost);
                }
                Ok(())
            }
            Step::NetSplit(side) => self.net_split(side),
            Step::NetHold(frame, until_ms) => self.net.hold(frame, until_ms),
            Step::NetAnswer(stream) => {
                self.pay_for_network();
                self.net_answer(stream)
            }
            Step::FailReads(n, on) => {
                let disk = self.disks.get(&n).ok_or("node never booted")?.clone();
                disk.fail_reads(on);
                self.note_reads_gone_wrong(n, &disk);
                Ok(())
            }
            Step::RefuseNextRead(n, on) => {
                let disk = self.disks.get(&n).ok_or("node never booted")?.clone();
                disk.refuse_next_read(on);
                self.note_reads_gone_wrong(n, &disk);
                Ok(())
            }
            Step::ContendEntries(n, count) => {
                self.contending.insert(n, count);
                Ok(())
            }
            Step::HoldOpenFiles(most) => {
                self.open_files_most = most;
                for disk in self.disks.values() {
                    disk.hold_open_files(most);
                }
                Ok(())
            }
            Step::FillDisk(n, room) => {
                self.coverage.insert("a disk filled or got its room back");
                match room {
                    Some(room) => {
                        let room = usize::try_from(room).unwrap_or(usize::MAX);
                        self.disks
                            .get(&n)
                            .ok_or("node never booted")?
                            .fill(Some(room));
                        Ok(())
                    }
                    None => self.free_disk(n),
                }
            }
            Step::SlowStore(seed) => {
                self.make_store_slow(seed);
                Ok(())
            }
            Step::SlowNetwork(seed) => {
                self.make_network_slow(seed);
                Ok(())
            }
            Step::TearRead(id) => self.deliver_torn(id),
            Step::TearDiskWork(n, work) => self.run_job_tearing_reads(n, work),
            Step::NoRoom(n, for_ms) => self.fill_disk(n, for_ms),
            Step::FreeDisk(n) => self.free_disk(n),
            Step::Pin(n, actor) => self.engine_step(n, EngineInput::Pin { actor }),
            Step::Unpin(n, actor) => self.engine_step(n, EngineInput::Unpin { actor }),
            Step::LetGo(n, actor) => self.engine_step(n, EngineInput::LetGo { actor }),
            Step::Adopt { node, app, change } => {
                self.adopted
                    .entry(node)
                    .or_default()
                    .push((app.clone(), change));
                if self.nodes.get(&node).is_some_and(|h| !h.paused) {
                    self.engine_step(node, EngineInput::Owner(Event::Adopt { app, change }))
                } else {
                    Ok(())
                }
            }
            Step::Revoke { by, node } => {
                self.engine_step(by, EngineInput::Owner(Event::Revoke(node)))
            }
            Step::Revoked(n) => self.engine_step(n, EngineInput::Owner(Event::Revoked)),
            Step::Outside(operations) => self.run_outside(&operations),
        }
    }
    /// What a read of this disk that went wrong did, since this last asked.
    fn note_reads_gone_wrong(&mut self, node: u64, disk: &temperd_simdisk::SimDisk) {
        if disk.take_failed_reads() > 0 {
            self.coverage.insert("a read of a disk went wrong");
            self.harmed(node, Harm::ReadFailed);
        }
    }
    /// How many timer entries have heard S3's 409 from a [`Step::ContendEntries`].
    #[must_use]
    pub const fn entries_contended(&self) -> u64 {
        self.entries_contended
    }
    /// How many writes this node's disk has refused for lack of room since the last time this asked.
    #[must_use]
    pub fn take_disk_refusals(&mut self, node: u64) -> u64 {
        self.refused.remove(&node).unwrap_or(0)
    }
    /// How many opens this node's disk has refused because its process's file table was full, since the last time
    /// this asked (`Step::HoldOpenFiles`).
    #[must_use]
    pub fn take_refused_opens(&mut self, node: u64) -> u64 {
        self.refused_opens.remove(&node).unwrap_or(0)
    }
    /// The most files this node's process held open at once since its file table was last set (v2's own patch).
    #[must_use]
    pub fn most_open_files(&self, node: u64) -> u64 {
        self.disks.get(&node).map_or(0, SimDisk::most_open_handles)
    }
    /// Caps each actor's database at this many bytes, below storage's own default, after `Step::Configure` set the rest
    /// of storage's config (v2's own patch, t-v2-dst-small-caps): v2's simulator under its small-cap profile. It is no
    /// step, so a run that never asks it takes the steps, and has the trace, it had before.
    pub fn cap_actor_databases(&mut self, bytes: u64) {
        self.config.max_db_bytes = bytes;
    }
    /// How many of those were plain file writes, since the last time this asked.
    #[must_use]
    pub fn take_file_refusals(&self, node: u64) -> u64 {
        self.disks.get(&node).map_or(0, SimDisk::take_refused_files)
    }
    /// This node's disk has filled and has not got its room back.
    #[must_use]
    pub fn disk_is_filled(&self, node: u64) -> bool {
        self.disks.get(&node).is_some_and(SimDisk::is_filled)
    }
    /// This node holds the scanner's election now, so a scan of the wake entries is its to run.
    #[must_use]
    pub fn is_scanner(&self, node: u64) -> bool {
        self.nodes.get(&node).is_some_and(|h| {
            h.node
                .engine()
                .is_some_and(|engine| engine.timers().is_scanner(h.now()))
        })
    }
    /// The code probes this node's process has taken, whoever is asking.
    #[must_use]
    /// The wakes on their way from this node, each by its actor and its entry.
    pub fn wakes_out_of(&self, node: u64) -> Vec<(String, String)> {
        let Some(router) = self.nodes.get(&node).and_then(|h| h.node.router()) else {
            return vec![];
        };
        let wakes = router.messaging().wakes_out();
        wakes
            .map(|(actor, entry)| (actor.to_owned(), entry.to_owned()))
            .collect()
    }
    pub fn probes_of(&self, node: u64) -> Vec<&'static str> {
        self.nodes.get(&node).map_or_else(Vec::new, Host::probes)
    }
    /// The same probes as bits, which tell cheaply that a process has taken no new one.
    #[must_use]
    pub fn probe_bits_of(&self, node: u64) -> Option<ProbeBits> {
        self.nodes.get(&node).map(Host::probe_bits)
    }
    fn take_wake(&mut self, actor: &str, entry: &str) -> Result<(), String> {
        let at = self
            .wakes
            .iter()
            .position(|(a, e)| a == actor && e == entry)
            .ok_or("no such wake is on its way")?;
        self.wakes.remove(at);
        Ok(())
    }
    fn unpaused(&mut self, n: u64, actor: &str) -> Result<(&mut Host<A>, Activation, Now), String> {
        let h = self.nodes.get_mut(&n).ok_or("node not booted")?;
        if h.paused {
            return Err("node paused".into());
        }
        let a = h.node.activation(actor).ok_or("actor not loaded")?.clone();
        let now = h.now();
        Ok((h, a, now))
    }
    /// The process dies, or the machine loses power.
    fn die(&mut self, n: u64, power_loss: Option<u64>) -> Result<(), String> {
        if self.node_recovering(n) {
            self.harmed(n, Harm::KilledRecovering);
        }
        // In this order: a closing connection must not reach the disk.
        let disk = self.disks.get(&n).ok_or("node never booted")?;
        match power_loss {
            Some(seed) => {
                let loss = disk.power_loss(seed);
                if loss.torn_files > 0 {
                    self.coverage.insert("a power loss tore a file");
                    self.harmed(n, Harm::Torn);
                }
                if loss.lost_syncs > 0 {
                    self.coverage
                        .insert("a power loss took what a sync had promised");
                    self.harmed(n, Harm::SyncLost);
                }
                self.lost_power.insert(n);
            }
            None => disk.crash(),
        }
        self.journal_crash(n);
        let host = self.nodes.remove(&n).ok_or("node not booted")?;
        self.net.process_died(host.node.process());
        self.sends.process_died(host.node.process());
        if let Some(router) = host.node.router() {
            self.sends.measures.add_counts(&router.messaging().counts());
        }
        self.coverage.extend(host.probes());
        for id in host.running.values() {
            self.audit.aborted(*id)?;
        }
        if let Some(engine) = host.node.engine() {
            let core = engine.execution();
            if core
                .actors()
                .any(|a| core.view(a).is_some_and(|v| !v.tickets.is_empty()))
            {
                self.coverage.insert("a crash lost held replies");
            }
            if core
                .actors()
                .any(|a| core.view(a).is_some_and(|v| v.holding_entry))
            {
                self.coverage
                    .insert("a crash came while a commit waited for its entry");
            }
            self.audit.node_died(n);
        }
        Ok(())
    }
    /// The log file's salts, which change whenever SQLite restarts the log.
    fn log_salts(&self, n: u64, actor: &str) -> Option<Vec<u8>> {
        self.log_file(n, actor).get(16..24).map(<[u8]>::to_vec)
    }
    fn note_log(&mut self, n: u64, actor: &str) {
        let Some(salts) = self.log_salts(n, actor) else {
            return;
        };
        let Some(h) = self.nodes.get_mut(&n) else {
            return;
        };
        let before = h.log_generation.insert(actor.to_owned(), salts.clone());
        if before.is_some_and(|old| old != salts) {
            self.coverage.insert("the log was reset");
        }
    }
    fn boot(&mut self, node: u64) -> Result<(), String> {
        if self.nodes.contains_key(&node) {
            return Err("node exists".into());
        }
        if self.nodes.is_empty() && self.timers_entry_due(self.wall) {
            self.coverage
                .insert("the whole cluster came back with an entry due");
        }
        let boot = self.boots.entry(node).or_default();
        *boot += 1;
        let boots = *boot;
        if boots > 1 {
            self.coverage.insert("restart");
        }
        let process = Process { node, boot: boots };
        let wall = self.wall;
        let clock = self.clocks.entry(node).or_insert_with(|| {
            Arc::new(NodeClock {
                wall_ms: AtomicU64::new(wall),
                mono_ms: AtomicU64::new(0),
                skew_ms: AtomicI64::new(0),
                peak_skew_ms: AtomicU64::new(0),
                ahead_ms: AtomicU64::new(0),
            })
        });
        // A new process's monotonic clock starts over. The wall clock is the machine's, skew and all.
        let skew = clock.skew_ms.load(Ordering::Relaxed);
        let ahead = clock.ahead_ms.load(Ordering::Relaxed);
        let reads = wall.saturating_add_signed(skew).saturating_add(ahead);
        clock.wall_ms.store(reads, Ordering::Relaxed);
        clock.mono_ms.store(0, Ordering::Relaxed);
        let clock = clock.clone();
        let node_clock: Arc<dyn Clock> = clock.clone();
        // Each life draws a stream of its own, so a restart does not draw its last life's values again.
        let life = format!("node {node} life {boots}");
        let sources = Config::seeded(stream_seed(self.draw_seed.unwrap_or_default(), &life))
            .with_clock(node_clock);
        let disk = self.disks.entry(node).or_insert_with(|| {
            let disk_clock: Arc<dyn Clock> = clock.clone();
            // A disk that replaces a lost one gets a stream of its own.
            let label = if boots == 1 {
                format!("disk {node}")
            } else {
                format!("disk {node} from boot {boots}")
            };
            let seed = self
                .disk_seed
                .map_or(node, |seed| stream_seed(seed, &label));
            SimDisk::new(&format!("temperd-dst-node-{node}"), seed, disk_clock)
        });
        disk.hold_open_files(self.open_files_most);
        let local = local_disk(disk);
        let disk_reads_at_boot = disk.reads();
        let address = format!("node-{node}.test");
        let shared = self
            .node_release
            .get(&node)
            .and_then(|release| self.releases.get(release))
            .unwrap_or(&self.shared)
            .clone();
        let runner = match (self.exec_tuning, self.messaging_tuning) {
            (Some(tuning), Some(messaging)) => {
                let mut router = Router::new(
                    process,
                    address,
                    messaging.config(),
                    tuning.config(self.config.timing),
                    self.config,
                );
                if let Some(release) = A::release(&shared) {
                    router.set_release(release);
                }
                Runner::Router(Box::new(router))
            }
            (Some(tuning), None) => Runner::Engine(Box::new(Engine::new(
                process,
                address,
                tuning.config(self.config.timing),
                self.config,
            ))),
            (None, _) => Runner::Plain(Box::new(Node::new(process, address, self.config))),
        };
        self.nodes.insert(
            node,
            Host {
                node: runner,
                shared,
                release: self.node_release.get(&node).copied(),
                local: LocalActors::new(local, NODE_ROOT, self.config),
                exec: exec::Exec::default(),
                clock,
                sources,
                given: self
                    .given_to
                    .get(&node)
                    .cloned()
                    .unwrap_or_else(|| self.given.clone()),
                board: Arc::default(),
                paused: false,
                views: BTreeMap::new(),
                running: BTreeMap::new(),
                paused_at_ms: 0,
                log_generation: BTreeMap::new(),
                disk_reads_at_boot,
            },
        );
        for (app, change) in self.adopted.get(&node).cloned().unwrap_or_default() {
            self.engine_step(node, EngineInput::Owner(Event::Adopt { app, change }))?;
        }
        // This start's nonce, from the node's own stream, as the runtime draws it through the determinism SDK.
        let nonce = self
            .nodes
            .get(&node)
            .map(|h| {
                scope(
                    h.sources.clone(),
                    temper_sdk::determinism::rand::random::<u128>,
                )
            })
            .ok_or("the node just booted is missing")?;
        self.dispatch(node, Input::Owner(Event::Start { nonce }))
    }
    fn apply(&mut self, id: IoId) -> Result<(), String> {
        if self.io.get(&id).is_some_and(|f| f.result.is_none()) {
            self.pay_for_store(id);
        }
        let f = self.io.get_mut(&id).ok_or("unknown request")?;
        if f.result.is_some() {
            return Err("request already applied".into());
        }
        let contended = matches!(id, IoId::Timers(_))
            && matches!(&f.op, Operation::Put { key, .. } if timers_audit::parse_wake_key(key).is_some())
            && self
                .contending
                .get_mut(&id.process().node)
                .is_some_and(|left| {
                    let some_left = *left > 0;
                    *left = left.saturating_sub(1);
                    some_left
                });
        let expired = self.refuses_expired_writes
            && f.op
                .signed_to_expire_ms()
                .is_some_and(|valid| self.wall > f.stamp_ms.saturating_add(valid));
        let response = if expired {
            self.coverage.insert("write refused past its signature");
            Response::Failed(format!(
                "AccessDenied: Request has expired: signed at {} ms, handed to the bucket at {} ms",
                f.stamp_ms, self.wall
            ))
        } else if contended {
            self.entries_contended += 1;
            Response::Contended
        } else {
            self.bucket.execute(&f.op)
        };
        if let (Operation::Put { key, .. }, Response::Stored { .. }) = (&f.op, &response) {
            self.landed_at.insert(key.clone(), self.trace.len());
            self.landed_ms.insert(key.clone(), self.wall);
        }
        if let (Operation::Delete { key }, Response::Deleted) = (&f.op, &response) {
            self.landed_at.remove(key);
            self.landed_ms.remove(key);
        }
        if self.audit.applied(id, &f.op, &response)? {
            self.coverage.insert("upload landed after a newer claim");
        }
        let op = f.op.clone();
        f.result = Some(response.clone());
        // A write the store turns away past its signature is no fault landing: a fault is what corrupts an upload.
        if !expired
            && matches!(op, Operation::Put { .. })
            && matches!(response, Response::Failed(_))
        {
            self.harmed(id.process().node, Harm::UploadRefused);
        }
        self.timers_applied(&op, &response)?;
        self.journal_applied(id, &op, &response);
        Ok(())
    }
    fn apply_hiding(&mut self, id: IoId, hidden: &[String]) -> Result<(), String> {
        let hideable = self.hideable(id);
        if let Some(key) = hidden.iter().find(|key| !hideable.contains(key)) {
            return Err(format!("{key} had landed before this listing was sent"));
        }
        let f = self.io.get_mut(&id).ok_or("unknown request")?;
        if f.result.is_some() {
            return Err("request already applied".into());
        }
        let Operation::List { prefix, token } = &f.op else {
            return Err("only a listing can leave objects out".into());
        };
        f.result = Some(self.bucket.list_hiding(prefix, token.as_deref(), hidden));
        Ok(())
    }
    fn corrupt(&mut self, id: IoId) -> Result<(), String> {
        let f = self.io.get_mut(&id).ok_or("unknown request")?;
        let Operation::Put {
            bytes,
            checksum: Some(_),
            ..
        } = &mut f.op
        else {
            return Err("only an upload can be damaged".into());
        };
        if f.result.is_some() {
            return Err("request already applied".into());
        }
        *bytes.last_mut().ok_or("an empty upload")? ^= 1;
        self.coverage.insert("corrupted upload");
        Ok(())
    }
    /// Who a call belongs to, once its node can run it.
    fn eligible(&mut self, id: u64) -> Result<(&mut Host<A>, Activation, String, bool), String> {
        let c = self.audit.call(id).ok_or("unknown invocation")?;
        if !c.pending() {
            return Err("already handled".into());
        }
        let (n, actor, write) = (c.node, c.actor.clone(), c.write);
        let h = self.nodes.get_mut(&n).ok_or("node not booted")?;
        let a = h.node.activation(&actor).ok_or("actor not loaded")?.clone();
        if h.paused || !h.node.may_handle(&a) {
            return Err("handler not eligible".into());
        }
        Ok((h, a, actor, write))
    }
    fn begin(&mut self, id: u64) -> Result<(), String> {
        let (h, a, actor, _) = self.eligible(id)?;
        h.local.begin(&a.actor)?;
        h.running.insert(actor, id);
        Ok(())
    }
    fn spill(&mut self, id: u64) -> Result<(), String> {
        let (h, _, actor, _) = self.eligible(id)?;
        if h.running.get(&actor) != Some(&id) {
            return Err("this handler is not running".into());
        }
        Ok(h.local.with_txn(&actor, |txn| replay::spill(txn, id))?)
    }
    fn abort(&mut self, id: u64) -> Result<(), String> {
        let (h, _, actor, _) = self.eligible(id)?;
        if h.running.get(&actor) != Some(&id) {
            return Err("this handler is not running".into());
        }
        h.local.rollback(&actor)?;
        h.running.remove(&actor);
        self.audit.aborted(id)
    }
    fn handle(&mut self, id: u64) -> Result<(), String> {
        let (h, a, actor, write) = self.eligible(id)?;
        h.node.plain()?;
        let now = h.now();
        let (view, commit) = if h.running.get(&actor) == Some(&id) {
            let view = h
                .local
                .with_txn(&actor, |txn| replay::run_call(txn, id, write))?;
            let commit = h.local.commit(&actor)?;
            h.running.remove(&actor);
            (view, commit)
        } else {
            h.local
                .handle(&actor, |txn| replay::run_call(txn, id, write))?
        };
        let out = h.node.plain()?.step(
            now,
            Input::Handled {
                activation: a.clone(),
                reply: id,
                seq: commit,
            },
        );
        let seq = h.node.status(&actor).committed_seq;
        h.views.insert(actor, view.clone());
        let n = h.node.process().node;
        self.audit.handled(&a, id, view, seq)?;
        self.process(n, out)
    }
    /// A capture made a file, or found nothing to copy.
    fn built(&mut self, n: u64, activation: Activation, file: Option<Built>) -> Result<(), String> {
        match file {
            Some(file) => self.dispatch(n, Input::Built { activation, file }),
            None => Ok(()),
        }
    }
    fn dispatch(&mut self, node: u64, input: Input) -> Result<(), String> {
        if let Input::Installed {
            activation, file, ..
        } = &input
        {
            self.install_seq
                .insert((node, activation.actor.clone(), activation.epoch), file.seq);
        }
        let h = self.nodes.get_mut(&node).ok_or("node not booted")?;
        if h.paused {
            return Err("node paused".into());
        }
        let now = h.now();
        match &mut h.node {
            Runner::Plain(n) => {
                let out = n.step(now, input);
                self.process(node, out)
            }
            Runner::Engine(engine) => {
                let input = match input {
                    Input::Timer => EngineInput::Timer,
                    Input::Completed(id, response) => EngineInput::Completed(id, response),
                    Input::Owner(Event::Start { nonce }) => EngineInput::Boot { nonce },
                    other => return Err(format!("the engine decides that: {other:?}")),
                };
                let out = engine.step(now, input);
                self.process_engine(node, out)
            }
            Runner::Router(router) => {
                let input = match input {
                    Input::Timer => EngineInput::Timer,
                    Input::Completed(id, response) => EngineInput::Completed(id, response),
                    Input::Owner(Event::Start { nonce }) => EngineInput::Boot { nonce },
                    other => return Err(format!("the engine decides that: {other:?}")),
                };
                let out = router.step(now, RouterInput::Engine(input));
                self.process_router(node, out)
            }
        }
    }
    fn process(&mut self, node: u64, outputs: Vec<Output>) -> Result<(), String> {
        for output in outputs {
            match output {
                Output::Send(id, op) => {
                    if matches!(id, IoId::Storage(_))
                        && self.nodes.get(&node).is_some_and(|h| h.exec.stopped)
                    {
                        return Err(format!(
                            "node {node} sent a storage request after it stopped"
                        ));
                    }
                    match (id, &op) {
                        (IoId::Core(req), _) => self.audit.submitted(req, &op),
                        (IoId::Storage(req), Operation::Put { key, .. })
                            if self.failed_puts.remove(&(req.process, key.clone())) =>
                        {
                            self.coverage.insert("failed upload retried");
                        }
                        _ => {}
                    }
                    let mut sent_at = self.trace.len();
                    if let Operation::List { prefix, token } = &op {
                        let listing = (id.process(), prefix.clone());
                        if token.is_some() {
                            sent_at = self.listing_began.get(&listing).copied().unwrap_or(sent_at);
                        } else {
                            self.listing_began.insert(listing, sent_at);
                        }
                    }
                    let store_price = self.store_price(id, &op);
                    self.io.insert(
                        id,
                        Flight {
                            op,
                            result: None,
                            sent_at,
                            sent_wall: self.wall,
                            stamp_ms: self
                                .nodes
                                .get(&node)
                                .map_or(self.wall, |h| h.clock.wall_ms.load(Ordering::Relaxed)),
                            store_price,
                            not_before: 0,
                        },
                    );
                }
                Output::Owner(effect) => self.owner_effect(node, effect)?,
                Output::Storage(notice) => self.storage_notice(node, notice)?,
                Output::Install {
                    activation,
                    plan,
                    objects,
                } => {
                    let h = self.nodes.get_mut(&node).ok_or("node not booted")?;
                    let stamp = h.now().wall_ms;
                    let result = h.local.install(&activation, plan.as_ref(), &objects, stamp);
                    let input = match result {
                        Ok(file) => Input::Installed {
                            activation,
                            reused: false,
                            plan,
                            file,
                        },
                        Err(reason) => Input::InstallFailed { activation, reason },
                    };
                    self.dispatch(node, input)?;
                }
                Output::Reuse(activation) => {
                    let h = self.nodes.get_mut(&node).ok_or("node not booted")?;
                    let stamp = h.now().wall_ms;
                    let result = h.local.reuse(&activation, stamp);
                    let input = match result {
                        Ok(file) => Input::Installed {
                            activation,
                            reused: true,
                            plan: None,
                            file,
                        },
                        Err(reason) => Input::InstallFailed { activation, reason },
                    };
                    self.dispatch(node, input)?;
                }
                Output::Capture {
                    activation,
                    txid,
                    snapshot,
                } => {
                    let h = self.nodes.get_mut(&node).ok_or("node not booted")?;
                    let stamp = h.now().wall_ms;
                    let file = h.local.capture(&activation, txid, snapshot, stamp)?;
                    self.built(node, activation, file)?;
                }
                Output::CloseDb(actor) => {
                    let h = self.nodes.get_mut(&node).ok_or("node not booted")?;
                    h.local.close(&actor);
                }
                Output::CloseAll => {
                    let h = self.nodes.get_mut(&node).ok_or("node not booted")?;
                    h.local.close_all();
                }
            }
        }
        Ok(())
    }
    fn owner_effect(&mut self, node: u64, effect: Effect) -> Result<(), String> {
        let effect = self.inject_release_fault(effect);
        if let Effect::Restore(a) = &effect {
            let ahead = self
                .nodes
                .get(&node)
                .is_some_and(|h| h.clock.ahead_ms.load(Ordering::Relaxed) > 0);
            let replaced: Vec<u64> = self
                .nodes
                .iter()
                .filter(|(n, h)| {
                    **n != node
                        && !h.paused
                        && h.node.ownership().is_live()
                        && h.node.activation(&a.actor).is_some()
                })
                .map(|(n, _)| *n)
                .collect();
            for holder in replaced.into_iter().filter(|_| ahead) {
                self.harmed(holder, Harm::LiveHolderReplaced);
            }
        }
        self.notices.push((node, effect.clone()));
        let host = self.nodes.get_mut(&node).ok_or("node not booted")?;
        host.exec.stopped |= matches!(effect, Effect::Stopped(_));
        // A handler still running loses its database with the actor's.
        let unloaded: Vec<u64> = match &effect {
            Effect::Unload { actor, .. } => host.running.remove(actor).into_iter().collect(),
            Effect::HandedOff(a) | Effect::Evicted(a) => {
                host.running.remove(&a.actor).into_iter().collect()
            }
            Effect::Stopped(_) => std::mem::take(&mut host.running).into_values().collect(),
            _ => vec![],
        };
        for id in unloaded {
            self.audit.aborted(id)?;
        }
        let views = &mut host.views;
        match effect {
            Effect::Release {
                activation,
                replies,
                check,
            } => {
                self.coverage.insert("reply released");
                for id in replies {
                    self.audit
                        .release(&activation, id, check, self.trace.len())?;
                }
            }
            Effect::Unload { actor, reason } => {
                views.remove(&actor);
                if reason.contains("ownership check") {
                    self.coverage.insert("check fenced an owner");
                }
            }
            Effect::HandedOff(a) => {
                views.remove(&a.actor);
                self.coverage.insert("handoff");
            }
            Effect::Evicted(a) => {
                views.remove(&a.actor);
            }
            Effect::Stopped(reason) => {
                views.clear();
                if reason == "lease expired" {
                    self.coverage.insert("lease expiry stopped a node");
                }
            }
            Effect::Route { .. } => {
                self.coverage.insert("routed to a live owner");
            }
            Effect::GaveUp { result, .. } => {
                self.coverage.insert(match result {
                    temperd_ownership::GiveUpResult::Stored => "a full node gave up a record",
                    temperd_ownership::GiveUpResult::Changed => {
                        "a give-up found the record changed"
                    }
                    temperd_ownership::GiveUpResult::Unknown => "a give-up's result stayed unknown",
                });
            }
            Effect::LeaseReady
            | Effect::Restore(_)
            | Effect::Send(_)
            | Effect::Rechecked { .. }
            | Effect::CheckAskedAgain { .. }
            | Effect::Lost(_) => {}
        }
        Ok(())
    }
    fn storage_notice(&mut self, node: u64, notice: Notice) -> Result<(), String> {
        match &notice {
            Notice::Installed {
                activation,
                reused,
                plan,
            } => self.installed(node, activation, *reused, plan.as_ref())?,
            Notice::Built {
                activation,
                seq,
                name,
            } => {
                self.audit.built(activation, name.txid, *seq);
                let slot = (activation.actor.clone(), activation.epoch);
                let last = self.built_seq.insert(slot, *seq);
                if last.is_some_and(|last| seq.saturating_sub(last) > 1) {
                    self.coverage.insert("a file batched several commits");
                }
            }
            Notice::Bound {
                activation,
                reply,
                txid,
            } => self.audit.bound(activation, *reply, *txid)?,
            Notice::Durable {
                activation, txid, ..
            } => self.audit.durable(activation, *txid)?,
            Notice::FinalStored(activation) => self.audit.final_stored(activation)?,
            Notice::Failed { .. } => {}
        }
        self.stored.push((node, notice));
        Ok(())
    }
    /// Read what the real database holds, for the audit and for later views.
    fn installed(
        &mut self,
        node: u64,
        activation: &Activation,
        reused: bool,
        plan: Option<&temperd_storage::names::Plan>,
    ) -> Result<(), String> {
        let actor = &activation.actor;
        let h = self.nodes.get_mut(&node).ok_or("node not booted")?;
        let local = h.local.inspect(actor, replay::read_state)?;
        let observed = if self.router_log.is_some() {
            Some(h.local.slot(actor)?)
        } else {
            None
        };
        let seq = self
            .install_seq
            .remove(&(node, actor.clone(), activation.epoch))
            .ok_or("installed with no install")?;
        h.log_generation.remove(actor);
        if !local.log.is_empty() {
            self.coverage.insert("restored a non-empty history");
        }
        if reused {
            self.coverage.insert("reused the local file");
        } else if plan.is_some() && self.lost_power.remove(&node) {
            self.coverage.insert("restored after power loss");
        }
        self.audit.owner_rows(activation, seq, local.rows);
        let shape = self
            .audit
            .installed(activation, reused, plan, &local, seq)?;
        for (reached, path) in [
            (shape.later_snapshot, "restored from a later snapshot"),
            (shape.gap, "listing with a gap"),
            (shape.skipped_empty_epoch, "restore skipped an empty epoch"),
        ] {
            if reached {
                self.coverage.insert(path);
            }
        }
        h.views.insert(actor.clone(), local.log);
        if let Some(slot) = observed
            && let Some(rows) = self.rows_read_back(
                node,
                &slot,
                "a restore's rows read back changed on its disk",
            )?
        {
            self.restored_rows.push((activation.clone(), rows));
        }
        self.note_log(node, actor);
        Ok(())
    }
    /// Under `ReleaseUncheckedReads`, also return every other handled reply of the activation.
    fn inject_release_fault(&self, effect: Effect) -> Effect {
        match effect {
            Effect::Release {
                activation,
                mut replies,
                check,
            } if self.fault == Some(Fault::ReleaseUncheckedReads) => {
                let extra: Vec<u64> = self
                    .audit
                    .calls
                    .iter()
                    .filter(|(id, c)| {
                        c.reply().is_none()
                            && !replies.contains(id)
                            && c.handled_view().is_some_and(|(a, _)| *a == activation)
                    })
                    .map(|(id, _)| *id)
                    .collect();
                replies.extend(extra);
                Effect::Release {
                    activation,
                    replies,
                    check,
                }
            }
            other => other,
        }
    }
    fn deliver(&mut self, id: IoId, outcome: Outcome) -> Result<(), String> {
        let process = id.process();
        let current = self
            .nodes
            .get(&process.node)
            .filter(|h| h.node.process() == process);
        if current.is_some_and(|h| h.paused) {
            return Err("response delivery to paused node".into());
        }
        let applied = self.io.get(&id).ok_or("unknown request")?.result.is_some();
        if applied == matches!(outcome, Outcome::Dropped | Outcome::Refused) {
            return Err(if applied {
                "dropped an applied request".into()
            } else {
                "response before apply".into()
            });
        }
        let f = self.io.remove(&id).ok_or("unknown request")?;
        self.journal_delivered(
            id,
            &f.op,
            matches!(outcome, Outcome::Dropped | Outcome::Refused),
        );
        let waiting = self
            .nodes
            .get(&process.node)
            .is_some_and(|h| h.node.process() == process);
        if waiting && matches!(outcome, Outcome::Lost) {
            self.harmed(process.node, Harm::ReplyLost);
        }
        let current = self
            .nodes
            .get(&process.node)
            .filter(|h| h.node.process() == process);
        let Some(host) = current else { return Ok(()) };
        let mut r = match outcome {
            Outcome::Delivered => f.result.ok_or("response before apply")?,
            Outcome::Lost => Response::Failed("response lost".into()),
            Outcome::Dropped => Response::Failed("request not sent".into()),
            Outcome::Refused => {
                Response::Refused("AccessDenied, as the simulated store refused it".into())
            }
        };
        if self.peers_look_dead
            && matches!(id, IoId::Core(_) | IoId::Messaging(_))
            && matches!(&f.op, Operation::Get { key }
                if self.boots.keys().any(|n| *n != process.node && lease_key(*n) == *key))
        {
            r = Response::Missing;
        }
        match id {
            IoId::Core(req) => {
                let lookup = host.node.ownership().owner_lookup(req);
                if let Some(OwnerLookup::Check(a, _)) = lookup {
                    if matches!(r, Response::Failed(_)) {
                        self.coverage
                            .insert("check repeated after an unknown result");
                    } else if self.fault == Some(Fault::ForgePassingChecks) {
                        let owner = Owner {
                            holder: Some(a.holder),
                            epoch: a.epoch,
                        };
                        r = Response::Found {
                            etag: "forged".into(),
                            bytes: serde_json::to_vec(&owner).expect("an owner serializes"),
                        };
                    }
                }
                if matches!(lookup, Some(OwnerLookup::ReadBack)) {
                    self.coverage.insert("resolved an unknown owner write");
                }
            }
            IoId::Timers(_) => match (&f.op, &r) {
                (Operation::Put { key, .. }, Response::Conflict)
                    if key.starts_with("wake/2") || key.starts_with("wake/1") =>
                {
                    self.coverage.insert("an entry PUT answered conflict");
                }
                (Operation::Put { key, .. }, Response::Failed(_))
                    if !key.ends_with("scanner.json") =>
                {
                    self.coverage.insert("an entry PUT got an unknown outcome");
                }
                (Operation::List { .. }, Response::Listed { next: Some(_), .. }) => {
                    self.coverage.insert("a listing longer than one page");
                }
                _ => {}
            },
            IoId::Storage(req) => {
                if self.fault == Some(Fault::RestoreEmpty) && matches!(r, Response::Listed { .. }) {
                    r = Response::Listed {
                        keys: vec![],
                        next: None,
                    };
                }
                // The core ignores a response to a request it has given up on.
                let awaited = host.node.storage().request_owner(req).is_some();
                let put = (process, f.op.key().to_owned());
                match (&f.op, &r) {
                    (Operation::List { prefix, token }, Response::Listed { keys, .. })
                        if awaited =>
                    {
                        self.audit.listed(process, prefix, token.is_none(), keys);
                    }
                    (Operation::Put { .. }, Response::Failed(_)) if awaited => {
                        self.failed_puts.insert(put);
                    }
                    (Operation::Put { .. }, Response::Conflict | Response::Contended)
                        if awaited =>
                    {
                        self.conflicted.insert(put);
                    }
                    (Operation::Get { .. }, Response::Found { .. })
                        if awaited && self.conflicted.remove(&put) =>
                    {
                        self.coverage.insert("lost upload response read back");
                    }
                    _ => {}
                }
            }
            IoId::Messaging(_) => {
                if matches!(r, Response::Failed(_)) {
                    self.coverage.insert("a lookup failed");
                }
            }
            IoId::Listing(_) => {
                let Some(mut listing) = self.listings.remove(&id) else {
                    return Ok(());
                };
                return match listing.heard(r) {
                    Listed::GoesOn => {
                        let next = listing.next_ask();
                        self.listings.insert(id, listing);
                        self.process(process.node, vec![Output::Send(id, next)])
                    }
                    // The node waits this long and asks the same page again, as a real node's request handler does.
                    Listed::AskAgainAfter(ms) => {
                        let next = listing.next_ask();
                        self.listings.insert(id, listing);
                        self.process(process.node, vec![Output::Send(id, next)])?;
                        let not_before = self.wall.saturating_add(ms);
                        if let Some(flight) = self.io.get_mut(&id) {
                            flight.not_before = not_before;
                        }
                        Ok(())
                    }
                    Listed::Ended(has_files) => {
                        self.listings_ended.insert(id, has_files);
                        Ok(())
                    }
                };
            }
        }
        self.dispatch(process.node, Input::Completed(id, r))
    }
}

#[derive(Clone, Copy, Debug)]
enum Outcome {
    Delivered,
    Lost,
    Dropped,
    /// Not applied, and refused for good.
    Refused,
}

fn owns(a: &Activation, response: &Response) -> bool {
    let Response::Found { bytes, .. } = response else {
        return false;
    };
    serde_json::from_slice::<Owner>(bytes)
        .is_ok_and(|owner| owner.holder == Some(a.holder) && owner.epoch == a.epoch)
}

/// How a read of a node's files fails now, as SQLite reports a read its disk fails (`SimDisk::reads_go_wrong`), for an
/// observer of that disk: `None` while its reads go right.
fn read_goes_wrong(disk: &SimDisk) -> Option<ReadFailed> {
    use temperd_storage::failure::{Failure, FailureKind};
    match disk.reads_go_wrong()? {
        temperd_simdisk::ReadGoesWrong::Fails | temperd_simdisk::ReadGoesWrong::Tears => {
            Some(ReadFailed::Storage(Failure::new(
                FailureKind::DiskRefused,
                "disk I/O error".to_owned(),
            )))
        }
        temperd_simdisk::ReadGoesWrong::Refused => Some(ReadFailed::Storage(Failure::new(
            FailureKind::Other,
            "access permission denied".to_owned(),
        ))),
    }
}

/// What a reader of a database finds in it: its file's pages, each overlaid by the last committed frame of that page in
/// its write-ahead log, as SQLite's recovery counts frames (`temperd_storage::wal::Wal`, its salts and checksums, and
/// no frame from one of page 0 on), and cut to the size the last commit gives it, or the file's own, rounded up to a
/// whole page as SQLite rounds it (v2's own patch, decision 217).
fn committed_image(db: &[u8], log: &[u8]) -> Vec<u8> {
    use temperd_storage::ltx::PAGE_SIZE;
    let wal = temperd_storage::wal::Wal::parse(log);
    let valid = wal
        .frames
        .iter()
        .take_while(|frame| frame.page != 0)
        .count();
    let committed = wal.frames[..valid]
        .iter()
        .rposition(|frame| frame.commit_size != 0)
        .map_or(0, |at| at + 1);
    let frames = &wal.frames[..committed];
    let mut image = db.to_vec();
    let mut pages = image.len().div_ceil(PAGE_SIZE);
    for frame in frames {
        let at = (frame.page as usize).saturating_sub(1) * PAGE_SIZE;
        if image.len() < at + PAGE_SIZE {
            image.resize(at + PAGE_SIZE, 0);
        }
        image[at..at + PAGE_SIZE].copy_from_slice(&log[frame.data_at..frame.data_at + PAGE_SIZE]);
        if frame.commit_size != 0 {
            pages = frame.commit_size as usize;
        }
    }
    image.resize(pages * PAGE_SIZE, 0);
    image
}
