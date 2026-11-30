//! Execution runs the actors a node owns. It loads an actor when a message needs it,
//! runs one handler at a time, holds each reply until a crash can no longer undo what it
//! shows, and unloads the actor when it goes idle.
//!
//! - [`core::Execution`] decides. It does no I/O and reads no clock.
//! - [`engine::Engine`] joins it to `temperd_storage::node::Node`. Both the simulator
//!   and production call only this.
//! - [`actor`] is what an actor's author writes against, and [`run`] is the handler
//!   future and its panic boundary.
//!
//! See `docs/execution.md`.
pub mod actor;
pub mod core;
pub mod engine;
pub mod facts;
pub mod run;

/// The caller's name for a message. Execution reports each message's outcome under it.
pub type MessageId = u64;

/// What a start hook sends an app's control actor to read the app's pointer. It runs through the
/// transaction like any message, and its reply passes the ownership check, but it reaches no actor's
/// own code: it answers with the row [`POINTER_KEY`] holds, or with nothing.
pub const READ_POINTER: &[u8] = b"temperd:read-pointer";
/// The row of an app's control actor that holds the app's pointer.
pub const POINTER_KEY: &[u8] = b"pointer";

pub use temperd_ownership::OwnerRead;
pub use temperd_storage::db::{GAVE_UP_PREFIX, GiveUp as GiveUpRecord};
pub use temperd_storage::failure::{Failure, FailureKind};
pub use temperd_timers::TimerChange;
pub use temperd_timers::names::{parse_entry_key, parse_entry_key_of};

/// One setting of one timer, which a failed firing's retry run has to find again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Firing {
    pub name: String,
    pub generation: u64,
}

/// How a node keeps an actor's overdue timers to a pace, as the actor's instance says when it starts. Actors
/// that say the same group share one pace on a node, which asks nothing of any other node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FirePace {
    pub group: String,
    /// A timer this long past its deadline is overdue. One sooner is on time, and takes no turn.
    pub overdue_after_ms: u64,
    /// The most overdue runs this group starts in any one span.
    pub most_in_a_span: u64,
    pub span_ms: u64,
    /// The most overdue runs of this group started and not yet confirmed or ended.
    pub at_once: u64,
}

/// A run on the handler slot with no author code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LibraryRun {
    /// Spend a retry and move the deadline, or record a give-up.
    Retry(Firing),
    /// The current entry woke the actor early, so store a new one and make it current.
    Reconcile,
    /// A wake came from an entry that may no longer be current. Retire it after a check.
    Cleanup { entry: String },
}

/// What a finished run says about the actor's timers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TimerReport {
    /// What the open transaction holds. A run with none does not touch entries.
    pub change: Option<TimerChange>,
    /// The timer this run fired, for a failure's retry run.
    pub firing: Option<Firing>,
}

/// A message for an actor on this node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub id: MessageId,
    pub actor: String,
    pub body: Vec<u8>,
    /// How long its handler may run. Handlers have no limit by default.
    pub limit_ms: Option<u64>,
    /// A full node may hold this message for the wait for room. Messaging clears this until no
    /// node shows room. Anything else that reaches Execution sets it and keeps the wait.
    pub may_wait_for_room: bool,
    /// What Messaging's lookup read of the owner record, so a claim this message starts may
    /// begin from that read instead of reading the record again. The claim's write stays
    /// conditional, so a read gone stale costs one more request, never a second owner.
    pub known_owner: Option<OwnerRead>,
}

/// A message a handler sent, which leaves with the changes that produced it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outgoing {
    pub to: String,
    pub id: MessageId,
    pub body: Vec<u8>,
    /// How long its handler may run. Execution only carries this, and Messaging passes it on.
    pub limit_ms: Option<u64>,
    /// What the sending node keeps and Messaging hands back when the message ends. It stays on that
    /// node, in memory, so a crash loses it along with the message. Execution only carries this.
    pub kept: Option<Vec<u8>>,
}

/// How a message that reached a handler ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Ok(Vec<u8>),
    /// The handler failed and left the actor as it was.
    HandlerError(String),
    /// The node lost the actor. The handler may have run and its changes may survive.
    Unknown(String),
}

/// Why a message never reached a handler. The sender may send it again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RefuseReason {
    /// Another node owns the actor.
    Moved {
        node: u64,
        address: String,
    },
    /// This node lost the actor, or cannot serve yet.
    Fenced,
    MailboxFull,
    /// No room for another actor on this node.
    AtCapacity,
    ShuttingDown,
    /// The activation hook failed.
    LoadFailed,
    /// This node's queue of messages waiting for a lookup is full.
    Overloaded,
    /// This node has no file descriptors left. Nothing produces this yet. See `docs/messaging.md`.
    OutOfFiles,
    /// This node stays the owner and its release lacks this message, so the sender waits for it to upgrade.
    WrongRelease,
    /// This node is not the owner and will not become it, because its release lacks the actor type or the message. The
    /// sender goes to another node.
    CannotRun,
    /// A run of the actor failed at its database's size cap and no commit has written since, so it waits before another.
    AtItsCap,
}

/// How a handler's future ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunResult {
    Ok(Vec<u8>),
    Err(String),
    Panicked(String),
    /// Cancelled at an await.
    Cancelled,
    /// A timer or library run found nothing to do. Nobody waits on it, so it leaves no ticket.
    NothingDue,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    /// Messages waiting for one actor.
    pub mailbox_limit: usize,
    /// Actors loaded on this node.
    pub loaded_limit: usize,
    /// Actors loading at once on this node.
    pub loading_limit: usize,
    /// How long a message waits for room on a full node.
    pub room_wait_ms: u64,
    /// How many actors may wait for room at once.
    pub room_waiters: usize,
    /// An actor unloads after this long with nothing to do.
    pub idle_ms: u64,
    /// How soon a refused close is tried again.
    pub close_retry_ms: u64,
    /// How long an activation hook may run.
    pub hook_limit_ms: u64,
    /// Log frames at which handlers on that actor stop starting, until the log can reset.
    pub log_limit_frames: u64,
    /// How soon a compaction that could not finish is tried again.
    pub compact_retry_ms: u64,
    /// How long an actor waits after a run that failed at its database's size cap. Each failure after that waits twice
    /// as long, and whatever goes through in between and commits no write starts a wait as long as the last. A failed
    /// run costs a rebuild, a full read of a database as large as the cap.
    pub cap_wait_ms: u64,
    /// The longest that wait gets, so a fix reaches the actor within it, and how long commits must go on writing with
    /// no such failure before the next one starts from the first wait.
    pub cap_wait_max_ms: u64,
    pub timers: temperd_timers::Config,
    /// What the actor machine's seam asks of a node: a start hook, a lease that can be taken away,
    /// the barrier's records and each confirmed commit told as it happens.
    pub seam: bool,
    /// An activation's hook runs only once its first snapshot is in the bucket and a check begun after that
    /// found it still the owner. Off, its hook runs as soon as its database is ready.
    pub start_after_snapshot: bool,
    /// Each confirmed commit told as it happens, on a node with no seam, for what runs off any handler there.
    pub tell_commits: bool,
    /// A node that has not had its lease yet holds what comes in until it has. The seam does this as well. Off, a node
    /// with no seam refuses it, for its sender to try again.
    pub waits_for_its_lease: bool,
}

impl Config {
    /// What a node's program runs on. `temperd_runtime::node` starts a node on this, and a simulator's run of a node
    /// reads it, so what is checked is what runs.
    #[must_use]
    pub fn of_a_node() -> Self {
        Self {
            start_after_snapshot: true,
            tell_commits: true,
            waits_for_its_lease: true,
            ..Self::default()
        }
    }
    /// What a node's program runs on in a process whose actors' stores may hold `files` open at once (v2's own patch,
    /// W-kernel-a): it keeps no more actors loaded than those files hold, at the storage's
    /// [`temperd_storage::FILES_PER_LOADED_ACTOR`] each, and past that puts out the idle actor it used least recently
    /// to make room, so the records a node holds are bounded by its disk and not by its file table. Never more than the
    /// default's 10,000, which docs/execution.md measured at 2,733 MiB resident, and never fewer than one.
    #[must_use]
    pub fn of_a_node_holding(files: u64) -> Self {
        let node = Self::of_a_node();
        let held =
            usize::try_from(files / temperd_storage::FILES_PER_LOADED_ACTOR).unwrap_or(usize::MAX);
        Self {
            loaded_limit: held.clamp(1, node.loaded_limit),
            ..node
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            mailbox_limit: 1_000,
            loaded_limit: 10_000,
            loading_limit: 64,
            room_wait_ms: 5_000,
            room_waiters: 1_024,
            idle_ms: 300_000,
            close_retry_ms: 1_000,
            hook_limit_ms: 30_000,
            // Just above storage's 1,000 pages for a checkpoint. See docs/execution.md for the
            // measurement behind it.
            log_limit_frames: 1_024,
            compact_retry_ms: 1_000,
            cap_wait_ms: 2_000,
            cap_wait_max_ms: 300_000,
            timers: temperd_timers::Config::default(),
            seam: false,
            start_after_snapshot: false,
            tell_commits: false,
            waits_for_its_lease: false,
        }
    }
}
