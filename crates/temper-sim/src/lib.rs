//! One seeded scheduler over the pinned runtime's production engine and its simulated bucket, disk and
//! network. Several whole nodes run in one thread, each with its own skewable clock, and each step
//! is one transition: a handler polled, a file uploaded, a frame carried, a fault.
//!
//! The same seed on the same commit gives the same steps and the same outputs, so the same hash. A
//! run takes faults from its seed while it runs, and goes for a node in its own recovery. It never
//! switches them off, unless a scenario that has seen a run through asks for a last look with
//! [`Sim::quiet`]. A scenario's checks run on every transition, inside each node. What a fault did is
//! what the harness saw it do, read from the harness, so a fault that changed nothing does not count.
//! See `AGENTS.md`, "What DST means".
//!
//! `sustained.rs` and `roll.rs` schedule the faults that last, a roll and an install. `watch.rs` holds
//! them to their terms without asking them, and keeps a record of what each really did.
#![forbid(unsafe_code)]

pub mod admission_seeds;
pub mod assertions;
pub mod clients;
pub mod conformance;
mod egress_io;
pub mod ingress;
mod led_to;
mod node_work;
pub mod outside;
pub mod protocol;
pub mod protocol_log;
mod recording;
mod roll;
mod runs;
mod sustained;
pub mod vault;
mod watch;

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt::{self, Debug, Write};
use std::future::Future;
use std::pin::pin;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll, Waker};

pub use led_to::LedTo;
use protocol::{EpochRecord, Protocol, ProtocolStep, ReadId};
use recording::Recording;
use runs::Runs;
use temper_api::shell::AskEnded;
use temper_egress::cluster_api::host_alone;
pub use temper_host::BundleStore;
use temper_host::Given;
pub use temper_host::Hosted;
use temper_host::intercept::{self, handle_request};
use temper_host::node_io::NodeIo;
use temper_host::told::ToldStep;

use crate::egress_io::{CallIo, Wants};
use temper_host::grants::{GrantsAsk, NodeGrants};
pub use temper_host::modules::{BesideABundle, ModulesStore};
use temper_host::modules::{FoundBundles, FoundIn};
use temper_host::node_task;
use temper_host::pointers::{
    BoardApp, FactsOf, NodeFacts, NodeWork, PointerTurns, StoreRead, StoreReadAnswer, barrier_key, unheard_key,
    waiting_key, waits_for_grants,
};
use temper_host::status::served_on_board;
use temper_host::store_said;
use temper_io::listen::{Held, Ready};
use temper_ir::encoding::read_stored;
use temper_ir::kinds::integration::Integration;
use temper_ir::limits::{
    ACTOR_DATABASE, ALLOWED_CLOCK_SKEW, ASK_BODY, Caps, DepthLeft, RECURSION, TRACE_DIGEST_EVERY, WAKE_SCAN_EVERY,
};
use temper_kernel::asks::Asks;
use temper_kernel::commit::{MoveRequest, Serving};
use temper_kernel::control::position_on_board;
use temper_kernel::history::{HistoryOutcome, history_outcome};
use temper_kernel::outcome::{CallEnded, ReadOutcome, WriteOutcome, heard_refusal, read_outcome, write_outcome};
use temper_kernel::overdue::StatedOverdue;
use temper_kernel::platform::{CLUSTER_LOG, PlatformRequest};
use temper_kernel::refusal::TypedRefusal;
use temper_kernel::scope::{AppScope, RunningScope, ScopeHandle, ScopedMap, mint_running};
use temper_kernel::served::{HeldBundle, NodeBundles};
use temper_kernel::start::{
    AppStatus, Holding, NodeStarts, OperatorConfig, StartRead, StartReport, StartStatus, StoreSaid, actor_report,
    app_status_of,
};
use temper_kernel::status::{ActorReport, KernelCommit, OlderLife, Placed};
use temper_kernel::{ActorMachine, MakesMachine, Row};
use temper_wasm::{AppModules, ModuleHost};
pub use temperd_dst::exec::JobKind;
use temperd_dst::exec::{ExecTuning, Op};
use temperd_dst::exec::{Opaque, SimActor};
use temperd_dst::messaging::MessagingTuning;
use temperd_dst::net::wake_sent;
use temperd_dst::replay::TimerImage;
use temperd_dst::replay::parse_file_key;
use temperd_dst::{Bitten, Cluster, Harm, Tuning, stream_seed};
pub use temperd_dst::{HandlerPanic, IoId, ReadFailed, Schedule, Step};
use temperd_execution::core::View;
use temperd_execution::engine::{Engine, Output as EngineOutput, Work};
use temperd_execution::facts::{Looked, NodeReads, WithFiles, Woken};
use temperd_messaging::NeverRan;
pub use temperd_messaging::SendError;
use temperd_messaging::router::Output;
use temperd_messaging::wire::answer::Kind as AnswerKind;
use temperd_ownership::store::{Operation, Response};
use temperd_ownership::{APP_MARK, Effect, Now, Process, RequestId, Timing};
pub use temperd_storage::failure::{Failure as StoreFailure, FailureKind as StoreFailureKind};
use temperd_storage::node::Notice;
pub use vault::{NodeVault, OnTheStore, VaultAt};
pub use watch::{
    BootSeen, CutSeen, CutShape, ENDED_EARLY, FullBootSeen, FullSeen, HeldBack, InstallSeen, LossSeen, RollSeen,
    TurnSeen, Watch,
};

/// A frame held back waits at least this long.
const DELAYED_MS: u64 = 200;
/// What an app's control actor is called, under its prefix.
const CONTROL_ACTOR: &str = "control";
/// How far a skew puts one wall clock from the others, either way.
pub const WIDEST_SKEW_MS: u64 = 4_000;

/// The elected scanner's timing as the simulator runs every node's timers, which is what an unloaded actor's due timer
/// waits for: how often the scanner lists what is due (the engine's `scan_ms`, which `Sim::start` sets to
/// `WAKE_SCAN_EVERY`), and how often its record is renewed and how old it is once it has expired, which the engine leaves
/// at the timers' own defaults (temperd's dst `exec.rs`, `ExecTuning::config`). Read from where the engine reads them,
/// so no copy of them can drift.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScannerTiming {
    pub scan_ms: u64,
    pub renew_ms: u64,
    pub expiry_ms: u64,
}

/// The scanner's timing every simulated node runs by.
#[must_use]
pub fn scanner_timing() -> ScannerTiming {
    let timers = temperd_execution::Config::default().timers;
    ScannerTiming {
        scan_ms: WAKE_SCAN_EVERY.value().0,
        renew_ms: timers.scanner_renew_ms,
        expiry_ms: timers.scanner_expiry_ms,
    }
}
/// A scripted drive that takes more steps than this has wedged, a drive of the simulator's or a written schedule's.
pub const DRIVE_STEPS: usize = 20_000;
/// While a disk is full, a tick of time gets this many steps. The runtime tries a commit the disk refuses again at
/// once, with no time passing, so a drive there would never run out of steps.
const STEPS_IN_A_TICK_ON_A_FULL_DISK: usize = 500;
/// A fault's weight counts against this, per transition.
const FAULT_ODDS: u32 = 10_000;
/// While a holder stalls, time moves far more than usual until its lease has run out, and it wakes far
/// less, so that it is often replaced before it wakes.
const STALLED_ADVANCE: u32 = 3_000;
const WAITING_RESUME: u32 = 15;
const STALLED_RESUME: u32 = 60;
/// A process that wakes from a stall runs whatever is ready in any order, so it may go this many
/// transitions before it looks at its lease, and meanwhile finish a handler and read its check.
const WOKEN_TIMERS_LATE: usize = 200;
/// While a partition or a full disk is on, time moves faster, so that it outlasts a lease in a few
/// hundred transitions, but not so fast that a request has no time to get anywhere.
const PRESSING_ADVANCE: u32 = 800;
const PRESSING_MOVES_PER_LEASE: u64 = 20;
/// How long a move through time goes before leases get a look.
const TICK_MS: u64 = 1_000;
/// How many leases a disk that loses its syncs does: this, and up to as long again. A restart does not
/// end it.
const LOST_SYNCS_LEASES: u64 = 2;
/// The most steps a node with its clock ahead gets to make its claim on an actor mid-restore.
const CLAIM_STEPS: usize = 40;
/// Every this many transitions a run says on stderr how far it got: a run stopped or killed before its end still
/// leaves its last transition and simulated ms in its log. It writes nothing a trace or a verdict reads.
const PROGRESS_EVERY: usize = 100_000;
/// How many leases pass once the faults have ended, so that every lease left behind has run out.
const QUIET_LEASES: u64 = 2;
/// How long a stalled handler holds its thread: this, and up to this much more, in ms.
const STALL_LEAST_MS: u64 = 100;
const STALL_SPREAD_MS: usize = 2_900;
/// How many small moves a creeping clock takes, a third of a lease each with a renewal between. Then it
/// reads other nodes' leases as lapsed, and it has kept its own.
const CREEPS: u64 = 4;
/// The farthest a creep puts a node's clock ahead: with the widest skew each way on it and on another node, no two
/// nodes' clocks are further apart than the skew SPEC states, within which the simulator keeps each node's clock (C-09,
/// S-WORK-02: `ALLOWED_CLOCK_SKEW`). At a lease of 20 s the fourth creep would go 26,666 ms ahead, past it (decision
/// 208).
const WIDEST_CREEP_MS: u64 = ALLOWED_CLOCK_SKEW.value().0.saturating_sub(2 * WIDEST_SKEW_MS);

/// A workload's callers wait for this many calls at most, so that work under way is not starved by more.
const CALLS_OUT: usize = 6;

/// The one tenant and app a run hosts, as the kernel writes a name (`temper_kernel::scope`). A scenario
/// writes bare names, as an author does, and the host serves only a name it can mint a handle from, so a
/// name goes under this on its way to the runtime and comes off on its way back.
const RUN_APP: &str = "t00000000000000000000000000000001-a00000000000000000000000000000001-";

/// The name the runtime holds a scenario's actor under. One the kernel wrote goes as it is, as does the
/// cluster's log, which is in no scope, so a scenario can reach a tenant's platform log. A scenario writes
/// an actor of a small app of its own as `<app>/<actor>`, and no name the host serves holds a `/`.
fn runtime_name(actor: &str) -> String {
    if actor == CLUSTER_LOG || mint_running(actor).is_ok() {
        actor.to_owned()
    } else {
        format!("{RUN_APP}{}", actor.replace('/', APP_MARK))
    }
}

/// The name a scenario knows a runtime's actor by.
fn scenario_name(actor: &str) -> String {
    actor.strip_prefix(RUN_APP).unwrap_or(actor).replace(APP_MARK, "/")
}

/// The kinds of fault a seed can inject.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum FaultKind {
    CrashRestart,
    CrashInCommit,
    CrashBetweenWrites,
    NodeLost,
    StalledHolder,
    Takeover,
    Partition,
    MessageLost,
    MessageDelayed,
    MessageDuplicated,
    MessageReordered,
    StoreReplyLost,
    UploadCorrupted,
    TornWrite,
    LostFsync,
    DiskError,
    DiskFull,
    DiskCorrupted,
    ClockSkew,
    /// An ask a node makes through `Node::ask`, its own or a request's at its request handler, loses its answer at the I/O boundary:
    /// either the connection its answer waits on breaks (`Step::NetBreak`), so the answer goes with it and the sender's
    /// messaging core hears the break, or the handler it waits on holds its thread (`Step::Block`) past its asker's limit
    /// (`ASK_HEARD_WITHIN_MS`), so the asker hears a handler may have run, as `Node::ask` in production says once its time
    /// is up, and the answer that comes after reaches no one. Either way it lands only on an ask that was out then and
    /// heard nothing by its limit, as the simulator's own lost answer did before it moved to the boundary.
    AskAnswerLost,
    /// The cluster rolls: each node drains, exits and comes back, one at a time. It is no fault, but
    /// it comes from the seed as they do, a run can leave it out, and a seed set must reach it.
    RollingUpgrade,
    /// A request to the bucket outlives its sender's patience: the sender hears it timed out, and the request stays on
    /// its way and may still land (`Step::Timeout`), as a production store's request can land after its client gave up.
    StoreRequestTimedOut,
    /// A node's disk fails its reads for one poll of a handler at work there (`Step::FailReads`), then reads again.
    DiskReadsFail,
    /// The next timer entries a node writes meet another write at the bucket, which answers S3's 409
    /// (`Step::ContendEntries`). It lands on those entries alone, not on a 409 a script sets.
    StoreConflict,
    /// A handler holds its thread for a while, so it can be neither polled nor cancelled (`Step::Block`), as a node's
    /// thread does when it is not scheduled.
    HandlerStalled,
    /// From now on each commit's trip to the store costs 170 to 300 ms (`Step::SlowStore`): a slow bucket or drive.
    SlowStore,
    /// From now on each frame and answer costs 40 to 240 ms (`Step::SlowNetwork`): a slow network.
    SlowNetwork,
    /// For a while the bucket fails every listing a request handler on one node asks of it: each ask of such a listing is dropped
    /// on its way, the request handler's asks again too, so the actor listing ends failed once it has asked as often as it asks
    /// (`temperd_storage::names::Listing`, `LISTING_ASKS`), as a store whose list calls fail for a while makes it. It
    /// has no step of its own, as a partition has none: the window begins as it is drawn and ends on the run's clock
    /// (`Sim::actor_listings`), and it lands on the run when an actor listing ends failed inside it.
    ListingsFail,
    /// The next call a destination of the run's outside world answers, it answers late, by more than a module call's
    /// deadline (`MODULE_CALL_DEADLINE`), as a slow service does: a call whose destination's own deadline is shorter ends
    /// at that, and a calling module that waits it out goes on, as its deadline counts what it computes and not what a
    /// destination takes (S-MODULE-09, `temper_wasm`'s egress call), while its node's deadline clock ticks on the run's
    /// clock (`temper_host::outside`). It has no step of its own (`Sim::slow_a_destination`), and it lands on the run
    /// when a node's receive meets a late answer still to come, as it waits on it or gives up.
    DestinationsSlow,
}
impl FaultKind {
    pub const ALL: [Self; 29] = [
        Self::CrashRestart,
        Self::CrashInCommit,
        Self::CrashBetweenWrites,
        Self::NodeLost,
        Self::StalledHolder,
        Self::Takeover,
        Self::Partition,
        Self::MessageLost,
        Self::MessageDelayed,
        Self::MessageDuplicated,
        Self::MessageReordered,
        Self::StoreReplyLost,
        Self::UploadCorrupted,
        Self::TornWrite,
        Self::LostFsync,
        Self::DiskError,
        Self::DiskFull,
        Self::DiskCorrupted,
        Self::ClockSkew,
        Self::AskAnswerLost,
        Self::RollingUpgrade,
        Self::StoreRequestTimedOut,
        Self::DiskReadsFail,
        Self::StoreConflict,
        Self::HandlerStalled,
        Self::SlowStore,
        Self::SlowNetwork,
        Self::ListingsFail,
        Self::DestinationsSlow,
    ];
    /// How likely this is against the scheduler's ordinary moves, which weigh 10,000.
    const fn weight(self) -> u32 {
        match self {
            Self::NodeLost | Self::Partition => 3,
            Self::CrashRestart | Self::TornWrite | Self::DiskFull => 6,
            Self::StalledHolder | Self::LostFsync | Self::ClockSkew => 8,
            Self::Takeover => 12,
            Self::MessageLost | Self::MessageDelayed | Self::StoreReplyLost => 30,
            // Each lost answer is waited out for its asker's 65 s, which costs a run far more than a lost frame.
            Self::AskAnswerLost => 10,
            Self::UploadCorrupted | Self::DiskError => 30,
            Self::DiskCorrupted => 8,
            Self::CrashBetweenWrites => 30,
            Self::CrashInCommit | Self::MessageDuplicated | Self::MessageReordered => 60,
            Self::RollingUpgrade => 2,
            Self::StoreRequestTimedOut => 30,
            // It needs a handler at work at the moment it is drawn, as HandlerStalled does.
            Self::DiskReadsFail => 30,
            Self::StoreConflict => 8,
            // It needs a handler at work at the moment it is drawn, which few transitions have.
            Self::HandlerStalled => 60,
            // Each lasts the rest of the run once it begins.
            Self::SlowStore | Self::SlowNetwork => 1,
            // A window of failed listings, which lands only on the listings a request handler asks inside it.
            Self::ListingsFail => 8,
            // It waits for the next call any destination answers, which a storm's calling modules make only a few of.
            Self::DestinationsSlow => 2,
        }
    }
    /// How likely this is to go for a node in its own recovery, on top of its usual chance. A recovery
    /// takes few transitions, and much of what can hurt one is there for only a few of those.
    const fn weight_in_recovery(self) -> u32 {
        match self {
            Self::NodeLost | Self::CrashRestart | Self::TornWrite => 4,
            Self::ClockSkew | Self::StalledHolder | Self::DiskCorrupted => 8,
            Self::LostFsync | Self::DiskFull | Self::Partition | Self::Takeover => 30,
            Self::StoreReplyLost | Self::MessageLost => 60,
            Self::AskAnswerLost => 20,
            Self::MessageDelayed | Self::MessageDuplicated | Self::MessageReordered => 300,
            Self::CrashInCommit | Self::CrashBetweenWrites | Self::UploadCorrupted | Self::DiskError => 300,
            // A roll is no fault, and has no business going for a recovering node.
            Self::RollingUpgrade => 0,
            Self::StoreRequestTimedOut => 60,
            Self::DiskReadsFail => 300,
            Self::StoreConflict => 30,
            Self::HandlerStalled => 300,
            Self::SlowStore | Self::SlowNetwork => 2,
            Self::ListingsFail => 8,
            // It slows the outside world, not a node, so it has no business going for a recovering one.
            Self::DestinationsSlow => 0,
        }
    }
    /// The harness keeps no harm for what this kind does, so the run sees it land for itself, from the harness's own
    /// state as the step leaves it.
    const fn landing_is_seen_by_the_run(self) -> bool {
        matches!(
            self,
            Self::AskAnswerLost
                | Self::DiskReadsFail
                | Self::StoreRequestTimedOut
                | Self::StoreConflict
                | Self::HandlerStalled
                | Self::SlowStore
                | Self::SlowNetwork
        )
    }
    /// The kind of fault this harm is the work of. A node dying in its own recovery is the work of
    /// whichever killed it.
    const fn of(harm: Harm) -> Option<Self> {
        Some(match harm {
            Harm::Killed => Self::CrashRestart,
            Harm::KilledRecovering => return None,
            Harm::DiedInCommit => Self::CrashInCommit,
            Harm::DiedInWork => Self::CrashBetweenWrites,
            Harm::LostWithDisk => Self::NodeLost,
            Harm::HolderStalled => Self::StalledHolder,
            Harm::LiveHolderReplaced => Self::Takeover,
            Harm::SplitApart => Self::Partition,
            Harm::FrameLost => Self::MessageLost,
            Harm::FrameLate => Self::MessageDelayed,
            Harm::FrameTwice => Self::MessageDuplicated,
            Harm::FramePassed => Self::MessageReordered,
            Harm::ReplyLost => Self::StoreReplyLost,
            Harm::UploadRefused => Self::UploadCorrupted,
            Harm::Torn => Self::TornWrite,
            Harm::SyncLost => Self::LostFsync,
            Harm::DiskError => Self::DiskError,
            Harm::DiskFull => Self::DiskFull,
            Harm::DiskCorrupted => Self::DiskCorrupted,
            Harm::ReadFailed => Self::DiskError,
            Harm::Skewed => Self::ClockSkew,
        })
    }
}

/// A defect planted in the simulator, which its own checks must notice.
#[derive(Clone, Copy)]
pub enum Plant {
    /// Faults stop for good once a node has died, so none lands in its recovery.
    FaultsOffOnceANodeDied,
    /// No fault while any node is down, not serving yet or restoring an actor.
    FaultsOffThroughRecovery,
    /// No fault that has a target hits a node in its own recovery, though faults go on elsewhere.
    OwnRecoverySpared,
    /// A crash is only an error the machine meets, set up by this function. Nothing dies.
    CrashesReturnedAsErrors(fn()),
    /// While a node is down no partition or full disk is on, so none meets a restart.
    LastingFaultsOffWhileANodeIsDown,
    /// Every commit is read as the rollback of a failed run, so what it wrote and the timers it set read
    /// as what a failed run left, which the assertion library must call broken.
    RunsTakenAsFailed,
    /// Only a run no message started, a timer's or a library run, is read so. What a request set then
    /// reads as set, so its timer can come due and be that run.
    TimerRunsTakenAsFailed,
}
impl Debug for Plant {
    /// By name. A derive would print the function's address, which differs on every run.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::FaultsOffOnceANodeDied => "FaultsOffOnceANodeDied",
            Self::FaultsOffThroughRecovery => "FaultsOffThroughRecovery",
            Self::OwnRecoverySpared => "OwnRecoverySpared",
            Self::CrashesReturnedAsErrors(_) => "CrashesReturnedAsErrors",
            Self::LastingFaultsOffWhileANodeIsDown => "LastingFaultsOffWhileANodeIsDown",
            Self::RunsTakenAsFailed => "RunsTakenAsFailed",
            Self::TimerRunsTakenAsFailed => "TimerRunsTakenAsFailed",
        })
    }
}

/// How often a kind of fault did harm, and how often that hit a node during its own recovery.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Landings {
    pub times: u64,
    pub in_recovery: u64,
}

/// A stretch of a run that faults must stay on through.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Window {
    /// Some node has just restarted.
    Recovery,
    /// A scenario's install is going, from the step that sends what `Scenario::begin_install` asked for
    /// until `Scenario::installing` ends. Faults count as landing in one only once it has ended.
    Install,
    /// The cluster is rolling.
    RollingUpgrade,
}

/// What a run's sustained faults did, as the run found it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sustained {
    /// Partitions that held for longer than a lease.
    pub partitions_past_a_lease: u64,
    /// Processes that booted on a node while a partition cut it off.
    pub boots_inside_partition: u64,
    /// Steps a partition held back from a process that booted inside it.
    pub held_after_boot: u64,
    pub partitions_healed: u64,
    /// Callers answered after a partition healed.
    pub answered_after_heal: u64,
    /// Processes that booted on a disk that was still full.
    pub boots_on_full_disk: u64,
    /// Writes a full disk refused.
    pub refused_writes: u64,
    /// Writes a full disk refused to a process that booted on it.
    pub refused_after_boot: u64,
    pub disks_freed: u64,
    /// Runs that ended on a disk after it got its room back.
    pub finished_after_free: u64,
    /// Damaged uploads that reached the bucket, which refused them.
    pub damaged_refused: u64,
    /// Nodes that booted on a blank disk after losing theirs.
    pub blank_boots: u64,
    /// Nodes lost with their disks that never came back.
    pub gone_for_good: u64,
    pub rolls_finished: u64,
    pub installs_begun: u64,
}
impl Sustained {
    /// Add another run's.
    pub const fn absorb(&mut self, other: Self) {
        self.partitions_past_a_lease += other.partitions_past_a_lease;
        self.boots_inside_partition += other.boots_inside_partition;
        self.held_after_boot += other.held_after_boot;
        self.partitions_healed += other.partitions_healed;
        self.answered_after_heal += other.answered_after_heal;
        self.boots_on_full_disk += other.boots_on_full_disk;
        self.refused_writes += other.refused_writes;
        self.refused_after_boot += other.refused_after_boot;
        self.disks_freed += other.disks_freed;
        self.finished_after_free += other.finished_after_free;
        self.damaged_refused += other.damaged_refused;
        self.blank_boots += other.blank_boots;
        self.gone_for_good += other.gone_for_good;
        self.rolls_finished += other.rolls_finished;
        self.installs_begun += other.installs_begun;
    }
}

/// An app with outside work on a node, as a node's program starts it: its key prefix, the integrations it declares, and the
/// bundle it is started under, if the run names one.
pub(crate) type OutsideApp = (String, Vec<Integration>, Option<String>);

/// How one run goes.
#[derive(Clone)]
pub struct Options {
    pub nodes: Vec<u64>,
    /// Transitions before the run ends, if its scenario is not done sooner.
    pub steps: usize,
    pub faults: Vec<FaultKind>,
    /// These nodes never come back once they die.
    pub stay_dead: Vec<u64>,
    /// How long an actor stays loaded with nothing to do.
    pub idle_ms: u64,
    /// How long an actor's log may grow before its handlers wait for it to be reset.
    pub log_limit_frames: u64,
    /// How many sends may wait on one peer. By default, what the release runtime has.
    pub peer_waiting_limit: Option<usize>,
    pub plant: Option<Plant>,
    /// How likely these kinds are, against the scheduler's ordinary moves, which weigh 10,000, in place
    /// of their usual weights and the seed's rate. For a scenario that looks hard at a few kinds.
    pub rates: Vec<(FaultKind, u32)>,
    /// The kinds of partition a seed picks from.
    pub cut_shapes: Vec<CutShape>,
    /// A partition that keeps one side from the bucket takes a minority of the nodes for that side, so most of the
    /// cluster keeps the store through it (the lead's ruling, 11 November, for the suite's storm). A cut between peers
    /// alone may take any side, and every node's loss of the bucket stays every node's. Off by default.
    pub bucket_cuts_take_a_minority: bool,
    /// One ordinary move in this many is the elected scanner's next scan, as if its time had come, so a
    /// run of a few simulated minutes sees wakes. None by default.
    pub scan_every: usize,
    /// A planted defect: the first actual step of a run this answers for is followed in the run's
    /// recording by the steps it answers with, as if the program had taken them.
    pub plant_illegal_steps: Option<PlantedSteps>,
    /// Keep the run's steps as the lines a log would hold.
    pub keep_log: bool,
    /// What every node holds of the one app a run hosts, for a machine that asks its node what it serves.
    pub bundle: Option<HeldBundle>,
    /// What every node is started with for each app named here by one of its actors, for a run of several apps.
    pub apps: Vec<(String, HeldBundle)>,
    /// What each node's program finds in its store for each app named here by one of its actors, as bytes, and what
    /// that app runs under. These are read as stored IR is, so they may not read at all (S-TENANT-05).
    pub stored_apps: Vec<(String, Vec<u8>, Serving)>,
    /// Where each node's program finds a bundle it was not started with.
    pub store: Option<BundleStore>,
    /// What the bucket holds before any node boots, by key: what a cluster an earlier release ran left there, as a
    /// cluster upgraded in place finds it (S-EVOLVE-04). Empty by default.
    pub preloaded: Vec<(String, Vec<u8>)>,
    /// What the operator's configuration names, as each node reads it when it boots.
    pub operator: OperatorConfig,
    /// The names this cluster's own API answers under, as its operator gives each node them (serve's `--api-name`), each
    /// held to a host alone as serve holds it (`temper_egress::cluster_api::host_alone`). Each node's egress refuses
    /// an app's call to any of them, on every hop, as serve's does (S-DOOR-07). None by default, as serve given none.
    pub api_names: Vec<String>,
    /// The kernel commit each node's operator names (serve's `--kernel-commit`), for a development build. A node says it
    /// runs the commit a release stamped into it, or else this one, by production's own rule
    /// (`temper_host::status::kernel_commit`), and with neither it names none, as serve given none (S-CLUSTER-07). The
    /// scenarios binary is never stamped, so in a run this is the whole of it. None by default.
    pub kernel_commit: Option<String>,
    /// What the operator states for the overdue timers of each app named here by one of its actors (B-10).
    pub overdue_fires: Vec<(String, StatedOverdue)>,
    /// How many steps go by between two looks at the whole world, by every core's own rules and by the assertion library,
    /// each of which reads every actor. One by default. A budget that measures many thousands of actors reads what it came
    /// for from what they do.
    pub steps_between_whole_looks: u64,
    /// Each actor listing is dropped on its way to the bucket, as a fault of the network does, by a scenario's word.
    pub listings_fail: bool,
    /// The runtime runs with what the actor machine's seam asks of a node turned on, and the run goes as
    /// S-LOG-06's kit needs. Off, a run is the pinned runtime's as it stands, lapsed leases ending it.
    pub seam: bool,
    /// A node with no lease yet holds what comes in until it has one, as a node's program is configured. The seam does
    /// this as well.
    pub waits_for_its_lease: bool,
    /// Keep count of what the bucket is asked, by the key it is asked of ([`Sim::bucket_work`]), for a run that measures
    /// a budget.
    pub count_bucket: bool,
    /// How many times its usual ceiling the bucket serves at. Time moves per transition and the bucket serves one
    /// request a pick, so by default it serves about 30 a simulated second however many wait, and a request's wait grows
    /// with the queue, which an S3 bucket's doesn't (DST findings 50). Each ordinary move of time is divided by this,
    /// but for one that waits out a stalled holder's lease. 1 by default, which is the schedule every other scenario runs.
    pub bucket_ceiling: u64,
    /// How many ordinary moves come between two draws for a fault, in or out of a recovery, for a workload
    /// that needs more done between them. No kind and no weight changes, and a draw lands as it always did, so
    /// what a run spends on its work is all this moves. None by default.
    pub work_between_faults: usize,
    /// The outside world this run's nodes reach. With it, every node up runs its outside work as a node does
    /// (S-WORK-07), and that work takes a turn on every transition, unless its node is stalled. Its node's death
    /// takes it, and a node that boots starts it again. A node tells its work each commit it confirms as a node's program
    /// is configured (`temperd_execution::Config::of_a_node`'s `tell_commits`), seam or none, so the world turns no seam
    /// on: a run that wants the seam says so.
    pub outside: Option<OutsideWork>,
    /// What each node finds of each app's modules. A node's outside work runs them, so a run with these has `outside` too.
    pub modules: Vec<ModulesOfApp>,
    /// The cluster's root key, as each node's program reads it from its configuration (serve's `--root-key`). None by
    /// default.
    pub root_key: Option<temper_kernel::seal::KeyBytes>,
    /// Where each node keeps the key table and the vault, as a node's program is told (`--vault-store`). With it, each
    /// life of each node keeps the production vault over the world `VaultAt` names under `root_key` ([`Sim::vault`]), so
    /// a run with it has a root key too. It turns no seam on. None by default.
    pub vault: Option<VaultAt>,
}

/// What a node finds of one app's modules, each as a verdict named it: the name of an actor of that app, the app, and for each
/// module what admission compiled.
#[derive(Clone)]
pub struct ModulesOfApp {
    pub of: String,
    pub app: temper_ir::kinds::App,
    pub artefacts: Vec<temper_wasm::NamedArtefact>,
}

/// One module call a node's outside work carried out, which is what a scenario can see of a call that left no commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModuleRun {
    pub node: u64,
    pub actor: String,
    pub module: temper_ir::values::Name,
    /// An instance ran: its inputs were not refused first.
    pub ran: bool,
}

/// The outside world of a run, and the integrations its nodes serve.
#[derive(Clone)]
pub struct OutsideWork {
    pub world: outside::Outside,
    /// The integrations of the app the nodes serve, as its served bundle declares them.
    pub integrations: Vec<temper_ir::kinds::integration::Integration>,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            nodes: vec![1, 2, 3],
            steps: 1_500,
            // `DiskCorrupted` is left out of these defaults, and so out of a storm that does not turn it on. The
            // vendored storage now fails an actor whose reads, capturer or scrub meet a changed byte on a node's
            // disk, and its next claim restores it from the bucket (DST-FINDINGS 6); in a storm that leaves this kind
            // out, C-09's simulator, which "injects every fault at that boundary", torn writes and other disk faults
            // among them, is not met for it. `ListingsFail` is left out too, and so out of a storm whose focus does not turn
            // it on (`Focus::fails_listings`): it is new under task t-v2-dst-faults, and each storm that draws it draws all
            // of its seeds anew, so it goes into one storm at a time, the main storm first, as each one's seeds are run
            // again with it. `DestinationsSlow` is left out the same way (`Focus::slows_destinations`), first in the
            // outside work's storm, whose calling modules wait on destinations.
            faults: FaultKind::ALL
                .into_iter()
                .filter(|kind| {
                    !matches!(
                        kind,
                        FaultKind::DiskCorrupted | FaultKind::ListingsFail | FaultKind::DestinationsSlow
                    )
                })
                .collect(),
            stay_dead: vec![],
            // What a node's program runs on, as `temperd_runtime::node` starts it.
            idle_ms: temperd_execution::Config::of_a_node().idle_ms,
            log_limit_frames: ExecTuning::default().log_limit_frames,
            peer_waiting_limit: None,
            plant: None,
            rates: vec![],
            cut_shapes: CutShape::ALL.to_vec(),
            bucket_cuts_take_a_minority: false,
            scan_every: 0,
            plant_illegal_steps: None,
            keep_log: false,
            outside: None,
            modules: vec![],
            root_key: None,
            vault: None,
            bundle: None,
            apps: vec![],
            stored_apps: vec![],
            preloaded: vec![],
            store: None,
            operator: OperatorConfig::default(),
            api_names: vec![],
            kernel_commit: None,
            overdue_fires: vec![],
            steps_between_whole_looks: 1,
            listings_fail: false,
            seam: false,
            // A node holds what comes in until it has a lease, as a node's program is configured
            // (`temperd_execution::Config::of_a_node`), and never refuses it for want of one.
            waits_for_its_lease: temperd_execution::Config::of_a_node().waits_for_its_lease,
            count_bucket: false,
            bucket_ceiling: 1,
            work_between_faults: 0,
        }
    }
}

/// What one of the suite's focused storms leans on (decision 208, `Options::weighted_for_a_storm`): a factor
/// for each family of faults, by the family's place (crashes and a node lost, torn writes and lost syncs, stalls, a
/// takeover, the network, the store's losses, a corrupted upload, the disk, clock skew, a store's conflict, slowness, a
/// roll), which multiplies its kinds' weights, 1 leaving it as the storm of every invariant has it and none turning it
/// off; and whether disk corruption is drawn with the disk's other faults (decision 209).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Focus {
    pub families: [u32; 12],
    pub corrupts_disks: bool,
    /// The bucket fails a node's request handler listings for a while among the store's losses (`FaultKind::ListingsFail`).
    pub fails_listings: bool,
    /// The outside world's destinations answer late for a while, past a module call's deadline, among slowness
    /// (`FaultKind::DestinationsSlow`).
    pub slows_destinations: bool,
}

impl Focus {
    /// No family leaned on, and no disk corrupted: the storm of every invariant's mix. Its actor listings fail among the
    /// store's losses, so a request handler's failed listing is in its reach (S-COMMIT-02: a failed listing is no listing that
    /// found none, task t-v2-dst-faults).
    pub const NONE: Self = Self {
        families: [1; 12],
        corrupts_disks: false,
        fails_listings: true,
        slows_destinations: false,
    };
}

impl Options {
    /// A seed's run of the suite's storm (decision 191 (a)): the defaults, with the faults this seed draws, as
    /// temperd's own storm draws its mix (vendor/temperd/crates/dst/src/scenarios/swarm.rs, `Swarm::draw`). Each
    /// family of faults is on in about three seeds of four, each family on its own, and an on family's weights are its
    /// kinds' usual weights times 1, 2 or 4. A seed that drew no fault family on gets one (a roll is none), so no seed
    /// runs without faults.
    /// The kinds are `default`'s, and a family that is off has its kinds off and weighed nothing. Only the suite's
    /// storms and their written schedules run this. temper-sim's own seeds (admission's, the assertion library's report)
    /// keep `default`'s faults at their usual weights and the seed's rate, and the suite's model replay draws none (its
    /// row in checks/dst-guards/fault-free.txt).
    /// A focused storm (decision 208) leans on its own families (`Focus`): the seed draws each family on or off, and its
    /// factor, as for any storm, and then each family's weights are multiplied by the storm's own factor for it
    /// (`Focus::families`), so a storm leans on the faults its promises turn on and turns none off; and with
    /// `Focus::corrupts_disks` disk corruption is drawn among the disk's faults (decision 209: the commits storm draws it,
    /// though the pinned runtime does not keep its facts under it, DST-FINDINGS 6). `Focus::NONE` is the storm of every
    /// invariant's mix, as this was before focused storms.
    #[must_use]
    pub fn weighted_for_a_storm(seed: u64, focus: Focus) -> Self {
        // Each kind's family, as temperd's storm groups its own kinds of step (crashes, power loss, pauses, handoffs,
        // the network, the store's losses, damage, the disk, skew): a match, so every kind has one.
        let family = |kind: FaultKind| -> usize {
            match kind {
                FaultKind::CrashRestart
                | FaultKind::CrashInCommit
                | FaultKind::CrashBetweenWrites
                | FaultKind::NodeLost => 0,
                FaultKind::TornWrite | FaultKind::LostFsync => 1,
                FaultKind::StalledHolder | FaultKind::HandlerStalled => 2,
                FaultKind::Takeover => 3,
                FaultKind::Partition
                | FaultKind::MessageLost
                | FaultKind::MessageDelayed
                | FaultKind::MessageDuplicated
                | FaultKind::MessageReordered => 4,
                FaultKind::StoreReplyLost
                | FaultKind::StoreRequestTimedOut
                | FaultKind::AskAnswerLost
                | FaultKind::ListingsFail => 5,
                FaultKind::UploadCorrupted => 6,
                FaultKind::DiskError | FaultKind::DiskFull | FaultKind::DiskReadsFail | FaultKind::DiskCorrupted => 7,
                FaultKind::ClockSkew => 8,
                FaultKind::StoreConflict => 9,
                FaultKind::SlowStore | FaultKind::SlowNetwork | FaultKind::DestinationsSlow => 10,
                FaultKind::RollingUpgrade => 11,
            }
        };
        let families = 12;
        let mut draw = Schedule::stream(seed, "suite storm faults");
        let mut on = vec![false; families];
        let mut times = vec![1; families];
        for at in 0..families {
            on[at] = draw.choose(4) != 0;
            times[at] = [1, 2, 4][draw.choose(3)];
        }
        // A roll (the last family) is no fault, so a seed whose fault families are all off gets one of them.
        let fault_families = families - 1;
        if !on[..fault_families].contains(&true) {
            on[draw.choose(fault_families)] = true;
        }
        let mut kinds = Self::default().faults;
        if focus.corrupts_disks {
            kinds.push(FaultKind::DiskCorrupted);
        }
        if focus.fails_listings {
            kinds.push(FaultKind::ListingsFail);
        }
        if focus.slows_destinations {
            kinds.push(FaultKind::DestinationsSlow);
        }
        let faults: Vec<FaultKind> = kinds.iter().copied().filter(|kind| on[family(*kind)]).collect();
        let rates = kinds
            .iter()
            .map(|kind| {
                let at = family(*kind);
                (
                    *kind,
                    if on[at] {
                        kind.weight() * times[at] * focus.families[at]
                    } else {
                        0
                    },
                )
            })
            .collect();
        Self {
            faults,
            rates,
            bucket_cuts_take_a_minority: true,
            ..Self::default()
        }
    }
    /// A run as a node's program is configured, whatever that is now: DST holds what a node runs.
    #[must_use]
    pub fn as_a_node_runs() -> Self {
        let node = temperd_execution::Config::of_a_node();
        Self {
            seam: node.seam,
            waits_for_its_lease: node.waits_for_its_lease,
            ..Self::default()
        }
    }
}

impl Debug for Options {
    /// Whether a plant's steps are set, and not what they are. A derive would print the function's
    /// address, which differs on every run.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Options")
            .field("nodes", &self.nodes)
            .field("steps", &self.steps)
            .field("faults", &self.faults)
            .field("stay_dead", &self.stay_dead)
            .field("idle_ms", &self.idle_ms)
            .field("log_limit_frames", &self.log_limit_frames)
            .field("plant", &self.plant)
            .field("rates", &self.rates)
            .field("cut_shapes", &self.cut_shapes)
            .field("bucket_cuts_take_a_minority", &self.bucket_cuts_take_a_minority)
            .field("scan_every", &self.scan_every)
            .field("plant_illegal_steps", &self.plant_illegal_steps.is_some())
            .field("keep_log", &self.keep_log)
            .field("outside", &self.outside.is_some())
            .field("root_key", &self.root_key.is_some())
            .field("vault", &self.vault)
            .field("bundle", &self.bundle.is_some())
            .field("apps", &self.apps.len())
            .field("bucket_ceiling", &self.bucket_ceiling)
            .field("overdue_fires", &self.overdue_fires)
            .field("steps_between_whole_looks", &self.steps_between_whole_looks)
            .field("work_between_faults", &self.work_between_faults)
            .finish()
    }
}

/// What a plant adds to a run's recording after an actual step. Nothing, until the step it waits for.
pub type PlantedSteps = fn(&ProtocolStep) -> Vec<ProtocolStep>;
/// How a run says a plant's last step, and no other, was what the trace check refused.
pub const LAST_PLANTED_STEP: &str = "the last planted step";
/// How a run says every step of a plant was allowed.
pub const PLANTED_STEPS_WENT_THROUGH: &str = "the planted steps all went through";

/// How long an idle actor stays loaded on a node on plain settings, as the runtime has it.
#[must_use]
pub fn idle_ms_on_plain_settings() -> u64 {
    temperd_execution::Config::default().idle_ms
}

/// What the bucket was asked of one key, or of one prefix's listing, counted at the I/O boundary as each request reaches
/// it (section 16's deterministic work counters).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BucketWork {
    pub gets: u64,
    pub bytes_read: u64,
    pub lists: u64,
    pub puts: u64,
    pub bytes_written: u64,
    pub deletes: u64,
}

impl BucketWork {
    /// Trips to the bucket.
    #[must_use]
    pub const fn trips(&self) -> u64 {
        self.gets + self.lists + self.puts + self.deletes
    }
    /// This and another's together.
    #[must_use]
    pub const fn and(self, other: Self) -> Self {
        Self {
            gets: self.gets + other.gets,
            bytes_read: self.bytes_read + other.bytes_read,
            lists: self.lists + other.lists,
            puts: self.puts + other.puts,
            bytes_written: self.bytes_written + other.bytes_written,
            deletes: self.deletes + other.deletes,
        }
    }
}

/// A message a workload wants sent.
#[derive(Clone, Debug)]
pub struct Request {
    pub actor: String,
    pub body: Vec<u8>,
}

/// Does this request's actor come with it? A takeover's fault can't aim it at another actor, as a production caller's
/// routing never would: any move, which its caller sent to the actor of the record it names by whatever name the request handler
/// gives it, or an ask of the one platform log it means.
fn keeps_its_actor(request: &Request) -> bool {
    MoveRequest::from_bytes(&request.body).is_ok() || PlatformRequest::from_bytes(&request.body).is_ok()
}

/// Does this request name its actor whole, as the runtime holds it? Its sender aimed it at that actor, so a takeover's
/// fault can't aim it at another, whose log would take a move meant for this one.
fn names_its_actor_whole(request: &Request) -> bool {
    runtime_name(&request.actor) == request.actor
}

/// How production's request handler ended on a node, for one request (`Sim::drive_request`).
enum RequestProgress<T> {
    Ended(T),
    /// It handed the request on to its actor.
    HandedOn,
    /// The node's life ended first, and took the request and its connection with it.
    Gone,
}

/// How a request's beginning at its node ended (`Sim::before_a_request`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Begun {
    /// Its node's listener handed it on, and the node's asks of its grants before a request have ended.
    Goes,
    /// Its node's listener held it to its deadline, so its caller is told the node is not ready
    /// (`temper_api::http::not_ready`).
    NotReady,
    /// Its node was down, or its life ended first and took the request's connection with it.
    Gone,
}

/// Something a scenario hears of, as it happens.
#[derive(Clone, Debug)]
pub enum Event {
    /// A caller got this reply.
    Answered {
        /// The caller's node, which answered it.
        node: u64,
        call: u64,
        actor: String,
        body: Vec<u8>,
        reply: Vec<u8>,
    },
    /// A caller got an error. If the handler might have run, `may_have_run` says so.
    NotAnswered {
        /// The caller's node.
        node: u64,
        call: u64,
        actor: String,
        body: Vec<u8>,
        may_have_run: bool,
        /// What the caller was told, in the words of whatever told it.
        error: String,
        /// What the caller was told, as the runtime typed it.
        told: SendError,
    },
    /// A handler started on this holder.
    Started {
        node: u64,
        actor: String,
        epoch: u64,
        body: Vec<u8>,
    },
    /// A run of this timer began on this node. `set` is false if a failed run left this setting of it
    /// behind its rollback, which only a commit may set.
    TimerStarted {
        node: u64,
        actor: String,
        timer: String,
        set: bool,
    },
    /// A caller sent this request. A handler may start on it from here on, any number of times.
    Called { actor: String, body: Vec<u8> },
    /// A run's transaction is about to commit on this node. `rows` is every row it will leave, if they could
    /// be read, `made` the keys of those it wrote, `request` a message's body if a message started it, and
    /// `sends` what it sends and to whom.
    Committing {
        node: u64,
        actor: String,
        request: Option<Vec<u8>>,
        rows: Option<Vec<Row>>,
        made: Vec<Vec<u8>>,
        sends: Vec<(String, Vec<u8>)>,
    },
    /// A run's transaction committed on this node, as the run's report to its node says, with `made`, the rows the
    /// `Committing` before it read that it wrote, keys and values: which log changed, for an observer that reads each commit once, from
    /// its node, as it commits (decision 208). Once for each commit. A commit whose node went
    /// down before its report has none, and neither has one a plant takes as failed (`Plant::RunsTakenAsFailed`,
    /// `Plant::TimerRunsTakenAsFailed`), which has its `RolledBack`. `call` is the client's call whose message the run
    /// served, as the message's name on the network says (`Cluster::call_of_arrival`), and `None` for a run no client's
    /// send started (a timer's, a library's, a handler's send's, a wake's) or one whose message the core no longer held
    /// when it began.
    Committed {
        node: u64,
        actor: String,
        made: Vec<Row>,
        call: Option<u64>,
    },
    /// A failed run's transaction rolled back on this node, and these keys show now that did not, or held
    /// something else, when it began. Once for each rollback its report says: `left` is `None` when the database
    /// could not be read at the run's start or at its report, so what the rollback left can't be told, and the log is
    /// still named, for an observer that reads each change to a log from its node (decision 208).
    RolledBack {
        node: u64,
        actor: String,
        left: Option<Vec<String>>,
    },
    /// A run's transaction ended on this holder, and its outcome waits behind the ownership check.
    /// A message's run has its body.
    Finished {
        node: u64,
        actor: String,
        epoch: u64,
        body: Option<Vec<u8>>,
        /// The bucket's owner record had already moved past this holder, so no reply to this run may
        /// ever reach its caller.
        replaced: bool,
    },
    /// This holder's ownership check let its waiting outcomes go. `requests` is the body of each that had a
    /// message, and `found_own` whether the read the check rests on found this holder still the owner.
    Released {
        node: u64,
        actor: String,
        epoch: u64,
        requests: Vec<Vec<u8>>,
        found_own: bool,
    },
    /// This many of the holder's waiting outcomes, oldest first, passed its ownership check, a run with no caller's
    /// included, which `Released` says nothing of.
    OutcomesLeft { node: u64, actor: String, count: usize },
    /// This node's claim went through and it is restoring the actor.
    RestoreBegan { node: u64, actor: String, epoch: u64 },
    /// This holder's database is ready, and these rows are what a restore gave it.
    Restored {
        node: u64,
        actor: String,
        epoch: u64,
        rows: Vec<Row>,
    },
    /// A handler's message passed the check and left this node.
    SendLeft {
        node: u64,
        from: String,
        to: String,
        id: u64,
    },
    /// A frame left this node for another.
    Transmitted { from: u64, to: u64 },
    /// A timer's wake left this node for another, as a frame of its own.
    WakeSent {
        from: u64,
        to: u64,
        actor: String,
        entry: String,
    },
    /// This node asked for a connection to another.
    ConnectionAsked { from: u64, to: u64 },
    /// A planned handoff of this actor finished, as the release runtime tells whoever runs a node.
    HandedOff { node: u64, actor: String },
    /// This node stopped and holds nothing now, as the release runtime tells whoever runs a node.
    Stopped { node: u64, reason: String },
    /// This node unloaded an idle actor.
    Unloaded { node: u64, actor: String },
    /// This actor's start ended on this node, as the release runtime tells whoever runs a node.
    StartEnded { node: u64, actor: String },
    /// This node's program heard a commit of this actor confirmed, as a production node's program hears each commit its
    /// node confirms once it runs off its handlers (serve's program: `outside::start`'s `hear_commit`), which a status's
    /// hold wakes on.
    CommitConfirmed { node: u64, actor: String },
    /// Storage gave up on this actor on this node, as the release runtime tells whoever runs a node.
    StoreFailed { node: u64, actor: String },
    /// This node's machine is gone, disk and all. If `returns`, a blank one takes its number.
    NodeLost {
        node: u64,
        returns: bool,
        /// The actors it had a place for when it went.
        holding: Vec<String>,
    },
    /// In a roll, this node came back on this version. Today every version is the same program.
    Upgraded { node: u64, version: u64 },
    /// What the seam's node part said.
    Node(conformance::NodeEvent),
}

impl Event {
    /// How this call ended, in the terms the kernel reads, if this is a call ending.
    #[must_use]
    pub fn call_ended(&self) -> Option<(&str, CallEnded<'_>)> {
        match self {
            Self::Answered { actor, reply, .. } => Some((actor, CallEnded::Replied(reply))),
            Self::NotAnswered { actor, told, .. } => Some((
                actor,
                match told {
                    SendError::Handler(_) => CallEnded::HandlerFailed,
                    SendError::NeverRan(_) => CallEnded::NeverRan,
                    SendError::Unknown(_) => CallEnded::MayHaveRun,
                },
            )),
            _ => None,
        }
    }
    /// Its caller was told there was no connection: an actor listing failed, or the node it asked died with it out.
    #[must_use]
    pub const fn found_no_connection(&self) -> bool {
        matches!(
            self,
            Self::NotAnswered {
                told: SendError::NeverRan(NeverRan::NoConnection),
                ..
            }
        )
    }

    /// What a caller hears of this call if it was a write (S-COMMIT-02), the write asking what its bytes ask (DST
    /// findings 185: a keyed write that never ran is unknown).
    #[must_use]
    pub fn write_outcome(&self) -> Option<WriteOutcome> {
        let (actor, ended) = self.call_ended()?;
        let (Self::Answered { body, .. } | Self::NotAnswered { body, .. }) = self else {
            return None;
        };
        Some(write_outcome(actor, Asks::of(body), ended))
    }
    /// What a caller hears of this call if it was a read (S-COMMIT-02).
    #[must_use]
    pub fn read_outcome(&self) -> Option<ReadOutcome> {
        let (actor, ended) = self.call_ended()?;
        Some(read_outcome(actor, ended))
    }
    /// What a refused caller reads of this call (S-POLICY-06), if it was refused.
    #[must_use]
    pub fn refusal(&self) -> Option<TypedRefusal> {
        let (_, ended) = self.call_ended()?;
        heard_refusal(ended)
    }
    /// What a caller hears of this call if it was a page of a record's history (S-READ-05).
    #[must_use]
    pub fn history_outcome(&self) -> Option<HistoryOutcome> {
        let (actor, ended) = self.call_ended()?;
        Some(history_outcome(actor, ended))
    }
}

/// Committed rows under a prefix. `None` while a handler has the database open.
pub type Rows = Result<Option<Vec<Row>>, String>;
/// As [`Rows`], with the storage's own failure, whose kind says whether the disk refused the read.
pub type RowsOrFailure = Result<Option<Vec<Row>>, ReadFailure>;

/// How a node's committed read failed, as the runtime said it (`temperd_dst::ReadFailed`), case for case and with the
/// storage's own failure in each, so the suite's judges read it through the simulator's crate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReadFailure {
    /// A handler's panic poisoned the database's lock: a bug of what ran.
    Poisoned(StoreFailure),
    /// The storage's own failure, whose kind says whether the disk refused the read.
    Storage(StoreFailure),
    /// The database read back what its process never wrote to it (DST-FINDINGS 6): its activation fails, and the next
    /// claim restores the actor from the bucket.
    Damaged(StoreFailure),
}

impl From<ReadFailed> for ReadFailure {
    fn from(failed: ReadFailed) -> Self {
        match failed {
            ReadFailed::Poisoned(failure) => Self::Poisoned(failure),
            ReadFailed::Storage(failure) => Self::Storage(failure),
            ReadFailed::Damaged(failure) => Self::Damaged(failure),
        }
    }
}

/// The name this actor's files sit under in the bucket, whichever machine a run serves (`Sim::bucket_prefix`).
fn bucket_prefix(actor: &str) -> String {
    format!("{}/", temperd_ownership::actor_prefix(&runtime_name(actor)))
}

/// What checks may read of a cluster, whichever actor it runs.
trait Peek {
    /// This name's runtime form, as [`runtime_name`] gives it, worked out once in the run.
    fn runtime(&self, actor: &str) -> String;
    fn booted(&self, node: u64) -> bool;
    /// How many times this node has booted: which life of it runs now.
    fn boots(&self, node: u64) -> u64;
    fn up(&self, node: u64) -> bool;
    fn paused(&self, node: u64) -> bool;
    fn can_serve(&self, node: u64) -> bool;
    fn engine(&self, node: u64) -> Option<&Engine>;
    fn rows(&self, node: u64, actor: &str, prefix: &[u8]) -> Rows;
    fn commit_now(&self, node: u64, actor: &str) -> Option<u64>;
    fn rows_or_failure(&self, node: u64, actor: &str, prefix: &[u8]) -> RowsOrFailure;
    fn reopened_rows_or_failure(&self, node: u64, actor: &str, prefix: &[u8]) -> RowsOrFailure;
    fn gone_for_good(&self, node: u64, actor: &str) -> bool;
    fn timers(&self, node: u64, actor: &str) -> Result<Option<Vec<String>>, String>;
    fn owner_epoch(&self, actor: &str) -> Option<u64>;
    fn owner_node(&self, actor: &str) -> Option<u64>;
    fn elapsed_ms(&self) -> u64;
    fn wall_ms(&self) -> u64;
    fn entries_contended(&self) -> u64;
    fn bitten(&self) -> Bitten;
    fn disk_reads(&self, node: u64) -> u64;
    fn now_on(&self, node: u64) -> Option<Now>;
    fn transitions(&self) -> usize;
    fn job_waiting(&self, node: u64, kind: JobKind) -> Option<u64>;
    fn ready(&self, node: u64, actor: &str) -> bool;
    fn stored_keys(&self, actor: &str) -> Vec<String>;
    /// What a restore of this actor would hold, as temperd's own replay rebuilds it from the bucket now (`Sim::rebuilt_rows`).
    fn rebuilt_rows(&self, actor: &str) -> Rows;
    fn board_rows(&self, node: u64) -> Vec<Row>;
    /// What the timers audit holds a restore of this actor would return (`Cluster::restorable_timers`).
    fn restorable_timers(&self, actor: &str) -> Option<&TimerImage>;
    /// How many times the timers audit's restorable state of any actor has changed (`Cluster::restorable_changes`).
    fn restorable_changes(&self) -> u64;
}
/// The cluster a run drives, with the runtime form of each name it has been asked of (`runtime_name`), each worked out
/// once in the run (storm-speed, 14 November): a name's runtime form is a function of the name alone, and parsing a name
/// the kernel wrote (`mint_running`) at every ask of a node's view was a tenth of a storm seed's run. It is the run's own,
/// beside its `Sim`, and the vendored cluster is reached through it as it was.
pub struct Peeked<A: SimActor> {
    cluster: Cluster<A>,
    names: std::cell::RefCell<BTreeMap<String, String>>,
}

impl<A: SimActor> Peeked<A> {
    fn new(cluster: Cluster<A>) -> Self {
        Self {
            cluster,
            names: std::cell::RefCell::default(),
        }
    }
}

/// As the cluster it holds shows itself: the names are a cache of `runtime_name`, which says nothing more.
impl<A: SimActor> Debug for Peeked<A>
where
    Cluster<A>: Debug,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        Debug::fmt(&self.cluster, f)
    }
}

impl<A: SimActor> std::ops::Deref for Peeked<A> {
    type Target = Cluster<A>;
    fn deref(&self) -> &Cluster<A> {
        &self.cluster
    }
}

impl<A: SimActor> std::ops::DerefMut for Peeked<A> {
    fn deref_mut(&mut self) -> &mut Cluster<A> {
        &mut self.cluster
    }
}

impl<A: SimActor> Peek for Peeked<A> {
    fn runtime(&self, actor: &str) -> String {
        if let Some(name) = self.names.try_borrow().ok().and_then(|names| names.get(actor).cloned()) {
            return name;
        }
        let name = runtime_name(actor);
        if let Ok(mut names) = self.names.try_borrow_mut() {
            names.insert(actor.to_owned(), name.clone());
        }
        name
    }
    fn board_rows(&self, node: u64) -> Vec<Row> {
        Cluster::board_rows(&self.cluster, node)
    }
    fn booted(&self, node: u64) -> bool {
        Cluster::booted(&self.cluster, node)
    }
    fn boots(&self, node: u64) -> u64 {
        Cluster::boots(&self.cluster, node)
    }
    /// A process that has stopped serving, and waits only to be replaced, is not up.
    fn up(&self, node: u64) -> bool {
        Cluster::up(&self.cluster, node)
    }
    fn can_serve(&self, node: u64) -> bool {
        Cluster::can_serve(&self.cluster, node)
    }
    fn paused(&self, node: u64) -> bool {
        Cluster::paused(&self.cluster, node)
    }
    fn engine(&self, node: u64) -> Option<&Engine> {
        Cluster::engine(&self.cluster, node)
    }
    /// An observer's read of the node's committed rows (decision 217): from its disk's files, outside every connection
    /// the node has, so a judge's read changes nothing of the run (`Cluster::observed_rows`).
    fn rows(&self, node: u64, actor: &str, prefix: &[u8]) -> Rows {
        self.observed_rows(node, &self.runtime(actor), prefix)
    }
    fn commit_now(&self, node: u64, actor: &str) -> Option<u64> {
        Cluster::commit_now(&self.cluster, node, &self.runtime(actor))
    }
    /// The same, saying how a read the disk fails now fails (`Cluster::observed_rows_or_failure`).
    fn rows_or_failure(&self, node: u64, actor: &str, prefix: &[u8]) -> RowsOrFailure {
        self.observed_rows_or_failure(node, &self.runtime(actor), prefix)
            .map_err(ReadFailure::from)
    }
    /// The same, read as the node would read them on its next claim (`Cluster::reopened_rows_or_failure`).
    fn reopened_rows_or_failure(&self, node: u64, actor: &str, prefix: &[u8]) -> RowsOrFailure {
        Cluster::reopened_rows_or_failure(&self.cluster, node, &self.runtime(actor), prefix).map_err(ReadFailure::from)
    }
    /// This node's last copy of this actor is gone for good: its next claim would not reuse it (`Cluster::gone_for_good`).
    fn gone_for_good(&self, node: u64, actor: &str) -> bool {
        Cluster::gone_for_good(&self.cluster, node, &self.runtime(actor))
    }
    fn timers(&self, node: u64, actor: &str) -> Result<Option<Vec<String>>, String> {
        self.committed_timers(node, &self.runtime(actor))
    }
    fn owner_epoch(&self, actor: &str) -> Option<u64> {
        self.owner_of(&self.runtime(actor)).map(|owner| owner.epoch)
    }
    fn owner_node(&self, actor: &str) -> Option<u64> {
        self.owner_of(&self.runtime(actor))?.holder.map(|process| process.node)
    }
    fn elapsed_ms(&self) -> u64 {
        Cluster::elapsed_ms(&self.cluster)
    }
    fn entries_contended(&self) -> u64 {
        Cluster::entries_contended(&self.cluster)
    }
    fn wall_ms(&self) -> u64 {
        self.wall_now()
    }
    fn bitten(&self) -> Bitten {
        Cluster::bitten(&self.cluster)
    }
    fn disk_reads(&self, node: u64) -> u64 {
        Cluster::disk_reads(&self.cluster, node)
    }
    fn now_on(&self, node: u64) -> Option<Now> {
        Cluster::now_on(&self.cluster, node)
    }
    fn transitions(&self) -> usize {
        self.trace.len()
    }
    fn job_waiting(&self, node: u64, kind: JobKind) -> Option<u64> {
        let jobs = self.outstanding(node).jobs;
        jobs.into_iter().find(|work| self.job_kind(node, *work) == Some(kind))
    }
    fn ready(&self, node: u64, actor: &str) -> bool {
        self.booted(node) && self.status(node, &self.runtime(actor)).active
    }
    fn stored_keys(&self, actor: &str) -> Vec<String> {
        Cluster::stored_keys(&self.cluster, &self.runtime(actor))
    }
    fn rebuilt_rows(&self, actor: &str) -> Rows {
        let prefix = bucket_prefix(actor);
        temperd_dst::replay::restorable_rows(prefix.trim_end_matches('/'), self.stored_objects(&prefix))
    }
    fn restorable_timers(&self, actor: &str) -> Option<&TimerImage> {
        Cluster::restorable_timers(&self.cluster, &self.runtime(actor))
    }
    fn restorable_changes(&self) -> u64 {
        Cluster::restorable_changes(&self.cluster)
    }
}

/// One node, as checks inside it see it.
pub struct NodeView<'a> {
    cluster: &'a dyn Peek,
    id: u64,
    starts: Option<&'a NodeStarts>,
    /// What this life's first start said of its configuration, once its program's start has ended.
    reports: &'a [StartReport],
    /// This life's program has begun its outside work and its hearing of the commits it confirms.
    hears_its_commits: bool,
    kernel_commit: Option<&'a KernelCommit>,
    /// The number this life's program drew as it began.
    life: Option<u64>,
}
impl NodeView<'_> {
    /// The kernel commit this node says it runs, as a production node's status says it (S-CLUSTER-07): what a release
    /// stamped into it, or else what its operator names (`Options::kernel_commit`). `None` when neither names one, and
    /// then a production node gives no status.
    #[must_use]
    pub const fn kernel_commit(&self) -> Option<&KernelCommit> {
        self.kernel_commit
    }
    #[must_use]
    pub const fn id(&self) -> u64 {
        self.id
    }
    /// The number this life of the node drew as its program began, as serve draws its life once `Node::start` returns:
    /// the life its shell's nonces, its vault's draws and its jitter are derived under (`temper_host::request_nonce`,
    /// `VaultDraws`, `Jitter`). `None` until this life's program has begun.
    #[must_use]
    pub const fn life(&self) -> Option<u64> {
        self.life
    }
    /// How many processes this node has had, so this one's life is told from an earlier one's, as whatever a process
    /// holds goes with it.
    #[must_use]
    pub fn boots(&self) -> u64 {
        self.cluster.boots(self.id)
    }
    /// This node's own monotonic clock, as what runs on it reads it: `None` for a node that never booted.
    #[must_use]
    pub fn mono_ms(&self) -> Option<u64> {
        self.cluster.now_on(self.id).map(|now| now.mono_ms)
    }
    /// This node takes new work, as a caller can tell from its answers: it is not shutting down.
    #[must_use]
    pub fn admitting(&self) -> bool {
        self.cluster.engine(self.id).is_some_and(|e| e.execution().admitting())
    }
    /// This node's process is stalled, as a caller can tell from its silence: what it is sent waits until it runs again.
    #[must_use]
    pub fn stalled(&self) -> bool {
        self.cluster.paused(self.id)
    }
    /// The actors this node has a place for.
    #[must_use]
    pub fn actors(&self) -> Vec<String> {
        self.cluster
            .engine(self.id)
            .map_or_else(Vec::new, |e| e.execution().actors().map(scenario_name).collect())
    }
    /// Some run holds this actor's handler slot here.
    #[must_use]
    pub fn run_open(&self, actor: &str) -> bool {
        let view = self
            .cluster
            .engine(self.id)
            .and_then(|e| e.execution().view(&self.cluster.runtime(actor)));
        view.is_some_and(|v| v.run_open)
    }
    /// This node's own wall clock, as what runs on it reads time, skew and all: `None` for a node that never booted.
    #[must_use]
    pub fn wall_ms(&self) -> Option<u64> {
        self.cluster.now_on(self.id).map(|now| now.wall_ms)
    }
    /// This node's holder of the actor has finished its restore.
    #[must_use]
    pub fn ready(&self, actor: &str) -> bool {
        self.cluster.ready(self.id, actor)
    }
    /// The earliest timer this node knows the actor has.
    #[must_use]
    pub fn earliest_timer_ms(&self, actor: &str) -> Option<u64> {
        let engine = self.cluster.engine(self.id)?;
        engine.timers().earliest_known_ms(&self.cluster.runtime(actor))
    }
    /// Every row this life of this node has on its board.
    #[must_use]
    pub fn board(&self) -> Vec<Row> {
        self.cluster.board_rows(self.id)
    }
    /// The last deploy of the app whose names start with this that this life of this node has passed.
    #[must_use]
    pub fn barrier_passed(&self, app: &str) -> Option<u64> {
        let Ok(RunningScope::Actor(control)) = mint_running(&format!("{app}{CONTROL_ACTOR}")) else {
            return None;
        };
        let key = barrier_key(&BoardApp::of(&control.app()));
        let rows = self.cluster.board_rows(self.id);
        let row = rows.into_iter().find(|(at, _)| *at == key)?;
        position_on_board(&row.1)
    }
    pub fn rows(&self, actor: &str, prefix: &[u8]) -> Rows {
        self.cluster.rows(self.id, actor, prefix)
    }
    /// The commit this node's database of this actor stands at, as its writer counts them, read with no read of its
    /// rows: an observer that reads a log once it changes (decision 208) tells by it that the log moved, whatever moved
    /// it. `None` while the database is not here.
    #[must_use]
    pub fn commit_now(&self, actor: &str) -> Option<u64> {
        self.cluster.commit_now(self.id, actor)
    }
    /// As [`Self::rows`], with the storage's own failure if the read fails: an observer can tell from its kind whether
    /// the node's disk refused the read.
    pub fn rows_or_failure(&self, actor: &str, prefix: &[u8]) -> RowsOrFailure {
        self.cluster.rows_or_failure(self.id, actor, prefix)
    }
    /// As [`Self::rows_or_failure`], read as this node would read them were it to let the actor go and claim it again:
    /// its files opened by production's reuse, and the actor restored from the bucket by production's install where
    /// they read as damage (`Cluster::reopened_rows_or_failure`).
    pub fn reopened_rows_or_failure(&self, actor: &str, prefix: &[u8]) -> RowsOrFailure {
        self.cluster.reopened_rows_or_failure(self.id, actor, prefix)
    }
    /// The timers committed here, by name. `None` while a handler has the database open.
    pub fn timers(&self, actor: &str) -> Result<Option<Vec<String>>, String> {
        self.cluster.timers(self.id, actor)
    }
    /// What this actor's latest start here read through its transaction, if it ended ready (S-CLUSTER-06).
    #[must_use]
    pub fn read_by_start(&self, actor: &str) -> Option<StartRead> {
        self.starts?.read_by_start(&self.cluster.runtime(actor))
    }
    /// How this node has a place for this actor, as serve's status says it, by production's own rule
    /// (`temper_host::status::placed`): `None` for an actor this node has no place for.
    fn placed(&self, actor: &str, next_due_ms: Option<u64>) -> Option<Placed> {
        let name = self.cluster.runtime(actor);
        let view = self.cluster.engine(self.id).and_then(|e| e.execution().view(&name))?;
        let hold = (view.serving(), view.in_its_hook());
        Some(temper_host::status::placed(name, view.epoch(), hold, next_due_ms))
    }
    /// How this node holds this actor now, and the epoch of its activation here if it has one.
    fn holding(&self, actor: &str) -> (Holding, Option<u64>) {
        self.placed(actor, None)
            .map_or((Holding::NotHeld, None), |placed| (placed.holding, placed.epoch))
    }
    /// How this actor's start stands on this node (S-CLUSTER-03, S-TENANT-05).
    #[must_use]
    pub fn start_status(&self, actor: &str) -> StartStatus {
        let (holding, _) = self.holding(actor);
        let starts = self.starts;
        starts.map_or(StartStatus::Starting, |starts| {
            starts.status(&self.cluster.runtime(actor), holding)
        })
    }
    /// This actor's activation here is being built again, after a run of it rolled back or a timer of it failed.
    #[must_use]
    pub fn rebuilding(&self, actor: &str) -> bool {
        let engine = self.cluster.engine(self.id);
        let view = engine.and_then(|e| e.execution().view(&self.cluster.runtime(actor)));
        view.is_some_and(|view| view.stage == temperd_execution::core::Stage::Rebuilding)
    }
    /// This actor's start hook is what runs next here: its first snapshot, if it stores one first, has been stored.
    #[must_use]
    pub fn in_its_hook(&self, actor: &str) -> bool {
        let engine = self.cluster.engine(self.id);
        let view = engine.and_then(|e| e.execution().view(&self.cluster.runtime(actor)));
        view.is_some_and(|view| view.in_its_hook())
    }
    /// What this node says of each actor it has a place for and each start of this life, as a status reads it
    /// (S-CLUSTER-07).
    #[must_use]
    pub fn actor_reports(&self) -> Vec<ActorReport> {
        // Each actor this node has a slot for is told as production's rule tells it. One with no view here, which an
        // execution never lists, would be told as held by no one, as before.
        let placed = self.actors().into_iter().map(|actor| {
            let next_due_ms = self.earliest_timer_ms(&actor);
            self.placed(&actor, next_due_ms).unwrap_or_else(|| Placed {
                actor: self.cluster.runtime(&actor),
                holding: Holding::NotHeld,
                epoch: None,
                next_due_ms,
            })
        });
        self.starts
            .map_or_else(Vec::new, |starts| starts.actor_reports(placed.collect()))
    }
    /// Each actor [`Self::actor_reports`] says this node serves (`Holding::Serving`), by its runtime name, with the epoch
    /// it serves it under, in that order: the same reports' holdings, read without the timers and starts a report adds,
    /// which a holding does not depend on (`temper_host::status::placed`, `temper_kernel::start::actor_report`).
    #[must_use]
    pub fn serving(&self) -> Vec<(String, u64)> {
        if self.starts.is_none() {
            return Vec::new();
        }
        let serving = self.actors().into_iter().filter_map(|actor| {
            let placed = self.placed(&actor, None)?;
            match placed.holding {
                Holding::Serving { epoch } => Some((placed.actor, epoch)),
                Holding::NotHeld | Holding::InItsHook | Holding::OnItsWay => None,
            }
        });
        serving.collect()
    }
    /// What this node says of each actor it has a place for, as a production node's status says it: how its runtime
    /// holds each one, by production's rule (`temper_host::status::placed`), read against how its latest start here
    /// ended (`temper_kernel::start::actor_report`). Like a production node's runtime, it names no earliest timer, and
    /// no actor it has no place for (docs/NOT-WIRED.md).
    #[must_use]
    pub fn held_reports(&self) -> Vec<ActorReport> {
        self.actors()
            .into_iter()
            .filter_map(|actor| self.placed(&actor, None))
            .map(|one| {
                let ended = self.starts.and_then(|starts| starts.ended(&one.actor));
                actor_report(one, ended)
            })
            .collect()
    }
    /// What this life of this node's starts have said of its configuration (S-CLUSTER-02).
    #[must_use]
    pub fn start_reports(&self) -> Vec<StartReport> {
        self.reports.to_vec()
    }
    /// This life's program runs off its handlers and hears each commit this node confirms from now on, as a production
    /// node's program does once its start has ended (`temperd_runtime::node::Node::run_off_handlers`).
    #[must_use]
    pub const fn hears_its_commits(&self) -> bool {
        self.hears_its_commits
    }
}

/// What a node waits for on its own clock: each is due at a time on that clock, as a production node's thread waits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum WaitKind {
    /// Its core's next wakeup, which runs its timers.
    Timer,
    /// Its own ask's end, heard within `ASK_HEARD_WITHIN_MS`.
    Ask,
    /// Its program's sleep during its start.
    Program,
    /// A request its listener holds until its node is ready, given up at its deadline.
    Held,
    /// A request of its to the store, which has not yet taken the time every request to a slow store takes
    /// (`Sim::slow_store_requests`).
    Store,
    /// A step of the outside world on the wire, waiting its turns of the scheduler: due a turn from now
    /// (`WIRE_TURN_MS`), as a wire's bytes take no time a fault does not give them. It is the node's whose turns poll
    /// it, so a paused node's step holds no one's clock; one no node's turns poll is the run's, and names node 0, and
    /// so is one a front polls, but only in the transition of the front's own turn, its next poll's (`wire_waits`).
    Wire,
}

/// How long one turn of the scheduler is on the run's clock while a step of the outside world is on the wire.
pub const WIRE_TURN_MS: u64 = 1;

/// A clock wait that an ordinary move of the run's clock (`Move::Advance`) went past: the wait was due `left_ms` on its
/// node's clock and the move went `by_ms`, so the wait ended late with no fault drawn that makes it late.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PassedWait {
    pub kind: WaitKind,
    pub node: u64,
    pub left_ms: u64,
    pub by_ms: u64,
    /// The run's transition the move was taken at.
    pub transition: usize,
}

/// Every node at one moment.
pub struct World<'a> {
    cluster: &'a dyn Peek,
    nodes: &'a [u64],
    starts: &'a BTreeMap<u64, NodeStarts>,
    programs: &'a BTreeMap<u64, node_work::ProgramOfALife>,
    fired: &'a BTreeMap<FaultKind, u64>,
    fired_in_recovery: u64,
    disks_damaged: &'a BTreeSet<u64>,
    reads_failing: &'a BTreeSet<u64>,
    panics: &'a [HandlerPanic],
    seam: bool,
    outside: Option<&'a outside::Outside>,
    kernel_commit: Option<&'a KernelCommit>,
    vault: Option<&'a VaultAt>,
    root_key: Option<temper_kernel::seal::KeyBytes>,
    vaults: &'a vault::Vaults,
    /// The nodes a written schedule's cut keeps one from opening a connection to the other now, if one does, and when on
    /// the run's clock the cut ends.
    connections_cut: Option<((u64, u64), u64)>,
    grants_heard: &'a [GrantsHeard],
    passed_waits: &'a [PassedWait],
    waits_met: u64,
    intercepted_requests: &'a [Intercepted],
    actor_listings: &'a [ActorListing],
}

/// A request a node's request handler answered itself, with no run of its actor (`temper_host::intercept::intercept`'s `Answered`):
/// by the call its answer went as, which life of which node, and when on that node's monotonic clock and at which
/// transition the request handler decided it. An observer holds what the request handler decides under to that time, as it holds a run's.
#[derive(Clone, Debug)]
pub struct Intercepted {
    pub call_id: u64,
    pub node: u64,
    pub life: u64,
    pub mono_ms: u64,
    pub transition: usize,
}

/// A listing a node's request handler made of an actor's files before it decided a request (`Node::has_files`, which lists no
/// actor its life has seen a file of): which life of which node, of which actor by its runtime name, and at which
/// transition it was asked. An observer counts the bucket trips the node needed to answer a request.
#[derive(Clone, Debug)]
pub struct ActorListing {
    pub node: u64,
    pub life: u64,
    pub actor: String,
    pub transition: usize,
}

/// What came of a node's ask of a control actor's grants, for that life's next turn: the node, the ask, the reply if one
/// came, and when on the node's monotonic clock and at which transition the ask was sent.
type GrantReply = (u64, GrantsAsk, Option<Vec<u8>>, (u64, usize));

/// One answer of an app's control actor to a node's ask of its grants, as that node's following heard it
/// (`NodeGrants::heard`): which life of which node, when on that node's monotonic clock and at which transition, when
/// and at which transition its ask was sent, of which control actor by its runtime name, and the reply, if one came. An
/// observer holds what a node decides under to when it asked (S-POLICY-04's window, decision 178, on the node's own
/// clock, counted from the ask, the lead's ruling on decision 200).
#[derive(Clone, Debug)]
pub struct GrantsHeard {
    pub node: u64,
    pub life: u64,
    pub mono_ms: u64,
    pub transition: usize,
    pub asked: (u64, usize),
    pub control: String,
    pub reply: Option<Vec<u8>>,
}
impl World<'_> {
    /// A front polls its callers' work (`Outside::fronts_polling`): what `poll` begins in the run's outside world is the
    /// front's, and waits the front's turns. The front stops polling when `poll` ends, even one that panics.
    pub fn as_the_front<T>(&self, poll: impl FnOnce() -> T) -> T {
        /// The worlds a front polls in, which it stops polling in once this is dropped.
        struct Polling<'a>(Vec<&'a outside::Outside>);
        impl Drop for Polling<'_> {
            fn drop(&mut self) {
                for world in &self.0 {
                    world.fronts_polling(false);
                }
            }
        }
        let polling = Polling(self.outside_worlds().collect());
        for world in &polling.0 {
            world.fronts_polling(true);
        }
        poll()
    }
    /// The run's outside world and its vault's, as it tells its nodes of each.
    fn outside_worlds(&self) -> impl Iterator<Item = &outside::Outside> {
        [self.outside, self.vault.map(|at| &at.world)].into_iter().flatten()
    }
    /// Each clock wait an ordinary move of the run's clock went past, in the order passed ([`PassedWait`]).
    #[must_use]
    pub const fn passed_waits(&self) -> &[PassedWait] {
        self.passed_waits
    }
    /// How many clock waits, of any kind but a timer, an ordinary move of the run's clock has met not yet due: a run
    /// whose count is 0 held no such wait to its time.
    #[must_use]
    pub const fn waits_met(&self) -> u64 {
        self.waits_met
    }
    /// Each answer of a control actor's grants a node's following heard, in the order heard ([`GrantsHeard`]).
    #[must_use]
    pub const fn grants_heard(&self) -> &[GrantsHeard] {
        self.grants_heard
    }
    /// Each request a node's request handler answered itself, in the order answered ([`Intercepted`]).
    #[must_use]
    pub const fn intercepted_requests(&self) -> &[Intercepted] {
        self.intercepted_requests
    }
    /// Each listing a node's request handler made of an actor's files, in the order asked ([`ActorListing`]).
    #[must_use]
    pub const fn actor_listings(&self) -> &[ActorListing] {
        self.actor_listings
    }
    /// Whether each node keeps a vault, as a node does that its program was told of one (`Options::vault`).
    #[must_use]
    pub const fn keeps_vaults(&self) -> bool {
        self.vault.is_some()
    }
    /// The vault this node keeps for its life now, as its program made it (`temper-serve`'s `vault_of`): none if the run
    /// keeps none or the node is down. A life's vault dies with it, and the next life of its node makes its own. It
    /// draws as serve's does (`temper_host::VaultDraws`), under the run's root key, for its node and the life this
    /// life's program drew, so there is none before that program has begun, as serve makes its vault once it has drawn
    /// its life.
    #[must_use]
    pub fn vault(&self, node: u64) -> Option<NodeVault> {
        let (Some(at), Some(root)) = (self.vault, self.root_key) else {
            return None;
        };
        let life = self.node(node)?.life()?;
        self.vaults.of_a_life((node, self.cluster.boots(node), life), at, root)
    }
    /// Every whole request the outside world's services have read so far, in order, as each service's own log would show
    /// it: where it reached, what it named, and its headers and body. A scenario reads what a destination received, or how
    /// many times one idempotency key came, from these (`Heard::header`). Nothing without an outside world.
    #[must_use]
    pub fn outside_heard(&self) -> Vec<outside::Heard> {
        self.outside.map(outside::Outside::heard).unwrap_or_default()
    }
    /// What [`Self::outside_heard`] holds past its first `from`, for a reader that kept those.
    #[must_use]
    pub fn outside_heard_since(&self, from: usize) -> Vec<outside::Heard> {
        self.outside.map(|world| world.heard_since(from)).unwrap_or_default()
    }
    /// What the operator's object stores in the world the run's vault is told of hold, by each object's target, as
    /// someone with access to a store reads it, taking no step. Nothing without a vault.
    #[must_use]
    pub fn store_objects(&self) -> BTreeMap<String, Vec<u8>> {
        self.vault.map(|at| at.world.objects()).unwrap_or_default()
    }
    /// Every whole request the operator's object stores in the vault's world have read so far, in order, as the store's
    /// own log would show it: a scenario reads from these what a node asked the store for. Nothing without a vault.
    #[must_use]
    pub fn store_heard(&self) -> Vec<outside::Heard> {
        self.vault.map(|at| at.world.heard()).unwrap_or_default()
    }
    /// The cluster's name each node was told its key table is under, and the root key each was configured with, if the
    /// run tells its nodes of a vault: the operator's configuration, which a restore of the store reads it by.
    #[must_use]
    pub fn vault_configured(&self) -> Option<(&str, temper_kernel::seal::KeyBytes)> {
        Some((self.vault?.cluster.as_str(), self.root_key?))
    }
    /// A drawn `DiskReadsFail` has this node's disk fail its reads now, and its end is not taken yet: the run's own record
    /// of that fault, as `disk_damaged` is of a changed disk.
    #[must_use]
    pub fn reads_failing(&self, node: u64) -> bool {
        self.reads_failing.contains(&node)
    }
    /// Each panic of a production handler or start hook so far, in order: the runtime catches it at its poll and fails
    /// that run alone (`temperd_execution::run::CatchPanic`), and the node goes on, as a production node's operator sees
    /// in its log.
    #[must_use]
    pub fn handler_panics(&self) -> &[HandlerPanic] {
        self.panics
    }
    /// This node's last copy of this actor is gone for good: the node holds none open and has no claim of it under way, and
    /// its next claim cannot reuse what it let go, by production's own rule (`Storage::reuses`, `Cluster::gone_for_good`),
    /// so that claim restores from the bucket over it and no read of it there is to come (hub for Rita, 28 November 2026,
    /// widening the 23 November rulings to the rule they were cases of): a copy its node dropped as bad, one its node's
    /// process ended under, stopped, crashed or lost with its disk, and one another claim has fenced off since. A copy the
    /// node let go that its next claim would reuse is not gone for good.
    #[must_use]
    pub fn let_go_for_good(&self, node: u64, actor: &str) -> bool {
        self.cluster.gone_for_good(node, actor)
    }
    /// Every node of the run, up or not.
    #[must_use]
    pub fn node_ids(&self) -> &[u64] {
        self.nodes
    }
    /// A fault has changed this node's own disk where it lay, since it was last lost with its disk.
    #[must_use]
    pub fn disk_damaged(&self, node: u64) -> bool {
        self.disks_damaged.contains(&node)
    }
    /// The nodes up now. Under the seam, a process that has stopped is not up, and those that can serve
    /// come first.
    #[must_use]
    pub fn nodes(&self) -> Vec<NodeView<'_>> {
        let mut up: Vec<u64> = self.nodes.iter().copied().filter(|n| self.cluster.booted(*n)).collect();
        if self.seam {
            up.retain(|n| self.cluster.up(*n));
            up.sort_by_key(|n| !self.cluster.can_serve(*n));
        }
        up.into_iter().filter_map(|id| self.node(id)).collect()
    }
    /// This node's view while it has a process, as `nodes` gives each node up: `None` for a node with none, which has no
    /// clock, request handler or program to read.
    fn node(&self, id: u64) -> Option<NodeView<'_>> {
        self.cluster.booted(id).then(|| NodeView {
            cluster: self.cluster,
            id,
            starts: self.starts.get(&id),
            reports: self
                .programs
                .get(&id)
                .and_then(|program| program.reports.as_deref())
                .unwrap_or_default(),
            hears_its_commits: self
                .programs
                .get(&id)
                .is_some_and(node_work::ProgramOfALife::runs_off_handlers),
            kernel_commit: self.kernel_commit,
            life: self
                .programs
                .get(&id)
                .filter(|program| program.boots == self.cluster.boots(id))
                .and_then(|program| program.life),
        })
    }
    /// The epoch the bucket's owner record names, which a claim moves.
    #[must_use]
    pub fn owner_epoch(&self, actor: &str) -> Option<u64> {
        self.cluster.owner_epoch(actor)
    }
    /// What the bucket's owner record of this actor says, as anyone who reads the bucket can see it: the node it names
    /// as holder, if any, and the epoch a claim has moved it to.
    #[must_use]
    pub fn owner(&self, actor: &str) -> Option<(Option<u64>, u64)> {
        let epoch = self.cluster.owner_epoch(actor)?;
        Some((self.cluster.owner_node(actor), epoch))
    }
    /// Simulated time since the run began.
    #[must_use]
    pub fn elapsed_ms(&self) -> u64 {
        self.cluster.elapsed_ms()
    }
    /// The time on a clock with no skew, which a timer's deadline and its entry's minute are read on.
    #[must_use]
    pub fn wall_ms(&self) -> u64 {
        self.cluster.wall_ms()
    }
    /// How many transitions the harness has taken, this one included.
    #[must_use]
    pub fn transition(&self) -> usize {
        self.cluster.transitions()
    }
    /// The nodes a written schedule's cut keeps one from opening a connection to the other now, `(from, to)`, if one
    /// does (`Sim::cut_connections`), as an observer of the network sees those opens go unanswered, and when on the run's
    /// clock that cut ends.
    #[must_use]
    pub const fn connections_cut(&self) -> Option<((u64, u64), u64)> {
        self.connections_cut
    }
    /// Disk work of this kind that this node could run now.
    #[must_use]
    pub fn job_waiting(&self, node: u64, kind: JobKind) -> Option<u64> {
        self.cluster.job_waiting(node, kind)
    }
    /// How the app under this name's start stands, as its control actor does (S-CLUSTER-03).
    #[must_use]
    pub fn app_status(&self, app: &str) -> AppStatus {
        let control = format!("{app}{CONTROL_ACTOR}");
        let nodes = self.nodes();
        app_status_of(nodes.iter().map(|node| {
            let ended = node
                .starts
                .and_then(|starts| starts.ended_under(&runtime_name(&control)));
            (node.start_status(&control), ended)
        }))
    }
    /// How many timer entries have heard the store's 409, which a `Step::ContendEntries` makes them.
    #[must_use]
    pub fn entries_contended(&self) -> u64 {
        self.cluster.entries_contended()
    }
    /// What a restore of this actor would hold now, as temperd's own replay rebuilds it from the bucket as it stands, an
    /// independent reader, as [`Sim::rebuilt_rows`] reads it: what a judge reads of what the bucket holds at this step, not
    /// anything a node or a caller can see. A read mid-run may move SQLite's random generator, as the audit's own reads do,
    /// so a judge reads it only when it must.
    ///
    /// # Errors
    /// What the replay says of files it can't rebuild or an image it can't read.
    pub fn rebuilt_rows(&self, actor: &str) -> Rows {
        self.cluster.rebuilt_rows(actor)
    }
    /// What the simulator's timers audit holds a restore of this actor would return, as it last rebuilt it from a file
    /// of the actor put while the run ran; `None` while no such file was put, so it has judged none of its timers.
    #[must_use]
    pub fn restorable_timers(&self, actor: &str) -> Option<&TimerImage> {
        self.cluster.restorable_timers(actor)
    }
    /// How many times the timers audit's restorable state of any actor has changed in the run, each on a file put while
    /// it ran: none means the audit has judged no restored timer.
    #[must_use]
    pub fn restorable_changes(&self) -> u64 {
        self.cluster.restorable_changes()
    }
    /// The change files the bucket holds for this actor, in key order.
    #[must_use]
    pub fn stored_files(&self, actor: &str) -> Vec<StoredFile> {
        let keys = self.cluster.stored_keys(actor);
        keys.iter()
            .filter_map(|key| parse_file_key(key))
            .map(|file| StoredFile {
                epoch: file.epoch,
                txid: file.txid,
                snapshot: file.snapshot,
            })
            .collect()
    }
}

/// One change file in the bucket, by what its name says.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct StoredFile {
    pub epoch: u64,
    pub txid: u64,
    pub snapshot: bool,
}

/// What a scenario brings to a run. An `Err` from a check ends the run as a failure.
pub trait Scenario {
    /// The next request of the seed's workload, if it has one now.
    fn next_request(&mut self, _rng: &mut Schedule) -> Option<Request> {
        None
    }
    /// Hears each event as it happens, with the world as of that transition.
    fn heard(&mut self, _event: &Event, _world: &World<'_>) -> Result<(), String> {
        Ok(())
    }
    /// The invariant hook: runs on every transition, inside each node.
    fn in_node(&mut self, _node: &NodeView<'_>) -> Result<(), String> {
        Ok(())
    }
    /// Runs on every transition, for rules that span nodes.
    fn across_nodes(&mut self, _world: &World<'_>) -> Result<(), String> {
        Ok(())
    }
    /// The run has what it came for.
    fn done(&self, _world: &World<'_>) -> bool {
        false
    }
    /// The profile of limits the run's nodes run under (`temper_ir::limits::Caps`), as each is handed it when it boots:
    /// production's, unless the scenario runs under the small-cap profile, whose sizes and counts a short run crosses.
    fn caps(&self) -> Caps {
        Caps::Production
    }
    /// The first request of an install the workload starts now, if it wants one. The seed says when
    /// this is asked. This is the seam for the install unit: nothing here knows what an install is.
    fn begin_install(&mut self, _rng: &mut Schedule) -> Option<Request> {
        None
    }
    /// An install this scenario began has not ended, so faults landing now land during an install.
    fn installing(&self, _world: &World<'_>) -> bool {
        false
    }
}

/// What lets an ask enter a node while the run's faults are held (decision 207): the mark of a request of the install
/// path, which a run's setup makes for each request of that path and nothing else may (the fault-free guard holds its
/// making to the storm's `install`). It is neither cloned nor copied, so one is the one request's; `Sim::call` and
/// `Sim::send` refuse any ask while the faults are held but inside `Sim::with_held_pass`.
#[derive(Debug)]
pub struct HeldPass(());

impl HeldPass {
    /// The mark of one request of the install path.
    #[must_use]
    pub const fn of_the_install_path() -> Self {
        Self(())
    }
}

/// A run that broke a rule, with what replays it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    pub seed: u64,
    pub transition: usize,
    pub message: String,
    pub trace: String,
}

/// FNV-1a over everything a run did, fed through `fmt` so nothing is kept.
#[derive(Debug)]
struct Trace(u64);
impl Write for Trace {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        for byte in text.bytes() {
            self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
        Ok(())
    }
}
impl Trace {
    fn absorb(&mut self, value: &impl Debug) {
        // Formatting into this cannot fail.
        let _ = writeln!(self, "{value:?}");
    }
}

/// The node a step that moves work along happens on, if it happens on one.
#[must_use]
pub const fn node_of(step: &Step) -> Option<u64> {
    match step {
        Step::Apply(id) | Step::Deliver(id) => Some(id.process().node),
        Step::Poll(n, _)
        | Step::Wake(n, _)
        | Step::Work(n, _)
        | Step::Report(n, _)
        | Step::NetOpen(n, _)
        | Step::NetBreak(n, _) => Some(*n),
        _ => None,
    }
}

/// The most steps a node's executor takes between a turn and its work.
const MOST_STEPS_BETWEEN_A_TURN: usize = 16;

/// One life of a node's turns at its apps' pointers: the life, the turns as a node's program takes them, and when on its
/// monotonic clock the next may begin.
#[derive(Debug)]
struct PointersOfALife {
    boots: u64,
    turns: PointerTurns,
    next_turn_ms: u64,
    /// A turn has begun and not yet ended: its work, or the ask it waits on, is still to do.
    turn_open: bool,
    looking: std::cell::RefCell<LookOut>,
    /// The store's trips the reads of the turn begun last made, each read waiting behind the requests its node had out
    /// (`OnThisNode::of_store`), and until when on the node's monotonic clock its work waits for them, as serve's one
    /// thread that keeps the turns waits on each read in turn.
    trips: std::cell::Cell<u64>,
    reading_until_ms: u64,
    /// The reads of the store its turns asked and its one reader has not begun (serve's `pointer-read` thread, which
    /// makes them in order); those it has made, each handed back at when it ended on the node's monotonic clock; and
    /// until when that reader is busy.
    reads_asked: VecDeque<StoreRead>,
    reads_out: VecDeque<(u64, StoreReadAnswer)>,
    reader_busy_ms: u64,
}

/// The look at every actor a life's turns asked, as a production node keeps it (`temperd_runtime::node`): the number
/// the last was asked under, and the one out, with when it was asked on the node's monotonic clock and what the
/// execution held then, the earliest a production execution can take it. A turn never waits for it: it is answered on a
/// later turn than the one that asked it.
#[derive(Debug, Default)]
struct LookOut {
    issued: u64,
    out: Option<(u64, BTreeMap<String, View>)>,
}

impl PointersOfALife {
    /// A life's first turn begins as soon as it can, as a node's program starts its driver when its node starts.
    fn of(boots: u64, now_ms: u64) -> Self {
        Self {
            boots,
            turns: PointerTurns::default(),
            next_turn_ms: now_ms,
            turn_open: false,
            looking: std::cell::RefCell::default(),
            trips: std::cell::Cell::new(0),
            reading_until_ms: 0,
            reads_asked: VecDeque::new(),
            reads_out: VecDeque::new(),
            reader_busy_ms: 0,
        }
    }
}

/// What a node's turn at its apps' pointers reads of the simulated node and its bucket, its only part of the facts: the
/// node's clock, what its execution holds, and the bucket's answer to a read (`temperd_execution::facts::NodeReads`). The
/// rules over those are temperd's own, through `temper_host::pointers::FactsOf`, as a production node's are. A read here
/// takes no step and can't fail (E-L22 is that step).
struct OnThisNode<'a, A: SimActor> {
    cluster: &'a Cluster<A>,
    node: u64,
    /// The node's wall clock as it is made (`Sim::wall_on`), which no step moves while its facts are read.
    now_ms: u64,
    /// The look its life's turns have out, for a turn's facts; none for reads outside a turn, which ask no look.
    looking: Option<&'a std::cell::RefCell<LookOut>>,
    /// Where a turn's reads of the store count the trips they wait on, for the turn's work to wait them out; none for
    /// reads outside a turn.
    trips: Option<&'a std::cell::Cell<u64>>,
}

impl<A: SimActor> NodeReads for OnThisNode<'_, A> {
    /// The node's own wall clock, skewed as its machine's is, as serve's turn reads `Node::now_ms`.
    fn now_ms(&self) -> u64 {
        self.now_ms
    }
    fn view_of(&self, actor: &str) -> Option<View> {
        self.cluster
            .engine(self.node)
            .and_then(|engine| engine.execution().view(actor))
    }
    fn views(&self) -> Option<BTreeMap<String, View>> {
        let Some(engine) = self.cluster.engine(self.node) else {
            return Some(BTreeMap::new());
        };
        let execution = engine.execution();
        let views = execution
            .actors()
            .filter_map(|actor| Some((actor.to_owned(), execution.view(actor)?)));
        Some(views.collect())
    }
    fn views_answered(&self, issued_after: u64) -> Looked {
        let Some(looking) = self.looking else {
            return Looked {
                issued: issued_after.saturating_add(1),
                views: self.views(),
            };
        };
        let mono_ms = self.cluster.mono_ms(self.node);
        let mut looking = looking.borrow_mut();
        if looking.issued > issued_after
            && let Some(asked_ms) = looking.out.as_ref().map(|out| out.0)
        {
            let views = if mono_ms > asked_ms {
                looking.out.take().map(|(_, views)| views)
            } else {
                None
            };
            return Looked {
                issued: looking.issued,
                views,
            };
        }
        looking.issued = looking.issued.max(issued_after).saturating_add(1);
        looking.out = self.views().map(|views| (mono_ms, views));
        Looked {
            issued: looking.issued,
            views: None,
        }
    }
    /// The bucket's answer now. A read waits behind every request its node has out, as a production node's goes on the
    /// core's one queue behind its loads (`temperd_runtime::node::Node::of_store`, `Msg::OfStore`): its own trip and one
    /// for each of those, which a turn's work waits out (`Sim::slow_store_requests` prices them).
    fn of_store(&self, operation: Operation) -> Option<Response> {
        if let Some(trips) = self.trips {
            let out = self
                .cluster
                .operations()
                .filter(|(id, _, done)| !done && id.process().node == self.node);
            trips.set(trips.get().saturating_add(1).saturating_add(out.count() as u64));
        }
        self.cluster.read_now(&operation)
    }
    fn life(&self) -> Option<Process> {
        self.cluster.engine(self.node).map(|engine| engine.node().process())
    }
}

/// How long `Node::ask` in production has the core go on with an ask, its goes again included: the budget it sends with,
/// `temperd_messaging::retry::ASK_WITHIN_MS`, public by v2's patch (decision 188), so a run holds its nodes' asks to the
/// node's number and keeps no copy of it (DST-FINDINGS 151). A constant of temper-sim's that is that one, not a
/// re-export, so what a scenario names is temper-sim's, as the determinism linter lets a scenario reach.
pub const ASK_WITHIN_MS: u64 = temperd_messaging::retry::ASK_WITHIN_MS;
/// How long past that an ask's caller waits to hear so: `temperd_messaging::retry::HEAR_ITS_END_MS`, as above.
pub const ASK_HEAR_ITS_END_MS: u64 = temperd_messaging::retry::HEAR_ITS_END_MS;
/// How long an ask a node makes, its own or a request's at its request handler, waits for its end before its asker hears that a
/// handler may have run, as `Node::ask` in production waits on its channel, and every node of a run (S-WORK-07).
pub const ASK_HEARD_WITHIN_MS: u64 = ASK_WITHIN_MS.saturating_add(ASK_HEAR_ITS_END_MS);

/// Whether an asker that asked at `asked_at_ms` has waited out its time by `now_ms`, both on its own monotonic clock, as
/// `Node::ask`'s wait on its channel runs out.
const fn waited_out(asked_at_ms: u64, now_ms: u64) -> bool {
    now_ms.saturating_sub(asked_at_ms) >= ASK_HEARD_WITHIN_MS
}

/// What a run says when an ask a node made through `Node::ask` has had no end for as long as its asker waits.
const WAITED_OUT: &str = "no end was heard within the ask's limit, so a handler may have run";

/// An ask a node made through `Node::ask`, its own or a request's at its request handler, out now, as its asker keeps it: on which
/// node and which life of it, and when it asked on that node's monotonic clock.
#[derive(Clone, Copy, Debug)]
struct AskOut {
    node: u64,
    life: u64,
    asked_at_ms: u64,
}

/// A workload's whole request a node's listener holds until that node is ready: the node and the life of it the request
/// came to, the request, and its hold.
#[derive(Debug)]
struct HeldRequest {
    node: u64,
    life: u64,
    /// The client ID it took as it was drawn, which its send or what its caller hears goes by: a run's IDs are taken in
    /// the order its requests are, so none an actor has since sent under can come to one later (the harness refuses an
    /// ID used twice, and the report's actors send under their requests' numbers).
    call: u64,
    request: Request,
    held: ingress::HeldAtItsNode,
}

/// One run of one seed.
#[derive(Debug)]
pub struct Sim<M: MakesMachine> {
    cluster: Peeked<Opaque<Hosted<M>>>,
    seed: u64,
    options: Options,
    /// Each kind of choice has a stream of its own, so more of one moves no draw of another.
    class: Schedule,
    pick: Schedule,
    work: Schedule,
    fault: Schedule,
    /// A roll's moves and installs have a stream of their own, so a run with neither is the run it was.
    changes: Schedule,
    /// One seed's faults are this many times as likely.
    fault_rate: u32,
    /// The profile of limits its nodes run under, as its scenario says (`Scenario::caps`).
    caps: Caps,
    /// What the bucket has been asked, in a run that counts it.
    bucket_work: BTreeMap<String, BucketWork>,
    trace: Trace,
    transitions: usize,
    next_call: u64,
    /// How many listings of an actor's files the nodes' request handlers have made, a caller's and a node's own start's.
    ingress_asks: u64,
    /// The listings a node made for itself, its start's, which are no caller's request handler ask whatever came of them.
    own_listings: BTreeSet<IoId>,
    /// What each node has seen a file of, by production's rule (`WithFiles`, which `Node::has_files` keeps), in the
    /// life of the process that saw it: its actor listings and its program's add to it, and each asks it before
    /// listing.
    seen_files: BTreeMap<u64, (Process, WithFiles)>,
    /// A scenario has said the next ask of the bucket a request handler makes is dropped on its way.
    drop_next_ingress_ask: bool,
    /// How many of the request handlers' asks of the bucket were dropped on their way, or had their answer lost.
    ingress_asks_lost: u64,
    /// Each caller's message still out, by its call number.
    calls: BTreeMap<u64, Request>,
    /// What each message Execution knows by a name holds, by the process that named it and the actor it is
    /// for, since a caller's call number and a message's id can be the same number.
    bodies: BTreeMap<(u64, String, u64), Vec<u8>>,
    /// The body of each outcome that waits behind a check, by the process and its ticket.
    tickets: BTreeMap<(u64, u64), Vec<u8>>,
    /// What each read of an epoch record found when it reached the bucket.
    /// `Event::Released`'s `found_own` is read from this, and only `check_trace` fills it, so the assertion
    /// library's `a_reply_comes_only_from_a_current_holder` rests on the trace check's recording: with
    /// `check_trace` switched off whole, that property breaks on every release.
    epoch_reads: BTreeMap<ReadId, Option<EpochRecord>>,
    /// How often each kind did harm, as far as `landed_seen` of the harness's records say.
    fired: BTreeMap<FaultKind, u64>,
    /// Nodes whose own disk a fault has changed where it lay, since each was last lost with its disk. What such a
    /// database shows says nothing of what a commit left, so the assertion library reads no rows from it, and judges
    /// everything else.
    disks_damaged: BTreeSet<u64>,
    landed_seen: usize,
    /// A node has died, whatever else has happened.
    deaths: u64,
    /// Nodes whose disks lose their syncs now.
    losing_syncs: BTreeSet<u64>,
    /// Where each node's skew has put its wall clock.
    skews: BTreeMap<u64, i64>,
    /// What a fault with a length still has to do, and when on the run's clock.
    later: Vec<(u64, Step)>,
    /// The fault drew this node's clock to creep past this holder's lease, which takes several steps.
    creep_wanted: Option<(u64, u64)>,
    /// The nodes whose runtime has just stopped, each with the life that stopped, and which exit as a production node's
    /// process does on that (`temperd_runtime::node`: `Event::Stopped` ends in `std::process::exit(1)`).
    exiting: BTreeSet<(u64, u64)>,
    /// The node whose exit is being taken now, so that its crash is no fault's harm.
    exiting_now: Option<u64>,
    handlers: u64,
    nodes_that_ran: BTreeSet<u64>,
    /// What S-LOG-06's kit adds: the conditions turned on, and what the seam's node part has said.
    kit: conformance::Kit,
    /// The partition in force, if one is.
    partition: Option<sustained::Partition>,
    /// The nodes a written schedule has cut one from opening a connection to the other, if it has, and when on the run's
    /// clock that cut ends (`Sim::cut_connections`).
    outbound_cut: Option<((u64, u64), u64)>,
    /// The node whose turns at its apps' pointers a written schedule holds, if it does, and when on the run's clock that
    /// hold ends (`Sim::hold_pointer_turns`).
    turns_held: Option<(u64, u64)>,
    /// What each store request a node's turn at its pointers makes costs, drawn from the seed, once a written schedule
    /// has made them slow (`Sim::slow_store_requests`); free until then.
    slow_requests: Option<Schedule>,
    /// What each node's turns at its pointers did, on the run's clock, once a written schedule asked to hear it
    /// (`Sim::log_pointer_turns`): a reader of a red sees where a deploy's time to serve went.
    pointer_log: Option<Vec<String>>,
    /// How many reads the nodes' pointer readers have made since requests were slow.
    reader_reads: u64,
    /// The uploads a written schedule keeps on their way: each process's puts whose keys start and end so
    /// (`Sim::hold_uploads`).
    uploads_held: Vec<(Process, String, String)>,
    /// How many more ordinary moves come before the next draw for a fault.
    moves_before_a_draw: usize,
    /// The kinds of partition this run has not had since it last had them all.
    cut_shapes_left: Vec<CutShape>,
    /// Connections a partition stalled, across it now that it has healed.
    pinging_again: BTreeSet<(u64, u64)>,
    /// Full disks, and when each gets its room back.
    full: BTreeMap<u64, u64>,
    /// The nodes whose request handlers' listings the bucket fails, and until when on the run's clock (`FaultKind::ListingsFail`).
    listings_failing: BTreeMap<u64, u64>,
    /// How many answers the run has seen a destination give late (`FaultKind::DestinationsSlow`).
    late_answers_seen: usize,
    /// Full disks whose node has booted on them.
    booted_full: BTreeSet<u64>,
    /// Disks that got their room back and have not filled since.
    freed: BTreeSet<u64>,
    /// Uploads damaged on their way, as they now are.
    damaged: BTreeMap<IoId, (String, Vec<u8>)>,
    /// Nodes that lost their disks and have not booted since.
    blank: BTreeSet<u64>,
    /// Nodes that lost their disks and will not come back.
    gone: BTreeSet<u64>,
    roll: Option<roll::Roll>,
    next_version: u64,
    installing: bool,
    during: BTreeMap<(Window, FaultKind), u64>,
    sustained: Sustained,
    watch: Watch,
    lookout: watch::Lookout,
    /// The call and body an install has asked for and not yet sent.
    pending_install: Option<(u64, Vec<u8>)>,
    /// When each stalled node stalled, while its lease has not been seen to run out.
    stalled_since: BTreeMap<u64, u64>,
    /// Nodes a fault drawn in a wait has stalled, not run again since: a wait runs them again once their stall has
    /// lasted a lease, as the schedule's own moves resume a stalled node in time. A node a script stalls stays so.
    stalled_by_a_wait: BTreeSet<u64>,
    /// Actors another node is to load now, because their stalled holder's lease has run out.
    to_load: Vec<String>,
    /// How long each node that woke from a stall goes before its own timers get a look.
    woke_late: BTreeMap<u64, usize>,
    /// Each node whose timer ran at the last step, and when on the run's clock. An ordinary move of the clock waits for a
    /// timer that is due and has not run since anything else happened, as a healthy node's thread wakes when its timer
    /// is due; any other step may make a timer due again, so it forgets them all.
    timer_ran_at: BTreeMap<u64, u64>,
    /// What scenarios hear at the end of this transition.
    news: Vec<Event>,
    /// What every node was started with, which its request handler reads too.
    bundles: Arc<Given>,
    /// Each node's work for its apps' pointers, for the life of it that this boot count names.
    pointers: BTreeMap<u64, PointersOfALife>,
    /// What a node has asked by call, and on which node.
    node_calls: BTreeMap<u64, (u64, u64)>,
    /// What came of those asks, for that node's next turn.
    node_replies: Vec<(u64, u64, Option<Vec<u8>>)>,
    /// Every ask a node makes through `Node::ask`, by call: its outside work's, its pointers',
    /// its start's, its grants' and a request's at its request handler, until its asker hears how it ended or its node's life ends.
    asks_out: BTreeMap<u64, AskOut>,
    /// The actor each ask out was sent to, by call, as the runtime names it.
    asked_of: BTreeMap<u64, String>,
    /// What each request at a node's front led to.
    led_to: led_to::Counts,
    /// A fault held the handler this ask waits on past its asker's limit, so its asker is to wait it out.
    ask_to_wait_out: Option<u64>,
    /// An asker is waiting out its limit, with time passing a tick at a time.
    waiting_out_an_ask: bool,
    /// Asks whose handler a fault held past their asker's limit, not yet heard to end.
    asks_held: BTreeSet<u64>,
    /// Nodes a script's own step took down or drained and that have not booted since. A script's crash of one again is
    /// the script's mistake, which the harness refuses ("node not booted"), as it does a crash of a node not in the run
    /// or never booted; a crash of a node of the run that was up and went down by anything else is nothing.
    scripted_down: BTreeSet<u64>,
    /// Asks out from a node when a drawn AskAnswerLost broke its connection and lost answers on their way to it. Each
    /// lands as AskAnswerLost only once its asker has heard nothing by its limit, as a held one does, so a lost answer
    /// that was no ask's, or an ask heard after all, is no landing.
    asks_broken: BTreeSet<u64>,
    /// Handlers holding their threads by a fault, by node, that node's life and the work: until when on the run's clock
    /// their thread stays held. Until then the scheduler offers no `Step::Unblock` for them.
    held_handlers: BTreeMap<(u64, u64, u64), u64>,
    /// The step a fault drew whose landing the run must see for itself, since the harness keeps no harm for it, and
    /// the kind that drew it.
    seen_fault: Option<(Step, FaultKind)>,
    /// A link broken specifically for `FaultKind::MessageLost`, so one of its now-broken in-flight frames is dropped on
    /// the next turn before ordinary `NetCarry` drains it (obeying `Net::lose`'s broken-connection rule).
    lose_after_break: Option<(u64, u64)>,
    /// Re-entrancy guard preventing recursive `door_has_files` listings inside nested `scheduled_step` calls.
    listing_intercept: bool,
    /// What the harness keeps no harm for, as this run saw each land: the kind, whether its node was in its own
    /// recovery, and the step of the harness's trace it landed at.
    seen_landed: Vec<(FaultKind, bool, usize)>,
    /// The harness's count of contended timer entries, as this run last read them.
    contended_seen: u64,
    /// The node whose timer entries a drawn fault set to meet contention last, if one has: a 409 a script set is no landing.
    contended_node: Option<u64>,
    /// How many of the entries that drawn fault set to meet contention have not met it yet: once none, a 409 is no landing.
    contended_left: u64,
    /// The step of the harness's trace at which each asker whose handler a fault held heard nothing by its limit.
    unheard_by_their_limit: Vec<usize>,
    /// Nodes whose disks fail their reads now because a DiskReadsFail drew it, until its end is taken.
    reads_failing: BTreeSet<u64>,
    /// For each node DiskReadsFail could fail now, the handler whose next poll its reads fail for.
    read_fail_polls: BTreeMap<u64, u64>,
    /// The node and handler a drawn DiskReadsFail fails the reads of, for that handler's next poll.
    read_fail_wanted: Option<(u64, u64)>,
    /// The harness's harm records, by place in its list, that a drawn DiskReadsFail did: a read failure a script set
    /// counts as DiskError, as it always has.
    read_failures_drawn: BTreeSet<usize>,
    /// For each handler AskAnswerLost could hold now, by node and work, the ask that waits on it.
    block_calls: BTreeMap<(u64, u64), u64>,
    /// A slow store or network began, which lasts the run.
    slow: BTreeSet<FaultKind>,
    slow_frames_seen: u64,
    /// A node's turn is under way, and what it asks must not start another.
    in_node_turn: bool,
    /// What a script holds for the moment a node's turn would move a row and has not: the node, the actor and the body.
    when_a_row_moves: Vec<(u64, String, Vec<u8>)>,
    /// What a node's executor does while its turn's work waits, a stream of its own so a run with no turn is the run it was.
    between_a_turn: Schedule,
    /// What every node serves, each by the name of an actor of its app, for each life that follows some of their grants.
    /// The one app a run may host has no tenant's log to have made it and so no owner, and nothing to follow.
    served: Vec<(String, HeldBundle)>,
    /// What each life of each node follows of its apps' grants, the following a production node's program runs
    /// (`temper_host::grants::NodeGrants`). A boot starts its node's over.
    grants: BTreeMap<u64, NodeGrants>,
    /// The one copy of that following each life's shell holds, as serve's `Shell` holds one for the node's life: what it
    /// asks before each request and at its request handler keeps its own time to ask across every request of that life.
    shells_grants: BTreeMap<u64, Arc<NodeGrants>>,
    /// The asks of a control actor out now, by call: the node, its life, the ask, and when on the node's monotonic clock
    /// and at which transition it was sent.
    grant_calls: BTreeMap<u64, (u64, u64, GrantsAsk, (u64, usize))>,
    /// What came of those asks, for that life's next turn, each with when it was sent.
    grant_replies: Vec<GrantReply>,
    /// The asks of a control actor a node's request handler made for a request it is taking, by call: the node, its life, the
    /// control actor, and when on the node's monotonic clock and at which transition it was sent. The request handler adopts what
    /// comes of each itself, as serve's does (`temper_host::intercept::adopt_grants`).
    ingress_grant_asks: BTreeMap<u64, (u64, u64, String, (u64, usize))>,
    /// What came of those asks, by call, for the request handler that waits on it.
    ingress_grant_replies: BTreeMap<u64, Option<Vec<u8>>>,
    /// Each answer of those asks a node's following heard, in the order heard, for an observer (`World::grants_heard`).
    grants_heard: Vec<GrantsHeard>,
    /// Each clock wait an ordinary Advance went past ([`PassedWait`]).
    passed_waits: Vec<PassedWait>,
    /// How many clock waits but timers an ordinary Advance met not yet due ([`World::waits_met`]).
    waits_met: u64,
    /// Each request a node's request handler answered itself, with no run of its actor, for an observer (`World::intercepted_requests`).
    intercepted_requests: Vec<Intercepted>,
    /// Each listing a node's request handler made of an actor's files, for an observer (`World::actor_listings`).
    actor_listings: Vec<ActorListing>,
    /// The commits each node has heard are confirmed since its grants' following last looked, by actor: one of a control
    /// actor it follows is asked of again (`temper_host::grants::NodeGrants::on_commit`), as serve's `hear_grants` asks.
    grants_commits: Vec<(u64, String)>,
    /// What each life of each node has found in the run's store as it ran, which its outside work finds an app's work by
    /// (`temper_host::modules::FoundBundles`, DST findings 184). A boot starts its node's over.
    found: BTreeMap<u64, FoundBundles>,
    /// How the run's store reads what admission wrote of each bundle's modules, as a scenario names it
    /// ([`Sim::reading_modules_in`]).
    modules_store: Option<ModulesStore>,
    /// What each life of each node keeps of how its actors' starts ended. A boot starts its node's over.
    starts: BTreeMap<u64, NodeStarts>,
    /// Each node's program as it starts, as `temper-serve` runs it (`temper_host::program`), for the life of it named.
    programs: BTreeMap<u64, node_work::ProgramOfALife>,
    /// Each listing of an actor's files a node's program asked for, out now, by its id at the bucket: the node, its life,
    /// the program's ticket and the actor.
    program_listings: BTreeMap<IoId, (u64, u64, u64, String)>,
    /// Each ask a node's program made, out now, by call: the node, its life, and the program's ticket.
    program_calls: BTreeMap<u64, (u64, u64, u64)>,
    /// The operator's configuration each node's latest life booted on, which its program begins with.
    booted_on: BTreeMap<u64, OperatorConfig>,
    /// Each workload request a node's listener holds until that node is ready (`temper_io::listen::held_for_its_node`).
    held_requests: Vec<HeldRequest>,
    /// The node a scenario's own caller is held at now, and until when on its clock, so that time moves to then.
    caller_held: Option<(u64, u64)>,
    /// A front's turn is under way (`Sim::a_fronts_turn`), so the steps its callers' work has on the wire are a wait.
    in_a_fronts_turn: bool,
    /// A node's program's turn is going, so what it does brings no other.
    in_start_turn: bool,
    /// The assertion library (C-10): every property judges every transition, whatever the scenario.
    assertions: assertions::Library<assertions::Simulator>,
    runs: Runs,
    /// The trace check (C-11): every step of the run goes through it, whatever the scenario.
    protocol: Protocol,
    recording: Recording,
    plant_fired: bool,
    log: Vec<String>,
    /// Every node's outside work, if this run gives it any (`Options::outside`).
    outside_work: node_work::NodesWork,
    /// The vault each node keeps for its life now, if this run tells its nodes of one (`Options::vault`).
    vaults: vault::Vaults,
    /// Each app of the run with outside work on a node, by its key prefix, and the integrations it declares: as a node's program
    /// starts it, every app it is started with, since each node feeds its app's index (S-READ-04).
    outside_apps: Vec<OutsideApp>,
    /// The names this cluster's API answers under, each a host alone, as each node's operator gave them.
    api_hosts: Vec<String>,
    /// The kernel commit each node says it runs, as `temper_host::status::kernel_commit` reads the options' at the start.
    kernel_commit: Option<KernelCommit>,
    /// The commits each node has heard are confirmed and has yet to tell its work of.
    confirmed_heard: Vec<(u64, String, u64)>,
    /// What each node's outside work has said for whoever runs the node, by node, in the order it said it: what serve
    /// writes to its log.
    node_said: Vec<(u64, String)>,
    /// The actor each ask a request handler handed on in a request's trace asked, by its node and its span: what serve's log never
    /// names, for a scenario to tell one actor's wake from another's that starts at the same time.
    asks_told: BTreeMap<(u64, String), String>,
    /// Each call a request handler handed on in a request's trace, until it ends: its node, its actor's name as the node's runtime
    /// has it, what it asked, its step and when its request handler took it (`call_in`).
    asks_in_a_trace: BTreeMap<u64, (u64, String, Vec<u8>, ToldStep, u64)>,
    /// How the latest wake of each actor each node held went, by node, as serve's node keeps them (`Woken`).
    woken: BTreeMap<u64, Woken>,
    /// The actors each node has heard its start of ended well under an epoch, and has yet to tell its work of.
    taken_up_heard: Vec<(u64, String, u64)>,
    taking_outside_turns: bool,
    /// The kinds the run was started with, which a last look's [`Self::quiet`] does not clear from its coverage.
    kinds_on: Vec<FaultKind>,
    /// The seed's faults while a run started with them held has not begun them ([`Self::start_with_faults_held`]).
    held_faults: Option<Vec<FaultKind>>,
    /// What each node's engine was configured with as the run began, which a restart under a file table keeps but for
    /// the actors loaded at once ([`Self::restart_holding_open_files`]).
    engine: Option<ExecTuning>,
    /// How many asks under the install path's mark are entering a node now (`with_held_pass`).
    passes_open: usize,
    /// A request of the workload's own the scheduler drew while the faults were held, refused at its step.
    held_refused: Option<(String, usize)>,
    /// What of its steps this run keeps for replay ([`keep_steps`]), read once as it starts.
    kept: KeptSteps,
    /// The lines kept so far, handed to [`take_step_lines`] as the run ends.
    step_lines: Vec<String>,
    /// The fault the seed drew last, until its step is taken, so the kept fault list can name it.
    drawn_now: Option<Step>,
    /// A fault of a kind the run was asked for that the scheduler drew and did not let through, and whether a node was
    /// recovering then: the simulator's own check that its faults stay on (C-09) ends the run at that step.
    switched_off: Option<(FaultKind, bool)>,
}

/// What a run keeps of its steps, for replaying it and finding where two runs of one seed part. Only the scenarios
/// binary's replay modes ask for any; a run keeping nothing does nothing more, and no run's trace changes by it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeptSteps {
    Nothing,
    /// The run's trace hash before every `TRACE_DIGEST_EVERY`th transition, and at its end: `at <transition> <hash>`.
    Digests,
    /// Each fault the seed drew, as its step is taken: `fault <transition> <step>`.
    Faults,
    /// Each step from transition `from` up to `to`, with the trace hash before it: `step <transition> <hash> <step>`.
    Steps {
        from: usize,
        to: usize,
    },
}

static KEPT_STEPS: Mutex<KeptSteps> = Mutex::new(KeptSteps::Nothing);
static STEP_LINES: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// How many runs have kept their steps since the lines were last taken: a scenario may run several simulations, as
/// one under each of two seeds, and each one's lines come under a line that names it, `run <n> seed <seed>`.
static RUNS_KEPT: AtomicUsize = AtomicUsize::new(0);

/// From now on each run keeps this of its steps, for [`take_step_lines`].
pub fn keep_steps(kept: KeptSteps) {
    *KEPT_STEPS.lock().unwrap_or_else(PoisonError::into_inner) = kept;
}

/// The kept lines of the runs that have ended since this was last called, in the order they ended, each run's under a
/// line `run <n> seed <seed>` (the first run is 1). The binary says them; a run reaches nothing outside itself.
pub fn take_step_lines() -> Vec<String> {
    RUNS_KEPT.store(0, Ordering::Relaxed);
    std::mem::take(&mut *STEP_LINES.lock().unwrap_or_else(PoisonError::into_inner))
}

/// Whether each run keeps its fault coverage when it ends. Only the scenarios binary's `--coverage` sets it, so no trace
/// and no output of any other run changes.
static KEEP_COVERAGE: AtomicBool = AtomicBool::new(false);
/// The coverage of each run that has ended since the binary last took them, in the order they ended.
static COVERAGE: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// From now on each run keeps [`Sim::fault_coverage`] as it ends, for [`take_fault_coverage`].
pub fn keep_fault_coverage() {
    KEEP_COVERAGE.store(true, Ordering::Relaxed);
}

/// The coverage lines of the runs that have ended since this was last called. The binary says them; a run reaches
/// nothing outside itself.
pub fn take_fault_coverage() -> Vec<String> {
    std::mem::take(&mut *COVERAGE.lock().unwrap_or_else(PoisonError::into_inner))
}

impl<M: MakesMachine> Drop for Sim<M> {
    fn drop(&mut self) {
        if self.kept == KeptSteps::Digests {
            self.step_lines
                .push(format!("at {} {}", self.transitions, self.trace_hash()));
        }
        if self.kept != KeptSteps::Nothing {
            let run = RUNS_KEPT.fetch_add(1, Ordering::Relaxed).saturating_add(1);
            let mut lines = STEP_LINES.lock().unwrap_or_else(PoisonError::into_inner);
            lines.push(format!("run {run} seed {}", self.seed));
            lines.append(&mut self.step_lines);
        }
        if KEEP_COVERAGE.load(Ordering::Relaxed) {
            let line = self.fault_coverage();
            COVERAGE.lock().unwrap_or_else(PoisonError::into_inner).push(line);
        }
    }
}

/// The ordinary moves, against which a fault's weight counts.
#[derive(Clone, Copy, Debug)]
enum Move {
    Executor,
    Store,
    Net,
    Timer,
    Wake,
    Advance,
    Request,
    Revive,
    Resume,
}
const ORDINARY: [(Move, u32); 9] = [
    (Move::Executor, 4_000),
    (Move::Store, 2_400),
    (Move::Net, 800),
    (Move::Timer, 500),
    (Move::Wake, 300),
    (Move::Advance, 200),
    (Move::Request, 400),
    (Move::Revive, 1_000),
    (Move::Resume, 400),
];

/// What a store operation still on its way asks of the bucket (see [`Sim::pending_store_ops`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoreKind {
    Get,
    Put,
    /// A page of a listing; its key is the prefix listed.
    List,
    Delete,
}

/// A store operation still on its way: which it is, the node that asked and the key it names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingStore {
    pub id: IoId,
    pub node: u64,
    pub kind: StoreKind,
    pub key: String,
    /// The stamp it is signed with, the asking node's wall clock when it sent it: a write's X-Amz-Date.
    pub signed_ms: u64,
}

/// The cluster's store operations not yet answered, as the cluster itself holds them: the one reader of them.
fn open_store_ops<A: SimActor>(cluster: &Cluster<A>) -> impl Iterator<Item = (IoId, &Operation)> {
    cluster
        .operations()
        .filter(|(_, _, answered)| !answered)
        .map(|(id, op, _)| (id, op))
}

impl<M: MakesMachine> Sim<M> {
    /// Boot the nodes and let them take their leases, as [`Self::start`] does, with the seed's faults held: each step
    /// draws none of them until [`Self::begin_faults`], and the kinds it was given stay its coverage. For a run that
    /// installs its apps before any fault, as temperd's own storm starts from ready actors
    /// (vendor/temperd/crates/dst/src/scenarios/mod.rs `storm`; decision 207); what it installs under no faults is no
    /// part of what its faults test, and installs under faults are the written schedules' setups'.
    pub fn start_with_faults_held(seed: u64, options: Options, scenario: &mut impl Scenario) -> Result<Self, Failure> {
        let mut options = options;
        let held = std::mem::take(&mut options.faults);
        // The outside world's own seeded failures are held with them: its far sides answer as scripted until then.
        if let Some(outside) = &options.outside {
            outside.world.end_seeded_faults();
        }
        let mut sim = Self::start(seed, options, scenario)?;
        sim.kinds_on.clone_from(&held);
        sim.held_faults = Some(held);
        Ok(sim)
    }

    /// The held faults begin: from the next step on, the run draws the seed's faults by the rates it was started with,
    /// and its outside world fails by the seed again. An error if the run held none, or has begun them already.
    pub fn begin_faults(&mut self) -> Result<(), String> {
        let held = self
            .held_faults
            .take()
            .ok_or_else(|| "begin_faults: this run holds no faults to begin".to_owned())?;
        self.options.faults = held;
        if let Some(outside) = &self.options.outside {
            outside.world.resume_seeded_faults();
        }
        Ok(())
    }

    /// From now on each node's process may hold at most `files` open at once, as under `ulimit -n`: the simulated disk
    /// refuses an open past it as an OS does, and each node that is up dies and boots again under it, as a node
    /// restarted with a smaller file table does; one that is down boots under it when it comes back. What the I/O seam
    /// says of a node's file table, and nothing of what the node decides.
    pub fn restart_holding_open_files(&mut self, files: u64, scenario: &mut impl Scenario) -> Result<(), Failure> {
        self.take(Step::HoldOpenFiles(Some(files)), scenario)?;
        // A node's program keeps no more actors loaded than its files hold, as `temperd_runtime::node` configures it: the
        // simulated process has no connections or logs, so its whole file table is its actors'.
        if let Some(engine) = self.engine {
            let loaded_limit = temperd_execution::Config::of_a_node_holding(files).loaded_limit;
            self.take(Step::UseEngine(ExecTuning { loaded_limit, ..engine }), scenario)?;
        }
        for node in self.options.nodes.clone() {
            if self.cluster.booted(node) {
                self.take(Step::Crash(node), scenario)?;
                self.take(Step::Boot(node), scenario)?;
            }
        }
        Ok(())
    }

    /// This node dies and boots again, and the first write of its startup check of the store (`probes/{node}/{boot}`)
    /// is told it timed out, as one R2 request can be, while the write stays on its way and may still land: whether a
    /// write of that check was on its way to be told so. A scripted fault, which a written schedule names itself.
    pub fn reboot_with_one_startup_write_timed_out(
        &mut self,
        node: u64,
        scenario: &mut impl Scenario,
    ) -> Result<bool, Failure> {
        self.take(Step::Crash(node), scenario)?;
        self.take(Step::Boot(node), scenario)?;
        let boot = self.cluster.boots(node);
        let key = format!("probes/{node}/");
        let probe = self.cluster.operations().find_map(|(id, op, answered)| {
            let ours = id.process().node == node && id.process().boot == boot && !answered;
            let is_probe = matches!(op, Operation::Put { key: put, .. } if put.starts_with(&key));
            (ours && is_probe).then_some(id)
        });
        let Some(id) = probe else {
            return Ok(false);
        };
        self.take(Step::Timeout(id), scenario)?;
        Ok(true)
    }

    /// How each node's pointers look at each app's older life, as its status says it.
    #[must_use]
    pub fn older_lives_on_each_node(&self) -> Vec<(u64, Vec<(String, OlderLife)>)> {
        let lives = self.pointers.iter();
        lives.map(|(node, life)| (*node, life.turns.older_lives())).collect()
    }

    /// How many requests have taken a slow store's trip since a written schedule made them slow
    /// (`Sim::slow_store_requests`): those the nodes' parts sent and those their pointer readers made.
    #[must_use]
    pub fn slow_store_trips(&self) -> u64 {
        self.cluster.slow_trips().saturating_add(self.reader_reads)
    }

    /// How many actors each node that is up holds loaded now, loading and closing among them, as its engine counts them.
    #[must_use]
    pub fn loaded_on_each_node(&self) -> Vec<(u64, usize)> {
        let nodes = self.options.nodes.iter().copied();
        let engines = nodes.filter_map(|node| Some((node, self.cluster.engine(node)?)));
        engines
            .map(|(node, engine)| (node, engine.execution().loaded_count()))
            .collect()
    }

    /// Whether a node's engine has put an idle actor out to make room for another since the run began (its probe
    /// `ClosedToMakeRoom`): the most it keeps loaded bounded what it held.
    #[must_use]
    pub fn closed_an_idle_actor_to_make_room(&self) -> bool {
        self.cluster
            .coverage
            .contains("execution: idle actor closed to make room")
    }

    /// The most files each node's process held open at once since its file table was last set
    /// ([`Self::restart_holding_open_files`]), as its disk counted them: each store's files and its shared memory.
    #[must_use]
    pub fn most_open_files_on_each_node(&self) -> Vec<(u64, u64)> {
        let nodes = self.options.nodes.iter().copied();
        nodes.map(|node| (node, self.cluster.most_open_files(node))).collect()
    }

    /// How many opens the nodes' disks refused for a full file table since the last time this asked
    /// ([`Self::restart_holding_open_files`]).
    pub fn take_refused_opens(&mut self) -> u64 {
        let nodes = self.options.nodes.clone();
        nodes
            .into_iter()
            .map(|node| self.cluster.take_refused_opens(node))
            .sum()
    }

    /// Whether this run's faults are held: started by [`Self::start_with_faults_held`] and not yet begun by
    /// [`Self::begin_faults`]. What a run may do before its faults begin is read from this, the one place they are held.
    #[must_use]
    pub const fn faults_held(&self) -> bool {
        self.held_faults.is_some()
    }

    /// An ask of the install path, under its mark: while the faults are held, `call` and `send` take an ask only in here.
    pub fn with_held_pass<R>(&mut self, _pass: &HeldPass, ask: impl FnOnce(&mut Self) -> R) -> R {
        self.passes_open = self.passes_open.saturating_add(1);
        let asked = ask(self);
        self.passes_open = self.passes_open.saturating_sub(1);
        asked
    }

    /// Whether the run's faults are held and no ask under the install path's mark is entering a node now: what every way
    /// a request enters a node refuses while it holds (decision 207).
    const fn held_without_a_pass(&self) -> bool {
        self.faults_held() && self.passes_open == 0
    }

    /// Decision 207: while the run's faults are held, an ask enters a node only under the install path's mark, whatever
    /// way the code sent it; any other fails the run, naming it.
    fn refuse_while_held(&self, way: &str, actor: &str, body: &[u8]) -> Result<(), Failure> {
        if self.held_without_a_pass() {
            return Err(self.failure(format!(
                "an ask entered a node before the faults began, by {way}: {actor}, {} bytes, not under the install \
                 path's mark (decision 207)",
                body.len()
            )));
        }
        Ok(())
    }

    /// Boot the nodes, and let them take their leases.
    pub fn start(seed: u64, options: Options, scenario: &mut impl Scenario) -> Result<Self, Failure> {
        // Nothing the simulator runs may read the machine's clock or draw from it: what reads time or draws does it on a
        // node, under its clock and its life's seed.
        temperd_dst::forbid_clocks_and_entropy_outside_a_node();
        let mut sim = Self {
            cluster: Peeked::new(Cluster::of_actor()),
            seed,
            class: Schedule::stream(seed, "class"),
            pick: Schedule::stream(seed, "pick"),
            work: Schedule::stream(seed, "work"),
            fault: Schedule::stream(seed, "fault"),
            changes: Schedule::stream(seed, "change"),
            fault_rate: [1, 2, 4][Schedule::stream(seed, "rate").choose(3)],
            caps: scenario.caps(),
            options,
            trace: Trace(0xcbf2_9ce4_8422_2325),
            transitions: 0,
            next_call: 0,
            ingress_asks: 0,
            own_listings: BTreeSet::new(),
            seen_files: BTreeMap::new(),
            drop_next_ingress_ask: false,
            ingress_asks_lost: 0,
            calls: BTreeMap::new(),
            bodies: BTreeMap::new(),
            tickets: BTreeMap::new(),
            epoch_reads: BTreeMap::new(),
            fired: BTreeMap::new(),
            disks_damaged: BTreeSet::new(),
            landed_seen: 0,
            deaths: 0,
            losing_syncs: BTreeSet::new(),
            skews: BTreeMap::new(),
            later: vec![],
            creep_wanted: None,
            exiting: BTreeSet::new(),
            exiting_now: None,
            handlers: 0,
            nodes_that_ran: BTreeSet::new(),
            kit: conformance::Kit::new(seed),
            partition: None,
            outbound_cut: None,
            turns_held: None,
            slow_requests: None,
            pointer_log: None,
            reader_reads: 0,
            uploads_held: vec![],
            moves_before_a_draw: 0,
            cut_shapes_left: vec![],
            pinging_again: BTreeSet::new(),
            full: BTreeMap::new(),
            listings_failing: BTreeMap::new(),
            late_answers_seen: 0,
            booted_full: BTreeSet::new(),
            freed: BTreeSet::new(),
            damaged: BTreeMap::new(),
            blank: BTreeSet::new(),
            gone: BTreeSet::new(),
            roll: None,
            next_version: 0,
            installing: false,
            during: BTreeMap::new(),
            sustained: Sustained::default(),
            watch: Watch::default(),
            lookout: watch::Lookout::default(),
            pending_install: None,
            stalled_since: BTreeMap::new(),
            stalled_by_a_wait: BTreeSet::new(),
            to_load: vec![],
            woke_late: BTreeMap::new(),
            timer_ran_at: BTreeMap::new(),
            news: vec![],
            starts: BTreeMap::new(),
            programs: BTreeMap::new(),
            program_listings: BTreeMap::new(),
            program_calls: BTreeMap::new(),
            booted_on: BTreeMap::new(),
            held_requests: vec![],
            caller_held: None,
            in_a_fronts_turn: false,
            in_start_turn: false,
            bucket_work: BTreeMap::new(),
            assertions: assertions::Library::ready(assertions::Simulator::default()),
            runs: Runs::default(),
            protocol: Protocol::default(),
            recording: Recording::default(),
            plant_fired: false,
            log: vec![],
            outside_work: node_work::NodesWork::default(),
            vaults: vault::Vaults::default(),
            outside_apps: vec![],
            api_hosts: vec![],
            kernel_commit: None,
            confirmed_heard: vec![],
            node_said: vec![],
            asks_told: BTreeMap::new(),
            asks_in_a_trace: BTreeMap::new(),
            woken: BTreeMap::new(),
            taken_up_heard: vec![],
            taking_outside_turns: false,
            bundles: Arc::new(Given::default()),
            pointers: BTreeMap::new(),
            node_calls: BTreeMap::new(),
            node_replies: vec![],
            asks_out: BTreeMap::new(),
            asked_of: BTreeMap::new(),
            led_to: led_to::Counts::default(),
            ask_to_wait_out: None,
            waiting_out_an_ask: false,
            asks_held: BTreeSet::new(),
            asks_broken: BTreeSet::new(),
            scripted_down: BTreeSet::new(),
            held_handlers: BTreeMap::new(),
            seen_fault: None,
            lose_after_break: None,
            listing_intercept: false,
            seen_landed: vec![],
            contended_seen: 0,
            contended_node: None,
            contended_left: 0,
            unheard_by_their_limit: vec![],
            reads_failing: BTreeSet::new(),
            read_failures_drawn: BTreeSet::new(),
            read_fail_polls: BTreeMap::new(),
            read_fail_wanted: None,
            block_calls: BTreeMap::new(),
            slow: BTreeSet::new(),
            slow_frames_seen: 0,
            in_node_turn: false,
            when_a_row_moves: vec![],
            between_a_turn: Schedule::stream(seed, "between-a-turn-and-its-work"),
            served: vec![],
            grants: BTreeMap::new(),
            shells_grants: BTreeMap::new(),
            grant_calls: BTreeMap::new(),
            grants_commits: vec![],
            grant_replies: vec![],
            ingress_grant_asks: BTreeMap::new(),
            ingress_grant_replies: BTreeMap::new(),
            grants_heard: vec![],
            passed_waits: vec![],
            waits_met: 0,
            intercepted_requests: vec![],
            actor_listings: vec![],
            found: BTreeMap::new(),
            modules_store: None,
            kinds_on: vec![],
            held_faults: None,
            engine: None,
            passes_open: 0,
            held_refused: None,
            kept: *KEPT_STEPS.lock().unwrap_or_else(PoisonError::into_inner),
            step_lines: Vec::new(),
            drawn_now: None,
            switched_off: None,
        };
        for (key, bytes) in &sim.options.preloaded {
            sim.cluster.preload(key, bytes);
        }
        for (step, rows) in recording::preloaded(&sim.cluster) {
            if sim.options.keep_log {
                sim.log.push(protocol_log::line_of(&step));
            }
            sim.protocol
                .take_step(&step)
                .map_err(|illegal| sim.failure(illegal.to_string()))?;
            if let ProtocolStep::Preloaded { actor, .. } = &step {
                sim.assertions
                    .hear_preloaded(actor, &rows)
                    .map_err(|broken| sim.failure(broken))?;
            }
        }
        sim.kinds_on.clone_from(&sim.options.faults);
        sim.cluster.record_outputs();
        sim.cluster.validate_cores_every(sim.options.steps_between_whole_looks);
        // A node presigns each write to expire past its stamp as its operation says (temperd-s3, from
        // `Operation::signed_to_expire_ms`), and the bucket refuses it past that, as R2 and S3 refuse a presigned
        // request past X-Amz-Date plus X-Amz-Expires.
        sim.cluster.refuse_expired_writes();
        // What every node is started with comes with no fault of its own: its program has it before it serves.
        let one_app = sim
            .options
            .bundle
            .clone()
            .map(|bundle| (runtime_name("the-one-app"), bundle));
        let apps: Vec<(String, HeldBundle)> = one_app.into_iter().chain(sim.options.apps.clone()).collect();
        sim.served.clone_from(&sim.options.apps);
        let mut held = NodeBundles::default();
        let mut holds_any = false;
        for (named, bundle) in apps {
            if let Ok(RunningScope::Actor(actor)) = mint_running(&named) {
                held.hold(&actor.app(), bundle);
                holds_any = true;
            }
        }
        for (named, stored, serving) in sim.options.stored_apps.clone() {
            if let Ok(RunningScope::Actor(actor)) = mint_running(&named) {
                held.hold_stored(&actor.app(), &stored, serving);
                holds_any = true;
            }
        }
        for (named, stated) in sim.options.overdue_fires.clone() {
            if let Ok(RunningScope::Actor(actor)) = mint_running(&runtime_name(&named)) {
                held.state_overdue(&actor.app(), stated);
                holds_any = true;
            }
        }
        // What each node finds of an app's modules is what its verdict named, or that app is one no node can serve (C-15).
        let mut modules = ScopedMap::new();
        if !sim.options.modules.is_empty() {
            let host = ModuleHost::new().map_err(|refused| sim.failure(format!("no module engine: {refused:?}")))?;
            for of_app in sim.options.modules.clone() {
                if let Ok(RunningScope::Actor(actor)) = mint_running(&of_app.of) {
                    match AppModules::load(&host, &of_app.app, &of_app.artefacts) {
                        Ok(loaded) => {
                            modules.insert(&actor.app(), loaded);
                        }
                        Err(_) => {
                            let serving = Serving {
                                bundle: String::new(),
                                control_position: 0,
                            };
                            held.hold(&actor.app(), HeldBundle::modules_refused(serving));
                            holds_any = true;
                        }
                    }
                }
            }
        }
        sim.outside_apps = sim.apps_with_outside_work(&modules);
        // A node told of a vault it can't make one from does not serve, as serve's `vault_of` refuses to start it.
        if let Some(at) = &sim.options.vault {
            let made = match sim.options.root_key {
                Some(root) => vault::can_be_made(at, root),
                None => Err("a run with a vault has no root key"),
            };
            made.map_err(|why| sim.failure(why.to_owned()))?;
        }
        // Each name of the cluster's API as serve takes `--api-name`: a host alone, or no node starts.
        for name in &sim.options.api_names {
            let Some(host) = host_alone(name) else {
                return Err(sim.failure(format!(
                    "no node would start: --api-name takes a host's name or address alone, with no scheme, port or path, and {name:?} is not one"
                )));
            };
            sim.api_hosts.push(host);
        }
        // The kernel commit each node says it runs, as serve reads its stamp or its `--kernel-commit`: a malformed one,
        // and no node starts.
        let Ok(commit) = temper_host::status::kernel_commit(sim.options.kernel_commit.as_deref()) else {
            return Err(sim.failure("no node would start: --kernel-commit takes a commit in lower-case hex".to_owned()));
        };
        sim.kernel_commit = commit;
        let mut held = Given::from(held).under_caps(sim.caps);
        if let Some(store) = sim.options.store.clone() {
            held = held.finding_others_in(store);
            holds_any = true;
        }
        let held = Arc::new(held);
        if holds_any {
            sim.cluster.start_nodes_with(Arc::clone(&held));
        }
        sim.bundles = held;
        let lease_ms = [3_000, 10_000, 10_000, 20_000][Schedule::stream(seed, "lease").choose(4)];
        let timing = Timing {
            lease_ms,
            renew_ms: lease_ms / 3,
            request_ms: lease_ms / 5,
            retry_ms: [50, 250, 1_000][Schedule::stream(seed, "retry").choose(3)],
        };
        let tuning = Tuning {
            snapshot_files: 8,
            snapshot_bytes: 1 << 20,
            checkpoint_pages: 16,
            instant_retries: false,
            peers_look_dead: false,
            timing,
            disk_seed: Some(stream_seed(seed, "disk")),
            draw_seed: Some(stream_seed(seed, "draws")),
        };
        let engine = ExecTuning {
            scanner: true,
            scan_ms: Some(WAKE_SCAN_EVERY.value().0),
            seam: sim.options.seam,
            // A production node's machine starts on its first snapshot. S-LOG-06's kit holds the host with a sample one
            // that doesn't, and stages a holder with its first snapshot on its way and a handler's file behind it.
            start_after_snapshot: !sim.options.seam || <M::Machine as ActorMachine>::STARTS_ON_ITS_FIRST_SNAPSHOT,
            waits_for_its_lease: sim.options.waits_for_its_lease,
            // A node tells each commit it confirms to what its program runs off its handlers, seam or none, as a node's
            // program is configured (`temperd_execution::Config::of_a_node`).
            tell_commits: temperd_execution::Config::of_a_node().tell_commits,
            idle_ms: sim.options.idle_ms,
            log_limit_frames: sim.options.log_limit_frames,
            ..ExecTuning::default()
        };
        sim.take(Step::Configure(tuning), scenario)?;
        // A production node's actors are capped at `ACTOR_DATABASE` (W-db-cap), which is storage's own default, so a run
        // under production's profile leaves it there, and its steps and trace as they were.
        if sim.caps != Caps::Production {
            let bytes = ACTOR_DATABASE.under(sim.caps).value().0;
            sim.cluster.cap_actor_databases(bytes);
        }
        sim.engine = Some(engine);
        sim.take(Step::UseEngine(engine), scenario)?;
        let defaults = MessagingTuning::default();
        // A node's messaging carries no body past `ASK_BODY`, as the pinned runtime's carries none past 4 MiB.
        let messaging = MessagingTuning {
            peer_waiting_limit: sim.options.peer_waiting_limit.unwrap_or(defaults.peer_waiting_limit),
            max_message_bytes: usize::try_from(ASK_BODY.under(sim.caps).value().0).unwrap_or(usize::MAX),
            ..defaults
        };
        sim.take(Step::UseRouter(Some(messaging)), scenario)?;
        for node in sim.options.nodes.clone() {
            sim.take(Step::Boot(node), scenario)?;
        }
        sim.drive(scenario, |_| true, |_| false)?;
        Ok(sim)
    }

    /// Each app of the run that has outside work on a node: the run's own app (which a scenario may serve with a machine
    /// and no bundle) and each app a node is started with, as serve's `outside::start` takes them: every app, since each
    /// node feeds its app's index (S-READ-04). An app whose modules no node can load serves
    /// nothing, so it has none. An app with modules declares the integrations its decoded bundle does, as serve reads them from
    /// its verdict, and a stored app those its bytes declare, as serve decodes them, or none if they don't read. Any
    /// other declares the integrations `Options::outside` names, since the run holds no bundle bytes to read them from: that
    /// list stands in for each such app's own (inventory row E-S6). This choice is the simulator's own, made from
    /// `Options` where serve makes it from its `--app` verdicts in `bundles_of`, and is fixed at the start, as serve starts
    /// its outside work once.
    fn apps_with_outside_work(&self, modules: &ScopedMap<AppModules>) -> Vec<OutsideApp> {
        let Some(outside) = &self.options.outside else {
            return vec![];
        };
        let app_of = |named: &str| match mint_running(named) {
            Ok(RunningScope::Actor(actor)) => Some(actor.app()),
            _ => None,
        };
        // Each app by an actor's name, the integrations it declares, and whether a verdict named modules for it.
        let with_modules = self
            .options
            .modules
            .iter()
            .map(|of| (of.of.clone(), of.app.integrations.clone(), true));
        // A stored app declares what its bytes say, as serve decodes them; one whose bytes don't read serves nothing.
        let stored = self.options.stored_apps.iter().filter_map(|(named, stored, _)| {
            let decoded = read_stored(stored, DepthLeft::of(RECURSION)).ok()?;
            Some((named.clone(), decoded.integrations, false))
        });
        let others = std::iter::once(runtime_name("the-one-app"))
            .chain(self.options.apps.iter().map(|(named, _)| named.clone()))
            .map(|named| (named, outside.integrations.clone(), false));
        // The bundle each app is started under, where the run names one: the run's own app's, each app a node is started
        // with, and each stored app's, as serve's `--app` names each it starts with (`AppHeld::bundle`).
        let mut started_under: BTreeMap<String, String> = BTreeMap::new();
        let held = self
            .options
            .bundle
            .iter()
            .map(|held| (runtime_name("the-one-app"), held));
        for (named, held) in held.chain(self.options.apps.iter().map(|(named, held)| (named.clone(), held))) {
            if let Some(app) = app_of(&named) {
                started_under.insert(app.app_key_prefix(), held.serving().bundle.clone());
            }
        }
        for (named, _, serving) in &self.options.stored_apps {
            if let Some(app) = app_of(named) {
                started_under.insert(app.app_key_prefix(), serving.bundle.clone());
            }
        }
        let mut apps: Vec<(ScopeHandle<AppScope>, Vec<Integration>, bool)> = vec![];
        for (named, integrations, named_modules) in with_modules.chain(stored).chain(others) {
            let Some(app) = app_of(&named) else {
                continue;
            };
            if !apps
                .iter()
                .any(|(seen, ..)| seen.app_key_prefix() == app.app_key_prefix())
            {
                apps.push((app, integrations, named_modules));
            }
        }
        apps.into_iter()
            .filter_map(|(app, integrations, named_modules)| {
                let loaded = modules.get(&app);
                // Named modules none loaded: the app serves nothing, and so asks nothing.
                if named_modules && loaded.is_none() {
                    return None;
                }
                let prefix = app.app_key_prefix();
                let bundle = started_under.get(&prefix).cloned();
                Some((prefix, integrations, bundle))
            })
            .collect()
    }

    /// Run the seed's schedule under this scenario, until it is done or its steps are used.
    pub fn run(&mut self, scenario: &mut impl Scenario) -> Result<(), Failure> {
        self.run_for(self.options.steps, scenario)
    }

    /// As [`Self::run`], for this many steps at most.
    pub fn run_for(&mut self, steps: usize, scenario: &mut impl Scenario) -> Result<(), Failure> {
        for _ in 0..steps {
            if scenario.done(&self.world()) {
                return Ok(());
            }
            self.scheduled_step(scenario)?;
        }
        Ok(())
    }

    /// One turn of a front's: the run takes one transition of the seed's schedule, as `run_for(1, ..)` does, and a step
    /// of the outside world the front polls is a clock wait in it, due the front's next turn (`wire_waits`).
    pub fn a_fronts_turn(&mut self, scenario: &mut impl Scenario) -> Result<(), Failure> {
        self.in_a_fronts_turn = true;
        let went = self.run_for(1, scenario);
        self.in_a_fronts_turn = false;
        went
    }

    /// One transition of the seed's schedule, faults included.
    fn scheduled_step(&mut self, scenario: &mut impl Scenario) -> Result<(), Failure> {
        self.take_due_later(scenario)?;
        let step = match self.sustained_step().or_else(|| self.drawn_fault()) {
            Some(step) => step,
            None => self.ordinary_step(scenario),
        };
        if let Step::Send {
            node,
            actor,
            id: call,
            has_caller: true,
            ..
        } = &step
            && !self.listing_intercept
            && !self.faults_held()
            && self.options.faults.contains(&FaultKind::ListingsFail)
            && self.cluster.engine(*node).is_some_and(|engine| {
                !self.seen_files_of(engine.node().process(), actor) && engine.execution().view(actor).is_none()
            })
            && self.calls.contains_key(call)
        {
            let (node, call, actor) = (*node, *call, actor.clone());
            let life = self.cluster.boots(node);
            // Pop pending call tracking while `actor_has_files` pumps nested steps so `AskAnswerLost` never observes an
            // un-sent call in `asks_out`; re-insert only if the listing succeeded on the same node boot and node still admits.
            let saved_call = self.calls.remove(&call);
            let saved_ask = self.asks_out.remove(&call);
            let saved_of = self.asked_of.remove(&call);
            self.listing_intercept = true;
            let listed = self.actor_has_files(node, &actor, scenario);
            self.listing_intercept = false;
            let listed = listed?;
            if listed.is_some() && self.cluster.boots(node) == life && self.admitting().contains(&node) {
                if let Some(req) = saved_call {
                    self.calls.insert(call, req);
                }
                if let Some(ask) = saved_ask {
                    self.asks_out.insert(call, ask);
                }
                if let Some(of) = saved_of {
                    self.asked_of.insert(call, of);
                }
            } else {
                let body = saved_call.map_or_else(Vec::new, |req| req.body);
                let told = SendError::NeverRan(NeverRan::NoConnection);
                let event = Event::NotAnswered {
                    node,
                    call,
                    actor,
                    body,
                    may_have_run: false,
                    error: format!("{told:?}"),
                    told,
                };
                self.trace.absorb(&event);
                scenario.heard(&event, &self.world()).map_err(|msg| self.failure(msg))?;
                self.faults_stayed_on()?;
                return Ok(());
            }
        }
        self.faults_stayed_on()?;
        if let Some((actor, bytes)) = self.held_refused.take() {
            return Err(self.failure(format!(
                "an ask entered a node before the faults began, by the scheduler's draw of the workload: {actor}, {bytes} \
                 bytes, not under the install path's mark (decision 207)"
            )));
        }
        self.take(step, scenario)?;
        if let Some((node, holder)) = self.creep_wanted.take() {
            self.creep(node, holder, scenario)?;
        }
        if let Some((node, work)) = self.read_fail_wanted.take() {
            self.poll_with_reads_failing(node, work, scenario)?;
        }
        if let Some(call) = self.ask_to_wait_out.take() {
            self.wait_out_an_ask(call, scenario)?;
        }
        Ok(())
    }

    /// The handler's next poll runs with its node's disk failing reads, and then the disk reads again. The harness's
    /// harm record of the reads that failed comes with the step that ends it.
    fn poll_with_reads_failing(&mut self, node: u64, work: u64, scenario: &mut impl Scenario) -> Result<(), Failure> {
        if self.executor_steps(node).contains(&Step::Poll(node, work)) {
            self.take(Step::Poll(node, work), scenario)?;
        }
        if self.reads_failing.contains(&node) {
            self.take(Step::FailReads(node, false), scenario)?;
        }
        Ok(())
    }
    /// The handler this node's ask waits on holds its thread past its asker's limit, by a fault at the boundary. Time
    /// passes, a tick at a time with every node's timers running, its work done and a supervisor bringing back what is
    /// down, and the seed's faults drawn on each transition of it as the schedule draws them, until the ask ends: the
    /// asker has waited as long as `ASK_HEARD_WITHIN_MS` says on its own node's clock and hears that a handler may have
    /// run, as `Node::ask` in production does, or its answer came after all. A node that stalls or goes down meanwhile
    /// takes its asker's wait with it. Another ask held meanwhile ends when its own time comes.
    fn wait_out_an_ask(&mut self, call: u64, scenario: &mut impl Scenario) -> Result<(), Failure> {
        let Some(out) = self.asks_out.get(&call).copied() else {
            return Ok(());
        };
        if self.waiting_out_an_ask {
            return Ok(());
        }
        let until = out.asked_at_ms.saturating_add(ASK_HEARD_WITHIN_MS);
        self.waiting_out_an_ask = true;
        let went = self.wait_out_an_answer((call, out.node, until), scenario);
        self.waiting_out_an_ask = false;
        went
    }
    fn wait_out_an_answer(
        &mut self,
        (call, node, until): (u64, u64, u64),
        scenario: &mut impl Scenario,
    ) -> Result<(), Failure> {
        let nodes = self.options.nodes.clone();
        // The wait is bounded by the time it passes, not by ticks taken: a tick ends at the next clock wait, so one can be
        // far shorter than `TICK_MS`. Its node's due timers go first, so it may take up to 3 more ticks once its time has
        // come; a node that went down and came back meanwhile restarts its clock, so the time passed bounds it too.
        let most_ms = ASK_HEARD_WITHIN_MS.saturating_add(TICK_MS.saturating_mul(3));
        let (mut gone_ms, mut past_its_time) = (0_u64, 0_u64);
        while gone_ms < most_ms && past_its_time < 3 {
            if !self.asks_out.contains_key(&call) || !self.up().contains(&node) {
                break;
            }
            past_its_time = past_its_time.saturating_add(u64::from(self.cluster.mono_ms(node) >= until));
            self.take_due_later(scenario)?;
            // A tick ends at the next clock wait (`up_to_the_next_wait`, t-v2-sim-store-waits-stop-the-clock).
            let by = self.up_to_the_next_wait(until.saturating_sub(self.cluster.mono_ms(node)).clamp(1, TICK_MS));
            gone_ms = gone_ms.saturating_add(by);
            self.take(Step::Advance(by), scenario)?;
            self.work_of_a_tick_under_faults(scenario)?;
            for on in &nodes {
                if self.cluster.booted(*on) && !self.cluster.paused(*on) && self.cluster.next_wakeup_ms(*on) == Some(0)
                {
                    self.take(Step::Timer(*on), scenario)?;
                    self.work_of_a_tick_under_faults(scenario)?;
                }
            }
            self.supervise(scenario)?;
        }
        Ok(())
    }
    /// What moves along in a tick while an asker waits out a lost answer: all of it, or while a disk is full as much as a
    /// tick holds, with a fault drawn on each transition as the schedule draws them, faults that last ending in their time.
    fn work_of_a_tick_under_faults(&mut self, scenario: &mut impl Scenario) -> Result<(), Failure> {
        let most = if self.full.is_empty() {
            DRIVE_STEPS
        } else {
            STEPS_IN_A_TICK_ON_A_FULL_DISK
        };
        for _ in 0..most {
            let steps = self.work_steps();
            if steps.is_empty() {
                return Ok(());
            }
            let step = steps[self.pick.choose(steps.len())].clone();
            self.take(step, scenario)?;
            self.a_fault_between(scenario)?;
        }
        Ok(())
    }
    /// A fault, if the seed draws one now, between two steps of a wait: as the schedule draws one between its own moves,
    /// faults that last ending in their time, a creeping clock or a held ask going on as they do there.
    fn a_fault_between(&mut self, scenario: &mut impl Scenario) -> Result<(), Failure> {
        let drawn = self.sustained_step().or_else(|| self.drawn_fault());
        self.faults_stayed_on()?;
        if let Some(fault) = drawn {
            if let Step::Pause(node) = fault {
                self.stalled_by_a_wait.insert(node);
            }
            self.take(fault, scenario)?;
            if let Some((creeping, holder)) = self.creep_wanted.take() {
                self.creep(creeping, holder, scenario)?;
            }
            if let Some((node, work)) = self.read_fail_wanted.take() {
                self.poll_with_reads_failing(node, work, scenario)?;
            }
            if let Some(other) = self.ask_to_wait_out.take() {
                self.wait_out_an_ask(other, scenario)?;
            }
        }
        Ok(())
    }
    /// The same, in a wait a scenario asked for or a supervisor's revive: only while the run's faults are on, so a run with
    /// none, or one whose faults have ended, draws nothing more here and runs as it did.
    fn a_fault_while_waiting(&mut self, scenario: &mut impl Scenario) -> Result<(), Failure> {
        if self.options.faults.is_empty() {
            return Ok(());
        }
        self.a_fault_between(scenario)
    }

    /// What this node's code draws now through the determinism SDK, as anything the node runs draws it: the next value of
    /// its life's own stream. None while the node is down, since nothing runs there. For C-17's check that what a node
    /// draws follows the run's seed, the node and its life, and that each draw goes on from the one before.
    #[must_use]
    pub fn drawn_on(&self, node: u64) -> Option<u64> {
        self.cluster.drawn_on(node)
    }

    /// Runs what a node does outside any handler, such as a call through the request handler, on a node the seed
    /// picks. The task takes turns with the seed's schedule: each time it waits, one transition runs,
    /// faults included. It does not move while its node is stalled, and its node's death takes it, which
    /// this says with `None`.
    pub fn run_task<T>(
        &mut self,
        task: impl Future<Output = T>,
        scenario: &mut impl Scenario,
    ) -> Result<Option<T>, Failure> {
        let mut task = pin!(task);
        let mut turn = Context::from_waker(Waker::noop());
        let mut node = None;
        for _ in 0..DRIVE_STEPS {
            let up = self.up();
            let on = match node {
                Some(on) => on,
                None if up.is_empty() => {
                    self.scheduled_step(scenario)?;
                    continue;
                }
                None => *node.insert(up[self.pick.choose(up.len())]),
            };
            if !self.cluster.booted(on) {
                return Ok(None);
            }
            // What the task reads of time is its node's clock, as anything a node runs reads.
            if !self.cluster.paused(on)
                && let Poll::Ready(ended) = self.cluster.on_its_clock(on, || task.as_mut().poll(&mut turn))
            {
                return Ok(Some(ended));
            }
            self.scheduled_step(scenario)?;
        }
        Err(self.failure(format!("a task was still going after {DRIVE_STEPS} steps")))
    }

    /// Send a message now, from this node, straight to its actor, as a node's shell asks a log past its request handler (serve's
    /// `ask_the_log`, `Node::ask`): nothing is asked of the node's grants first, as serve's shell asks them once for the
    /// whole request (`before_a_request`). For the suite's front, whose request began at its node (`before_a_request`),
    /// the hold here is a second look that passes at once within that life of the node. A node that has stalled takes
    /// it once it runs again, as a stalled process's listener does, and the seed's schedule goes on meanwhile. A node lost for good has no callers left, so they call
    /// from the first node up. Says the call's id, which its end carries (`Event::Answered`'s `call`), so its caller
    /// knows its own end from another caller's of the same bytes.
    pub fn send(&mut self, from: u64, actor: &str, body: &[u8], scenario: &mut impl Scenario) -> Result<u64, Failure> {
        self.refuse_while_held("Sim::send", actor, body)?;
        let up = self.up().first().copied();
        let from = up.filter(|_| self.gone.contains(&from)).unwrap_or(from);
        self.until_it_runs(from, scenario)?;
        if !self.cluster.booted(from) {
            return self.refused(from, actor, body, scenario);
        }
        let held = self.held_at_its_node(from, scenario)?;
        if held != Some(Held::Goes) {
            return self.told_while_held(from, (actor, body), held, scenario);
        }
        self.handed_to_the_actor(from, actor, body, scenario)
    }

    /// What a node's shell does once for each request, before it answers it, as serve's does: the request waits at its
    /// node's listener until that node's program has ended its start (`held_at_its_node`), and then the node asks what
    /// `temper_host::grants::NodeGrants::before_a_request` says (serve's `Shell::answer`, S-POLICY-04): how that ended.
    /// The request came to the node in `life` (its count of processes then, `None` if it had none): a later life of the
    /// node never had its connection, so it is gone.
    pub fn before_a_request(
        &mut self,
        node: u64,
        life: Option<u64>,
        scenario: &mut impl Scenario,
    ) -> Result<Begun, Failure> {
        self.refuse_while_held("Sim::before_a_request", &format!("node {node}'s front"), &[])?;
        self.until_it_runs(node, scenario)?;
        if !self.cluster.booted(node) || Some(self.cluster.boots(node)) != life {
            return Ok(Begun::Gone);
        }
        match self.held_at_its_node(node, scenario)? {
            None => return Ok(Begun::Gone),
            Some(Held::NeverRuns) => return Ok(Begun::NotReady),
            Some(Held::Goes) => {}
        }
        let Some(grants) = self.shells_grants.get(&node).map(Arc::clone) else {
            return Ok(Begun::Goes);
        };
        let io = CallIo::default();
        let asking = intercept::before_a_request(&io, &grants);
        Ok(match self.drive_request(node, asking, &io, scenario)? {
            RequestProgress::Ended(()) => Begun::Goes,
            RequestProgress::HandedOn | RequestProgress::Gone => Begun::Gone,
        })
    }

    /// What a node's shell hands its actor once it has done what it does before a request: the request, sent as the
    /// node's request handler sends it to the actor. A node whose life ended meanwhile has no connection left to answer on. Says
    /// the call's id.
    fn handed_to_the_actor(
        &mut self,
        from: u64,
        actor: &str,
        body: &[u8],
        scenario: &mut impl Scenario,
    ) -> Result<u64, Failure> {
        self.until_it_runs(from, scenario)?;
        if !self.cluster.booted(from) {
            return self.refused(from, actor, body, scenario);
        }
        let request = Request {
            actor: actor.to_owned(),
            body: body.to_vec(),
        };
        let call = self.next_call + 1;
        let step = self.send_step(from, call, request);
        self.take(step, scenario).map(|()| call)
    }

    /// Runs production's request handler (`temper_host::intercept`) on this node for a request it took, as serve's shell does, over this
    /// request's [`CallIo`]: what it waits on is what the run does for it, a listing, an ask of the node's own, or the
    /// request handed on to its actor, the seed's schedule going on between, faults and all. A stalled node runs none of
    /// it until it runs again. Says how the request handler ended, that it handed the request on (whose call the run then makes),
    /// or that the node's life ended first and took the request and its connection with it.
    fn drive_request<T>(
        &mut self,
        node: u64,
        intercept: impl Future<Output = T>,
        io: &CallIo,
        scenario: &mut impl Scenario,
    ) -> Result<RequestProgress<T>, Failure> {
        let life = self.cluster.boots(node);
        let mut intercept = pin!(intercept);
        let mut turn = Context::from_waker(Waker::noop());
        let mut asking: Option<u64> = None;
        for _ in 0..DRIVE_STEPS {
            if !self.cluster.booted(node) || self.cluster.boots(node) != life {
                return Ok(RequestProgress::Gone);
            }
            if self.cluster.paused(node) {
                self.scheduled_step(scenario)?;
                continue;
            }
            if let Some(call) = asking
                && let Some(reply) = self.ingress_grant_replies.remove(&call)
            {
                asking = None;
                if let Some((_, _, control, asked)) = self.ingress_grant_asks.remove(&call) {
                    // The request handler adopts it as it is polled now, at this transition, as a node's following hears any.
                    let (mono_ms, transition) = (self.cluster.mono_ms(node), self.cluster.transitions());
                    self.grants_heard.push(GrantsHeard {
                        node,
                        life,
                        mono_ms,
                        transition,
                        asked,
                        control,
                        reply: reply.clone(),
                    });
                }
                io.replied(reply);
            }
            if asking.is_some() {
                self.scheduled_step(scenario)?;
                continue;
            }
            let Some(wall_ms) = self.wall_on(node) else {
                return Ok(RequestProgress::Gone);
            };
            io.now((wall_ms, self.cluster.mono_ms(node)), self.cluster.board_rows(node));
            if let Poll::Ready(ended) = self.cluster.on_its_clock(node, || intercept.as_mut().poll(&mut turn)) {
                return Ok(RequestProgress::Ended(ended));
            }
            match io.wants() {
                Some(Wants::HandOn) => return Ok(RequestProgress::HandedOn),
                Some(Wants::Listing(actor)) => {
                    let listed = self.actor_has_files(node, &actor, scenario)?;
                    io.listed(listed);
                }
                Some(Wants::Ask(control, body)) => {
                    self.next_call += 1;
                    let call = self.next_call;
                    let step = self.node_ask(node, call, (control.clone(), body));
                    let sent = (self.cluster.mono_ms(node), self.cluster.transitions());
                    self.ingress_grant_asks.insert(call, (node, life, control, sent));
                    asking = Some(call);
                    self.take(step, scenario)?;
                }
                // It waits on the node's clock alone.
                None => self.scheduled_step(scenario)?,
            }
        }
        Err(self.failure(format!(
            "node {node}'s intercept was still going after {DRIVE_STEPS} steps"
        )))
    }

    /// A caller of a stalled node waits for it to run again, as its connection waits on a stalled listener, while the
    /// seed's schedule goes on, faults and all: a caller's request ends no stall early. A stall that outlasts the steps
    /// any drive takes has wedged the run.
    fn until_it_runs(&mut self, node: u64, scenario: &mut impl Scenario) -> Result<(), Failure> {
        for _ in 0..DRIVE_STEPS {
            if !self.cluster.paused(node) {
                return Ok(());
            }
            self.scheduled_step(scenario)?;
        }
        Err(self.failure(format!("node {node} was still stalled after {DRIVE_STEPS} steps")))
    }

    /// A caller's whole request waits at its node's listener until that node's program has ended its start, by the rule
    /// a node's listener holds each request by (`temper_io::listen::held_for_its_node`, S-CLUSTER-03, DST-FINDINGS 169),
    /// on its node's clock, while the seed's schedule goes on, faults and all, as for a caller of a stalled node: how the
    /// hold ended, or `None` if the node's life ended first and took the connection with it. A stalled node's listener
    /// looks at nothing. A hold that outlasts the steps any drive takes has wedged the run.
    fn held_at_its_node(&mut self, node: u64, scenario: &mut impl Scenario) -> Result<Option<Held>, Failure> {
        let life = self.cluster.boots(node);
        let ready = self.ready_of(node);
        let mut held = ingress::HeldAtItsNode::from(self.cluster.mono_ms(node), ready);
        for _ in 0..DRIVE_STEPS {
            if !self.cluster.booted(node) || self.cluster.boots(node) != life {
                self.caller_held = None;
                return Ok(None);
            }
            if !self.cluster.paused(node)
                && let Some(ended) = held.look(self.cluster.mono_ms(node))
            {
                self.caller_held = None;
                return Ok(Some(ended));
            }
            self.caller_held = Some((node, held.until_ms()));
            self.scheduled_step(scenario)?;
        }
        self.caller_held = None;
        Err(self.failure(format!(
            "a caller of node {node} was still held after {DRIVE_STEPS} steps"
        )))
    }
    /// What a caller whose request its node's listener held, and did not hand on, hears: what a caller of a node that
    /// died hears, if its node's life ended (`None`), or that it never ran, as a production listener's caller hears
    /// `temper_api::http::not_ready` at its deadline, and may ask again. Says the call's id.
    fn told_while_held(
        &mut self,
        node: u64,
        (actor, body): (&str, &[u8]),
        held: Option<Held>,
        scenario: &mut impl Scenario,
    ) -> Result<u64, Failure> {
        self.next_call += 1;
        let call = self.next_call;
        self.told_while_held_as(call, node, (actor, body), held, scenario)
            .map(|()| call)
    }
    /// The same, for a request that took its client ID as it was drawn.
    fn told_while_held_as(
        &mut self,
        call: u64,
        node: u64,
        (actor, body): (&str, &[u8]),
        held: Option<Held>,
        scenario: &mut impl Scenario,
    ) -> Result<(), Failure> {
        let (told, may_have_run) = match held {
            None => (SendError::Unknown("the caller's node died".to_owned()), true),
            Some(_) => (SendError::NeverRan(NeverRan::BudgetUsed), false),
        };
        let event = Event::NotAnswered {
            node,
            call,
            actor: actor.to_owned(),
            body: body.to_vec(),
            may_have_run,
            error: format!("{told:?}"),
            told,
        };
        self.trace.absorb(&event);
        let said = scenario.heard(&event, &self.world());
        said.map_err(|message| self.failure(message))
    }

    /// A caller of a node that is down hears what a connection refused says. Nothing ran. Says the call's id.
    fn refused(&mut self, from: u64, actor: &str, body: &[u8], scenario: &mut impl Scenario) -> Result<u64, Failure> {
        self.next_call += 1;
        let call = self.next_call;
        let told = SendError::NeverRan(NeverRan::NoConnection);
        let event = Event::NotAnswered {
            node: from,
            call,
            actor: actor.to_owned(),
            body: body.to_vec(),
            may_have_run: false,
            error: format!("{told:?}"),
            told,
        };
        self.trace.absorb(&event);
        let said = scenario.heard(&event, &self.world());
        said.map_err(|message| self.failure(message)).map(|()| call)
    }

    /// A caller's request as a node's request handler takes it, through production's request handler, the one serve's shell runs
    /// (`temper_host::intercept::handle_request`, S-CLUSTER-02, S-POLICY-04), over this request's I/O (`drive_request`).
    /// Only the bucket is the simulator's, so whatever the seed does to a request it does to a listing. As production's
    /// `Node::has_files`, it lists no actor this life of the node has seen a file of (`actor_has_files`). A caller of a
    /// node that is down hears what a connection refused says; one whose node died while its request handler was at work hears
    /// that its node died, as any caller whose connection went with its node.
    ///
    /// The node asked takes the call, unless it is lost for good and a node is up: then the first node up takes it, as
    /// a caller whose node's machine is gone asks another, and what the caller hears is that node's request handler's. Says the
    /// call's id, which its end carries (`Event::Answered`'s `call`), so its caller knows its own end from another
    /// caller's of the same bytes. For the suite's front, whose requests began at the node (`before_a_request`), the hold
    /// here is a second look that passes at once within that life of the node.
    pub fn call(&mut self, from: u64, actor: &str, body: &[u8], scenario: &mut impl Scenario) -> Result<u64, Failure> {
        self.refuse_while_held("Sim::call", actor, body)?;
        self.call_in(from, (actor, body), None, scenario)
    }

    /// [`Self::call`], of an ask a request's shell made in that request's trace (`request`), as serve's shell asks its
    /// request handler: each span the request handler tells is what the node said, and the ask's own is told once its call ends, as serve's
    /// request handler tells it once `Node::ask` returns, with the wake of its actor it waited on (S-OBSERVE-04).
    pub fn call_in(
        &mut self,
        from: u64,
        (actor, body): (&str, &[u8]),
        request: Option<&ToldStep>,
        scenario: &mut impl Scenario,
    ) -> Result<u64, Failure> {
        self.refuse_while_held("Sim::call_in", actor, body)?;
        let up = self.up().first().copied();
        let lost = self.gone.contains(&from) || self.options.stay_dead.contains(&from);
        let from = up.filter(|_| lost).unwrap_or(from);
        self.until_it_runs(from, scenario)?;
        if self.cluster.booted(from) {
            let held = self.held_at_its_node(from, scenario)?;
            if held != Some(Held::Goes) {
                return self.told_while_held(from, (actor, body), held, scenario);
            }
        } else {
            return self.refused(from, actor, body, scenario);
        }
        // The request handler is the node's, so what it decides under is what that life of the node was started with.
        let (given, grants) = (
            self.cluster.given_of(from),
            self.shells_grants.get(&from).map(Arc::clone).unwrap_or_default(),
        );
        let (io, name) = (CallIo::default(), runtime_name(actor));
        let process = self.cluster.engine(from).map(|engine| engine.node().process());
        io.knows_files_of_it(process.is_some_and(|process| self.seen_files_of(process, &name)));
        let running = (name.as_str(), mint_running(&name));
        let intercept = handle_request::<M, _>(&io, (given.as_ref(), &*grants), running, (body, request));
        let through = self.drive_request(from, intercept, &io, scenario)?;
        let (told, took_ms) = io.told();
        self.node_said.extend(told.into_iter().map(|line| (from, line)));
        let told = match through {
            RequestProgress::HandedOn => {
                let call = self.handed_to_the_actor(from, actor, body, scenario)?;
                if let (Some(request), Some(from_ms)) = (request, took_ms) {
                    let step = request.asking((&name, body), from_ms);
                    self.asks_in_a_trace
                        .insert(call, (from, name, body.to_vec(), step, from_ms));
                }
                return Ok(call);
            }
            RequestProgress::Gone => return self.told_while_held(from, (actor, body), None, scenario),
            RequestProgress::Ended(AskEnded::Replied(reply)) => {
                let (life, transition) = (self.cluster.boots(from), self.cluster.transitions());
                self.intercepted_requests.push(Intercepted {
                    call_id: self.next_call.saturating_add(1),
                    node: from,
                    life,
                    mono_ms: io.mono_ms(),
                    transition,
                });
                Ok(reply)
            }
            RequestProgress::Ended(AskEnded::NeverRan) => Err(SendError::NeverRan(NeverRan::NoConnection)),
            RequestProgress::Ended(AskEnded::HandlerFailed) => Err(SendError::Handler(io.said())),
            RequestProgress::Ended(AskEnded::MayHaveRun) => Err(SendError::Unknown(io.said())),
        };
        self.next_call += 1;
        let (call, actor, body) = (self.next_call, actor.to_owned(), body.to_vec());
        let event = match told {
            Ok(reply) => Event::Answered {
                node: from,
                call,
                actor,
                body,
                reply,
            },
            Err(told) => Event::NotAnswered {
                node: from,
                call,
                actor,
                body,
                may_have_run: false,
                error: format!("{told:?}"),
                told,
            },
        };
        // No holder ran, so this is no reply of one for the assertion library to judge: only its caller hears it.
        self.trace.absorb(&event);
        let said = scenario.heard(&event, &self.world());
        said.map_err(|message| self.failure(message))?;
        Ok(call)
    }

    /// What this node's request handler finds of this actor's files, by `Node::has_files`'s rule: files, with no listing, if this
    /// life of the node has seen a file of it (`WithFiles`), and else what a listing finds, which that life keeps.
    fn actor_has_files(
        &mut self,
        node: u64,
        actor: &str,
        scenario: &mut impl Scenario,
    ) -> Result<Option<bool>, Failure> {
        // A stalled node asks nothing until it runs again, as any code on it.
        for _ in 0..DRIVE_STEPS {
            if !self.cluster.paused(node) {
                break;
            }
            self.scheduled_step(scenario)?;
        }
        let Some(process) = self.cluster.engine(node).map(|engine| engine.node().process()) else {
            return Ok(None);
        };
        if self.seen_files_of(process, actor) {
            return Ok(Some(true));
        }
        let listed = self.actor_listings(process, actor, scenario)?;
        if let Some(any) = listed {
            self.listed_on(process, actor, any);
        }
        Ok(listed)
    }

    /// This life of a node has seen a file of this actor, by its actor listing or its program's.
    fn seen_files_of(&self, process: Process, actor: &str) -> bool {
        self.seen_files
            .get(&process.node)
            .is_some_and(|(life, seen)| *life == process && seen.seen(actor))
    }

    /// A listing this life of a node made of this actor ended, finding a file of it or none, which that life keeps, if
    /// its process still runs: a node's memory goes with its process.
    fn listed_on(&mut self, process: Process, actor: &str, any: bool) {
        let running = self.cluster.engine(process.node).map(|engine| engine.node().process());
        if running != Some(process) {
            return;
        }
        let kept = self
            .seen_files
            .entry(process.node)
            .or_insert_with(|| (process, WithFiles::default()));
        if kept.0 != process {
            *kept = (process, WithFiles::default());
        }
        kept.1.listed(actor, any);
    }

    /// What this node's request handler finds of this actor's files, each page a request of the bucket while the seed's schedule
    /// goes on: `None` if the listing failed, or if the process that asked is gone before it ended.
    fn actor_listings(
        &mut self,
        process: Process,
        actor: &str,
        scenario: &mut impl Scenario,
    ) -> Result<Option<bool>, Failure> {
        let node = process.node;
        self.ingress_asks += 1;
        let sequence = self.ingress_asks;
        let actor = actor.to_owned();
        self.actor_listings.push(ActorListing {
            node,
            life: self.cluster.boots(node),
            actor: actor.clone(),
            transition: self.cluster.transitions(),
        });
        self.take(Step::ListFiles { node, sequence, actor }, scenario)?;
        let id = IoId::Listing(RequestId { process, sequence });
        let mut drop_one = std::mem::take(&mut self.drop_next_ingress_ask);
        let mut dropped_by_a_fault = false;
        for _ in 0..DRIVE_STEPS {
            if let Some(has_files) = self.cluster.listing_ended(id) {
                if has_files.is_none() && dropped_by_a_fault {
                    self.land_seen(FaultKind::ListingsFail, node);
                }
                return Ok(has_files);
            }
            let engine = self.cluster.engine(node);
            if !engine.is_some_and(|engine| engine.node().process() == process) {
                return Ok(None);
            }
            // A scenario that says each listing fails drops each ask of it, the request handler's asks again too, and one that says
            // the next ask is dropped drops this listing's first. A request behind a cut from the bucket goes nowhere,
            // so it is dropped once the cut lets it go, unless the bucket has answered it by then. A stalled node hears
            // nothing of its requests until it runs again, a drop included, as the harness's own steps hold, so its ask
            // is dropped once it does, and until then the bucket never gets it (`held_for_its_drop`). A seed's window of
            // failed listings on this node drops each ask the same way, while it lasts.
            let drop = Step::Drop(id);
            let failing = self.listings_failing_on(node);
            if (self.options.listings_fail || drop_one || failing)
                && !self.cluster.paused(node)
                && self.cluster.unanswered(id)
                && !self.crosses(&drop)
            {
                drop_one = false;
                dropped_by_a_fault |= failing && !self.options.listings_fail;
                self.take(drop, scenario)?;
                continue;
            }
            self.scheduled_step(scenario)?;
        }
        Err(self.failure(format!("a listing was still out after {DRIVE_STEPS} steps")))
    }

    /// What this life of a node's program puts on its own board outside any handler, as serve's shell puts a status
    /// wait's mark (`temper_host::pointers::wanted_by_a_wait`), for the node's next turn at its pointers to read as it
    /// reads a handler's rows. A life that has ended has no board to put it on. `caller` is the wait's caller at its
    /// node's front, which what the node does for the mark is counted to (`Sim::led_to`).
    pub fn put_on_the_board(&mut self, (node, life): (u64, u64), (key, value): (&[u8], &[u8]), caller: u64) {
        if !self.cluster.booted(node) || self.cluster.boots(node) != life {
            return;
        }
        self.trace.absorb(&("put on the board", node, key, value));
        self.led_to.marked((node, life), key, caller);
        self.cluster.board_put(node, key, value);
    }

    /// The bucket's copy of this actor's files rots where it sits, so no restore of it can read them, and its owner
    /// record stays. Says how many files did.
    /// This request reaches this node when a turn of it has decided to move a row and has not, as a production node's can.
    pub fn when_a_row_moves(&mut self, node: u64, actor: &str, body: &[u8]) {
        self.when_a_row_moves.push((node, actor.to_owned(), body.to_vec()));
    }
    pub fn rot_stored_files(&mut self, actor: &str) -> usize {
        let rotted = self.cluster.rot_stored_files(&runtime_name(actor));
        self.trace.absorb(&("rot_stored_files", actor, rotted));
        rotted
    }

    /// Until when this node's disk stays full, as the run timed its fill, if it is full: a script that frees a disk
    /// waits for this, as the watcher holds a full disk to its time.
    #[must_use]
    pub fn disk_full_until(&self, node: u64) -> Option<u64> {
        self.full.get(&node).copied()
    }

    /// What the operator's configuration names from now on, for the nodes that boot after this.
    pub fn configure_operator(&mut self, operator: OperatorConfig) {
        self.options.operator = operator;
    }

    /// What each node's program finds in its store from now on for the app this actor is of, as bytes, and what that app
    /// runs under, as `Options::stored_apps` names from a run's start: what each life of a node that boots after this
    /// holds of it, read as stored IR is, so it may not read at all (S-TENANT-05). Only a run whose nodes find bundles in
    /// a store (`Options::store`) makes each life's holdings as it boots, so any other refuses it.
    pub fn stored_from_now(&mut self, actor: &str, stored: &[u8], serving: Serving) -> Result<(), String> {
        if self.options.store.is_none() {
            return Err(
                "a run whose nodes find no bundle in a store starts each life with what the run began with".to_owned(),
            );
        }
        self.options
            .stored_apps
            .push((runtime_name(actor), stored.to_vec(), serving));
        Ok(())
    }

    /// From now on each actor listing is dropped on its way to the bucket, or none is by this.
    pub const fn fail_listings(&mut self, fail: bool) {
        self.options.listings_fail = fail;
    }

    /// A scenario has said each actor listing is dropped.
    #[must_use]
    pub const fn listings_fail(&self) -> bool {
        self.options.listings_fail
    }

    /// The next ask of the bucket a request handler makes is dropped on its way, as one request a fault drew would be, and no other.
    pub const fn drop_next_ingress_ask(&mut self) {
        self.drop_next_ingress_ask = true;
    }

    /// How many of the request handlers' asks of the bucket were dropped on their way, or had their answer lost, by a fault drawn or
    /// a scenario's word.
    #[must_use]
    pub const fn ingress_asks_lost(&self) -> u64 {
        self.ingress_asks_lost
    }

    /// How many times a node has gone down in this run, by a crash, a power loss or its loss for good.
    #[must_use]
    pub const fn deaths(&self) -> u64 {
        self.deaths
    }

    /// Take one step exactly as written, a bare actor's name in it as the runtime holds that actor. A crash of a node of
    /// the run that has booted and is down already, and not by this script's own step, is nothing: a fault took it down
    /// first, and there is no process left to kill, as a down node's send is a connection refused (`Self::send`).
    pub fn apply(&mut self, step: Step, scenario: &mut impl Scenario) -> Result<(), Failure> {
        let step = match step {
            Step::DeliverTimer { actor, timer, again } => Step::DeliverTimer {
                actor: runtime_name(&actor),
                timer,
                again,
            },
            step => step,
        };
        if let Step::Crash(node) = step
            && self.options.nodes.contains(&node)
            && self.cluster.boots(node) > 0
            && !self.cluster.booted(node)
            && !self.scripted_down.contains(&node)
        {
            return Ok(());
        }
        let downs = match step {
            Step::Crash(node) | Step::PowerLoss(node, _) | Step::LoseNode(node) | Step::Shutdown(node) => Some(node),
            _ => None,
        };
        self.take(step, scenario)?;
        if let Some(node) = downs.filter(|node| !self.cluster.booted(*node)) {
            self.scripted_down.insert(node);
        }
        Ok(())
    }

    /// Take seeded steps that move work along, with no time passing, as far as `allowed` lets them, or until `until`
    /// holds, and while the run's faults are on the seed's faults drawn between them as a wait draws them (C-09: faults
    /// stay on through what a scenario drives). A fault drawn may go for any node: what `allowed` holds back is work, not
    /// what can happen to it. Returns whether `until` holds.
    pub fn drive(
        &mut self,
        scenario: &mut impl Scenario,
        allowed: impl Fn(&Step) -> bool,
        until: impl Fn(&World<'_>) -> bool,
    ) -> Result<bool, Failure> {
        self.drive_drawing(scenario, allowed, until, true)
    }
    /// [`Self::drive`], drawing the seed's faults between its steps or not. Only a fault's own mechanics drives with
    /// none, as a creeping clock does, so that no fault is drawn inside the one being carried out.
    fn drive_drawing(
        &mut self,
        scenario: &mut impl Scenario,
        allowed: impl Fn(&Step) -> bool,
        until: impl Fn(&World<'_>) -> bool,
        draws: bool,
    ) -> Result<bool, Failure> {
        for _ in 0..DRIVE_STEPS {
            if until(&self.world()) {
                return Ok(true);
            }
            let mut steps = self.work_steps();
            steps.retain(&allowed);
            if steps.is_empty() {
                return Ok(until(&self.world()));
            }
            let step = steps[self.pick.choose(steps.len())].clone();
            self.take(step, scenario)?;
            if draws {
                self.a_fault_while_waiting(scenario)?;
            }
        }
        Err(self.failure(format!("a drive was still going after {DRIVE_STEPS} steps")))
    }

    /// Time passes in small moves, with the timers of these nodes running and their work done, and while the run's faults
    /// are on the seed's faults drawn between its steps as the schedule draws them (C-09: faults stay on through a wait and
    /// a recovery). Only [`Self::quiet`] and [`Self::faults_end`] end them.
    pub fn pass(&mut self, ms: u64, nodes: &[u64], scenario: &mut impl Scenario) -> Result<(), Failure> {
        self.pass_where(ms, |_| true, nodes, scenario)
    }

    /// As [`Self::pass`], but only the steps `allowed` lets through move work along. A fault drawn meanwhile may go for
    /// any node: what is held back is work, not what can happen to it.
    pub fn pass_where(
        &mut self,
        ms: u64,
        allowed: impl Fn(&Step) -> bool,
        nodes: &[u64],
        scenario: &mut impl Scenario,
    ) -> Result<(), Failure> {
        let mine = |step: &Step| node_of(step).is_none_or(|n| nodes.contains(&n)) && allowed(step);
        let mut left = ms;
        while left > 0 {
            // A tick ends at the next clock wait, a slow store's trip or a timer among them, as the random walk's moves do
            // (`up_to_the_next_wait`, t-v2-sim-store-waits-stop-the-clock).
            let by = self.up_to_the_next_wait(left.min(TICK_MS));
            left -= by;
            // A node whose wait for its next wakeup runs out in this tick takes its timer, as a node's core thread does
            // when that wait times out, whatever the wakeup reads as once it has come, as one the tick's own work ended
            // does (temperd's runtime `core_thread`).
            let waking: Vec<u64> = nodes
                .iter()
                .copied()
                .filter(|node| self.cluster.next_wakeup_ms(*node).is_some_and(|wait| wait <= by))
                .collect();
            // A tick of time is a move of the run as any step is, so a fault may come with it, a tick with no work to
            // do included.
            self.take(Step::Advance(by), scenario)?;
            self.a_fault_while_waiting(scenario)?;
            self.work_of_a_tick(scenario, mine)?;
            for node in nodes {
                if self.cluster.booted(*node)
                    && !self.cluster.paused(*node)
                    && (waking.contains(node) || self.cluster.next_wakeup_ms(*node) == Some(0))
                {
                    self.take(Step::Timer(*node), scenario)?;
                    self.a_fault_while_waiting(scenario)?;
                    self.work_of_a_tick(scenario, mine)?;
                }
            }
            self.recoveries_while_waiting(scenario)?;
            if self.options.seam {
                self.supervise(scenario)?;
            }
        }
        Ok(())
    }
    /// As [`Self::pass`], in ticks of `tick_ms`, with each upload of a slow store waiting out its price on the run's clock
    /// (S-LOG-06's slow store), so that many on their way at once cost one wait and not the sum of them. There is no end to
    /// how much moves along in a tick, as a backlog's budget needs: only the store takes time.
    pub fn pass_at_the_stores_pace(
        &mut self,
        (ms, tick_ms): (u64, u64),
        nodes: &[u64],
        scenario: &mut impl Scenario,
    ) -> Result<(), Failure> {
        let mut left = ms;
        while left > 0 {
            let by = left.min(tick_ms);
            left -= by;
            self.take(Step::Advance(by), scenario)?;
            self.a_fault_while_waiting(scenario)?;
            self.work_at_the_stores_pace(scenario)?;
            for node in nodes {
                if self.cluster.booted(*node)
                    && !self.cluster.paused(*node)
                    && self.cluster.next_wakeup_ms(*node) == Some(0)
                {
                    self.take(Step::Timer(*node), scenario)?;
                    self.a_fault_while_waiting(scenario)?;
                    self.work_at_the_stores_pace(scenario)?;
                }
            }
            self.recoveries_while_waiting(scenario)?;
        }
        Ok(())
    }
    /// What the schedule pairs with the faults a wait draws, each in its time, while the run's faults are on (finding
    /// 175): a node a fault took down boots again and one that has stopped is replaced, as the schedule's revives do, and
    /// a node a fault in a wait stalled runs again once its stall has lasted a lease, as the schedule's resumes do. A node
    /// the script itself took down, or stalled, or one that is to stay dead or is gone, is left as it is.
    fn recoveries_while_waiting(&mut self, scenario: &mut impl Scenario) -> Result<(), Failure> {
        if self.options.faults.is_empty() {
            return Ok(());
        }
        let now_ms = self.cluster.elapsed_ms();
        let lease_ms = self.lease_ms();
        for node in self.options.nodes.clone() {
            if self.options.stay_dead.contains(&node) || self.gone.contains(&node) || self.scripted_down.contains(&node)
            {
                continue;
            }
            if !self.cluster.booted(node) {
                self.take(Step::Boot(node), scenario)?;
            } else if self.cluster.paused(node) {
                let stalled_for = self.stalled_since.get(&node).map(|since| now_ms.saturating_sub(*since));
                if self.stalled_by_a_wait.contains(&node) && stalled_for.is_some_and(|ms| ms >= lease_ms) {
                    self.take(Step::Resume(node), scenario)?;
                }
            } else if self.cluster.stopped(node) {
                self.take(Step::Crash(node), scenario)?;
            }
        }
        Ok(())
    }
    fn work_at_the_stores_pace(&mut self, scenario: &mut impl Scenario) -> Result<(), Failure> {
        loop {
            let mut steps = self.work_steps();
            steps.retain(|step| !self.cluster.waits_for_the_store(step));
            if steps.is_empty() {
                return Ok(());
            }
            let step = steps[self.pick.choose(steps.len())].clone();
            self.take(step, scenario)?;
            self.a_fault_while_waiting(scenario)?;
        }
    }
    /// A supervisor brings back what is down and replaces what has stopped, while time passes. A node it boots recovers
    /// with the seed's faults drawn on the way, as anywhere else a node recovers (C-09), so the faults that go for a node
    /// in its own recovery (`FaultKind::weight_in_recovery`) get their draws here too.
    fn supervise(&mut self, scenario: &mut impl Scenario) -> Result<(), Failure> {
        for _ in 0..2 {
            for step in self.revive_steps() {
                // A fault drawn while a node before this one recovered can change what this one needs: a node to be
                // replaced can go down, its disk with it. So its step is taken only while it still holds.
                if !self.revive_steps().contains(&step) {
                    continue;
                }
                let booted = if let Step::Boot(node) = &step {
                    Some(*node)
                } else {
                    None
                };
                self.take(step, scenario)?;
                if let Some(node) = booted {
                    // With no faults on this is a drive of the node's own steps, as it always was.
                    let cut_short = !self.options.faults.is_empty();
                    self.work_until_still(scenario, |step| node_of(step) == Some(node), cut_short)?;
                }
            }
        }
        Ok(())
    }

    /// What moves along as a tick of time passes: all of it, or while a disk is full, as much as a tick holds, with a
    /// fault drawn between its steps while the run's faults are on. A disk a fault fills meanwhile cuts the tick short
    /// as one full from its start does: the runtime tries a commit the disk refuses again at once, with no time passing.
    fn work_of_a_tick(&mut self, scenario: &mut impl Scenario, allowed: impl Fn(&Step) -> bool) -> Result<(), Failure> {
        self.work_until_still(scenario, allowed, true)
    }
    /// The steps `allowed` lets through, until none is left, with a fault drawn between them while the run's faults are
    /// on; if `full_cuts_short`, a full disk ends it after as much as a tick holds.
    fn work_until_still(
        &mut self,
        scenario: &mut impl Scenario,
        allowed: impl Fn(&Step) -> bool,
        full_cuts_short: bool,
    ) -> Result<(), Failure> {
        let mut on_a_full_disk = 0;
        for _ in 0..DRIVE_STEPS {
            if full_cuts_short && !self.full.is_empty() {
                if on_a_full_disk == STEPS_IN_A_TICK_ON_A_FULL_DISK {
                    return Ok(());
                }
                on_a_full_disk += 1;
            }
            let mut steps = self.work_steps();
            steps.retain(&allowed);
            if steps.is_empty() {
                return Ok(());
            }
            let step = steps[self.pick.choose(steps.len())].clone();
            self.take(step, scenario)?;
            self.a_fault_while_waiting(scenario)?;
        }
        Err(self.failure(format!("a drive was still going after {DRIVE_STEPS} steps")))
    }

    /// The faults end, for a last look at what a run left once it has run under them: what has a length
    /// ends, every node is up and serving, and time passes until any lease left behind has run out.
    ///
    /// Why a phase may have no faults: this is a liveness tail, not a place recovery is tested. What SPEC promises
    /// will happen in the end (S-VERIFY-03's one fairness predicate: a due timer fires or its give-up is journaled, a
    /// queued follow-on is delivered or ends in a journaled outcome, every outside call ends in an outcome) can be
    /// seen to happen in bounded time only once faults stop, as a VOPR's liveness mode heals its cluster first. C-09
    /// asks faults to stay on through recovery, installs and rolls, so a scenario calls this only after a run whose
    /// own checks ran under its faults, and what it asserts after this is that what was promised came, never that a
    /// recovery the faulted run did not have went right.
    pub fn quiet(&mut self, scenario: &mut impl Scenario) -> Result<(), Failure> {
        self.options.faults.clear();
        // A destination armed to answer late answers on time from here, as quiet draws no fault: an answer already
        // late on its way still comes when it was due. The outside world's own seeded failures end with the rest: left
        // on, one step in 96 still failed, so a reply of a few KiB, read in pieces of up to 64 bytes, failed about half
        // the time, and nothing that crossed it could be seen to end.
        if let Some(outside) = &self.options.outside {
            outside.world.answer_late(None);
            outside.world.end_seeded_faults();
        }
        for (_, step) in std::mem::take(&mut self.later) {
            self.take(step, scenario)?;
        }
        // A handler a fault held lets go of its thread, as every other fault with a length ends here.
        self.held_handlers.clear();
        let left_ms = self.lasting_until().saturating_sub(self.cluster.elapsed_ms());
        let nodes = self.options.nodes.clone();
        self.pass(left_ms, &nodes, scenario)?;
        while let Some(step) = self.sustained_step() {
            self.take(step, scenario)?;
        }
        for node in self.options.nodes.clone() {
            if self.cluster.paused(node) {
                self.take(Step::Resume(node), scenario)?;
            }
        }
        self.finish_roll(scenario)?;
        self.revive(scenario)?;
        self.pass(QUIET_LEASES * self.lease_ms(), &nodes, scenario)?;
        // A node that woke with its lease long gone has only now looked at it, and stopped.
        if self.revive(scenario)? {
            self.pass(QUIET_LEASES * self.lease_ms(), &nodes, scenario)?;
        }
        Ok(())
    }
    /// A node that stopped is replaced, and then it is down like any other. Says whether any came back.
    fn revive(&mut self, scenario: &mut impl Scenario) -> Result<bool, Failure> {
        let mut any = false;
        for _ in 0..2 {
            for step in self.revive_steps() {
                any = true;
                self.take(step, scenario)?;
            }
        }
        Ok(any)
    }

    /// No more faults are drawn, for a last look at what a run left by the schedule's own moves. Unlike
    /// [`Self::quiet`], this hurries nothing: what has a length runs out in its own time, and only the schedule
    /// brings back what is down. It is a liveness tail for the same reason, under the same rule.
    pub fn faults_end(&mut self) {
        self.options.faults.clear();
    }

    /// Every node's clock goes back to agreeing, which no fault's end does: a skew is the machine's, and it stays.
    /// For a liveness tail too: an operator puts a clock right, and what waited on a clock's time then comes.
    pub fn clocks_agree(&mut self, scenario: &mut impl Scenario) -> Result<(), Failure> {
        let skews: Vec<(u64, i64)> = self.skews.iter().map(|(node, skew)| (*node, *skew)).collect();
        for (node, skew) in skews {
            if skew != 0 && self.cluster.booted(node) {
                self.take(Step::SkewWall(node, -skew), scenario)?;
            }
        }
        Ok(())
    }

    /// Each answer a destination gave a node's call late since the run last looked lands on that node as a slow
    /// destination's work.
    fn note_late_answers(&mut self) {
        let Some(outside) = &self.options.outside else {
            return;
        };
        let late = outside.world.late_answers();
        for node in late.iter().skip(self.late_answers_seen).flatten() {
            self.land_seen(FaultKind::DestinationsSlow, *node);
        }
        self.late_answers_seen = late.len();
    }

    /// Which module calls have run on any node, in order.
    #[must_use]
    pub fn module_runs(&self) -> Vec<ModuleRun> {
        self.outside_work.runs()
    }

    /// How many calls of this actor's app's modules the nodes ran, by that app's module host's own count, which no
    /// record of this run's keeps beside it: each counts from when it began, so one still waiting on a destination at
    /// the run's end or cut off as its node went down counts, and one whose inputs were refused does not.
    #[must_use]
    pub fn module_calls_of(&self, actor: &str) -> u64 {
        match mint_running(&runtime_name(actor)) {
            Ok(RunningScope::Actor(actor)) => {
                let of_its_app = |run: &&ModuleRun| match mint_running(&runtime_name(&run.actor)) {
                    Ok(RunningScope::Actor(ran)) => ran.app().app_key_prefix() == actor.app().app_key_prefix(),
                    _ => false,
                };
                let began = self.outside_work.began().iter().filter(of_its_app).count();
                let refused = self
                    .module_runs()
                    .iter()
                    .filter(of_its_app)
                    .filter(|run| !run.ran)
                    .count();
                began.saturating_sub(refused) as u64
            }
            _ => 0,
        }
    }

    /// The seed this run was started with.
    #[must_use]
    pub const fn seed(&self) -> u64 {
        self.seed
    }

    /// What a deployment's supervisor does while a caller waits: it brings back what is down and replaces what has
    /// stopped, as [`Self::pass`] has it do on the seam.
    pub fn supervise_now(&mut self, scenario: &mut impl Scenario) -> Result<(), Failure> {
        self.supervise(scenario)
    }

    /// The hash of every step and everything every node said.
    #[must_use]
    pub fn trace_hash(&self) -> String {
        format!("{:016x}", self.trace.0)
    }
    /// How often each kind of fault did harm, which the harness saw happen.
    #[must_use]
    pub fn landed(&self) -> BTreeMap<FaultKind, Landings> {
        let mut landed = BTreeMap::<FaultKind, Landings>::new();
        for (at, record) in self.cluster.landed.iter().enumerate() {
            let kind = if self.read_failures_drawn.contains(&at) {
                Some(FaultKind::DiskReadsFail)
            } else {
                FaultKind::of(record.harm)
            };
            if let Some(kind) = kind {
                let landings = landed.entry(kind).or_default();
                landings.times += 1;
                landings.in_recovery += u64::from(record.recovering);
            }
        }
        // What the harness keeps no harm for is seen here, as the run saw it land: an answer that went with its
        // connection, an asker that heard nothing by its limit, a request timed out, a contended entry, a
        // held handler, a slow trip.
        for (kind, recovering, _) in &self.seen_landed {
            let landings = landed.entry(*kind).or_default();
            landings.times += 1;
            landings.in_recovery += u64::from(*recovering);
        }
        landed
    }
    /// How many nodes died during their own recovery, which the harness saw happen.
    #[must_use]
    pub fn killed_in_own_recovery(&self) -> usize {
        let records = self.cluster.landed.iter();
        records.filter(|record| record.harm == Harm::KilledRecovering).count()
    }
    /// How much harm came in the last quarter of the run so far, which says that faults stayed on.
    #[must_use]
    pub fn harm_in_last_quarter(&self) -> usize {
        let from = self.cluster.trace.len() * 3 / 4;
        // The harm this counts is what it counted before the kinds the run sees land for itself: the harness's records of
        // the kinds it always drew, and an asker that heard nothing by its limit. A drawn read failure's record, an answer
        // lost with its connection and the new kinds' landings count toward their own landings, not toward this.
        let records = self.cluster.landed.iter().enumerate();
        let records = records.filter(|(at, record)| record.at_step >= from && !self.read_failures_drawn.contains(at));
        let unheard = self
            .unheard_by_their_limit
            .iter()
            .filter(|at_step| **at_step >= from)
            .count();
        records.count() + unheard
    }
    /// For each crash that came inside disk work, what work it was and the changes to the disk that
    /// landed before the one that failed.
    #[must_use]
    pub fn work_crashes(&self) -> Vec<(JobKind, u64)> {
        let crashes = self.cluster.work_crashes.iter();
        crashes.map(|crash| (crash.kind, crash.writes_landed)).collect()
    }
    /// The lease this seed drew.
    #[must_use]
    pub const fn lease_ms(&self) -> u64 {
        self.cluster.cluster.timing().lease_ms
    }
    /// How far this node's wall clock is skewed, by the skew steps taken on it since its machine was new, without a
    /// creep's jump ahead, which is its own and ends by itself: what `FaultKind::ClockSkew` steps a clock from, as
    /// temperd measures a skew without the jump (vendor/temperd/crates/dst/src/lib.rs, `Step::SkewWall`).
    #[must_use]
    pub fn skew_ms(&self, node: u64) -> i64 {
        self.skews.get(&node).copied().unwrap_or(0)
    }
    /// How often each kind did harm, and how often a roll began.
    #[must_use]
    pub fn fired(&self) -> BTreeMap<FaultKind, u64> {
        self.fired.clone()
    }
    /// How often each fault kind landed during this kind of window.
    #[must_use]
    pub fn fired_during(&self, window: Window) -> BTreeMap<FaultKind, u64> {
        let of_it = self.during.iter().filter(|((w, _), _)| *w == window);
        of_it.map(|((_, kind), count)| (*kind, *count)).collect()
    }
    /// What this run's sustained faults did.
    #[must_use]
    pub const fn sustained(&self) -> Sustained {
        self.sustained
    }
    /// What this run's lasting faults, rolls and installs did, one record for each.
    #[must_use]
    pub const fn watch(&self) -> &Watch {
        &self.watch
    }
    /// The longest stretch, in simulated time, that this lasting fault stayed on inside this window.
    #[must_use]
    pub fn longest_during(&self, window: Window, kind: FaultKind) -> u64 {
        self.lookout.longest.get(&(window, kind)).copied().unwrap_or(0)
    }
    /// How many steps this run took that fit.
    #[must_use]
    pub fn took(&self, fits: impl Fn(&Step) -> bool) -> usize {
        self.cluster.trace.iter().filter(|step| fits(step)).count()
    }
    /// What this run's faults did, as one line: each kind that did harm, how often and how often to a node in its own
    /// recovery; each kind the run had on that did none; how many landed during each window; the outside world's failed
    /// steps; and every path the production code and the harness recorded taking (the cores' probes, among them their
    /// recovery paths, and the harness's own coverage names). A
    /// scenario's coverage is the lines of every run it made (C-09: a seed set reports the fault kinds it reached).
    #[must_use]
    pub fn fault_coverage(&self) -> String {
        let landed = self.landed();
        let mut line = format!("coverage seed={} transitions={} fired=", self.seed, self.transitions);
        for (kind, landings) in &landed {
            let _ = write!(line, "{kind:?}:{}/{},", landings.times, landings.in_recovery);
        }
        line.push_str(" never=");
        for kind in self.kinds_on.iter().filter(|kind| !landed.contains_key(kind)) {
            let _ = write!(line, "{kind:?},");
        }
        line.push_str(" windows=");
        for ((window, kind), count) in &self.during {
            let _ = write!(line, "{window:?}.{kind:?}:{count},");
        }
        if let Some(outside) = &self.options.outside {
            let _ = write!(line, " outside_failed={}", outside.world.faults());
        }
        let _ = write!(line, " paths_reached={}:", self.cluster.coverage.len());
        for path in &self.cluster.coverage {
            let _ = write!(line, "{path};");
        }
        line
    }
    /// The production code reached this path, by the name the runtime's harness knows it by.
    #[must_use]
    pub fn reached(&self, path: &str) -> bool {
        self.cluster.coverage.contains(path)
    }
    /// The run tested what a run is for: production handlers, on several nodes up.
    pub fn self_check(&self) -> Result<(), String> {
        if self.handlers == 0 {
            return Err(format!("{} transitions and no handler ran", self.transitions));
        }
        let booted = self.options.nodes.iter().filter(|n| self.cluster.boots(**n) > 0);
        if booted.count() < 2 {
            return Err("fewer than two nodes ran".to_owned());
        }
        Ok(())
    }
    /// The frames on their way now that carry a wake, oldest first.
    #[must_use]
    pub fn wake_frames(&self) -> Vec<u64> {
        let frames = self.cluster.net.frames.iter();
        let wakes = frames.filter(|(_, frame)| frame.wake_entry().is_some());
        wakes.map(|(id, _)| *id).collect()
    }
    /// The nodes that ran a handler.
    #[must_use]
    pub fn nodes_that_ran(&self) -> usize {
        self.nodes_that_ran.len()
    }
    /// How many steps of each kind the trace check has judged in this run.
    #[must_use]
    pub fn protocol_steps(&self) -> BTreeMap<&'static str, u64> {
        self.protocol.taken()
    }
    /// The run's steps as lines, if its options kept them.
    #[must_use]
    pub fn protocol_log(&self) -> &[String] {
        &self.log
    }
    /// A plant put its steps in this run's recording.
    #[must_use]
    pub const fn plant_fired(&self) -> bool {
        self.plant_fired
    }
    /// This node has a connection open to that one, for a script to say its peer stopped answering it.
    #[must_use]
    pub fn linked(&self, from: u64, to: u64) -> bool {
        self.cluster.net.peer_of((from, to)).is_some()
    }
    /// What the bucket has been asked so far, by key or listed prefix, in a run that counts it.
    #[must_use]
    pub const fn bucket_work(&self) -> &BTreeMap<String, BucketWork> {
        &self.bucket_work
    }
    /// Every object in the bucket, as stored, for a scan of every byte a run left there.
    #[must_use]
    pub fn stored_objects(&self) -> Vec<(String, Vec<u8>)> {
        let stored = self.cluster.stored_objects("");
        stored.map(|(key, bytes)| (key.to_owned(), bytes.to_vec())).collect()
    }
    /// What a restore of this actor would hold, as temperd's own replay rebuilds it from the bucket as it stands, an
    /// independent reader (`temperd_dst::replay::restorable_rows`): each row of its newest epoch with a first commit, in
    /// key order. `None` when no epoch of its files has one. What a judge reads, as the suite's audit does, not anything a
    /// node or a caller can see; a read mid-run may move SQLite's random generator, as the audit's own reads do.
    ///
    /// # Errors
    /// What the replay says of files it can't rebuild or an image it can't read.
    pub fn rebuilt_rows(&self, actor: &str) -> Rows {
        Peek::rebuilt_rows(&self.cluster, actor)
    }
    /// The name this actor's files sit under in the bucket.
    #[must_use]
    pub fn bucket_prefix(actor: &str) -> String {
        bucket_prefix(actor)
    }
    /// The name the runtime holds this actor under, as a step that names an actor whole takes it (`Step::Load`), for a
    /// named schedule that loads an actor with no one asking, as a host does on a wake.
    #[must_use]
    pub fn runtime_actor(actor: &str) -> String {
        runtime_name(actor)
    }
    /// From here on each node's outside work reads what admission wrote of a bundle's modules in the run's store by these,
    /// as serve's reads its `--stores` (`temper_host::modules::ModulesStore`): what a node finds there of an app it was not
    /// started with is then that app's work on that node, by the node's program's rule (DST findings 184).
    pub fn reading_modules_in(&mut self, modules: ModulesStore) {
        self.modules_store = Some(modules);
    }

    /// The vault this node keeps for its life now, as its program made it (`World::vault`): none if the run keeps none or
    /// the node is down.
    #[must_use]
    pub fn vault(&self, node: u64) -> Option<NodeVault> {
        self.world().vault(node)
    }

    /// What each node's outside work has said so far for whoever runs the node, with the node that said it, in order:
    /// the lines serve writes to its log.
    #[must_use]
    pub fn node_said(&self) -> &[(u64, String)] {
        &self.node_said
    }

    /// The actor of the ask told on this node under this span, if a request handler there handed one on in a request's trace.
    #[must_use]
    pub fn asked_of(&self, node: u64, span: &str) -> Option<&str> {
        self.asks_told.get(&(node, span.to_owned())).map(String::as_str)
    }

    /// What a node's shell told of the requests it answered, by node, as serve's writes each request's span to its
    /// collector's file (`ToldStep::tell_a_request`): the suite's front runs that shell (S-OBSERVE-04).
    pub fn said_by_its_front(&mut self, told: Vec<(u64, String)>) {
        self.node_said.extend(told);
    }

    /// The world as it stands.
    #[must_use]
    pub fn world(&self) -> World<'_> {
        World {
            cluster: &self.cluster,
            nodes: &self.options.nodes,
            starts: &self.starts,
            programs: &self.programs,
            fired: &self.fired,
            fired_in_recovery: self.cluster.landed.iter().filter(|record| record.recovering).count() as u64,
            disks_damaged: &self.disks_damaged,
            reads_failing: &self.reads_failing,
            panics: &self.cluster.panics,
            seam: self.options.seam,
            outside: self.options.outside.as_ref().map(|work| &work.world),
            kernel_commit: self.kernel_commit.as_ref(),
            vault: self.options.vault.as_ref(),
            root_key: self.options.root_key,
            vaults: &self.vaults,
            connections_cut: self.cut_now(),
            grants_heard: &self.grants_heard,
            passed_waits: &self.passed_waits,
            waits_met: self.waits_met,
            intercepted_requests: &self.intercepted_requests,
            actor_listings: &self.actor_listings,
        }
    }

    /// The store operations still on their way, each with the node that asked, its kind and its key, as the bucket is
    /// asked them. Read-only, and only what the bucket is asked: for driving a named schedule (the suite's model-trace
    /// replay and written schedules) and for judging. A world's caller must not use it to decide what to send.
    #[must_use]
    pub fn pending_store_ops(&self) -> Vec<PendingStore> {
        open_store_ops(&self.cluster)
            .map(|(id, op)| {
                let (kind, key) = match op {
                    Operation::Get { key } => (StoreKind::Get, key.clone()),
                    Operation::Put { key, .. } => (StoreKind::Put, key.clone()),
                    Operation::List { prefix, .. } => (StoreKind::List, prefix.clone()),
                    Operation::Delete { key } => (StoreKind::Delete, key.clone()),
                };
                PendingStore {
                    id,
                    node: id.process().node,
                    kind,
                    key,
                    signed_ms: self.cluster.signed_at_ms(id).unwrap_or_default(),
                }
            })
            .collect()
    }

    // ---- The scheduler ----

    fn fault_on(&self, kind: FaultKind) -> bool {
        let off = match self.options.plant {
            Some(Plant::FaultsOffOnceANodeDied) => self.deaths > 0,
            Some(Plant::FaultsOffThroughRecovery) => self.cluster.recovering(),
            _ => false,
        };
        self.options.faults.contains(&kind) && !off
    }
    /// The nodes up and in their own recovery.
    fn recovering_nodes(&self) -> Vec<u64> {
        let up = self.up().into_iter();
        up.filter(|n| self.cluster.node_recovering(*n)).collect()
    }
    /// The node a fault's step hits, if it hits one. A frame hits the node it is going to.
    fn target_of(&self, step: &Step) -> Option<u64> {
        match step {
            Step::Crash(n)
            | Step::PowerLoss(n, _)
            | Step::CrashInWork(n, ..)
            | Step::LoseNode(n)
            | Step::LoseSyncs(n, _)
            | Step::FillDisk(n, _)
            | Step::CorruptDisk(n, _)
            | Step::FailDisk(n, _)
            | Step::SkewWall(n, _)
            | Step::Pause(n)
            | Step::NetBreak(n, _)
            | Step::NetStall(n, _) => Some(*n),
            Step::Lose(id) | Step::Corrupt(id) | Step::Timeout(id) => Some(id.process().node),
            Step::FailReads(n, _) | Step::RefuseNextRead(n, _) | Step::ContendEntries(n, _) | Step::Block(n, _) => {
                Some(*n)
            }
            Step::NetLose(frame) | Step::NetCopy(frame) | Step::NetPass(frame) | Step::NetHold(frame, _) => {
                self.cluster.net.frames.get(frame).map(|frame| frame.to.node)
            }
            _ => None,
        }
    }
    /// What a fault with a length still has to do now.
    fn due_later(&mut self) -> Vec<Step> {
        let now = self.cluster.elapsed_ms();
        let (due, later) = std::mem::take(&mut self.later)
            .into_iter()
            .partition::<Vec<_>, _>(|(at, _)| *at <= now);
        self.later = later;
        due.into_iter().map(|(_, step)| step).collect()
    }

    /// Runs every step due from `self.later`, re-checking before each queued `Step::NetLose` that faults are not held,
    /// its frame is still in flight on a broken link, and it does not cross a held fault (so a prior crash, heal, carry,
    /// or fault-free phase never fails or leaks a fault).
    fn take_due_later(&mut self, scenario: &mut impl Scenario) -> Result<(), Failure> {
        for step in self.due_later() {
            if matches!(&step, Step::NetLose(_))
                && (self.faults_held() || !self.cluster.net_fault_steps().contains(&step) || self.crosses(&step))
            {
                continue;
            }
            self.take(step, scenario)?;
        }
        Ok(())
    }
    /// The simulator's own check of its faults (C-09: "faults that stay on through recovery, installs and rolling
    /// upgrades"): a fault of a kind the run was asked for, drawn by the seed, is never switched off, so a run whose
    /// faults stopped while a node recovered cannot pass having tested nothing of that recovery.
    fn faults_stayed_on(&mut self) -> Result<(), Failure> {
        let Some((kind, recovering)) = self.switched_off.take() else {
            return Ok(());
        };
        let when = if recovering { " while a node recovered" } else { "" };
        Err(self.failure(format!(
            "the seed drew a fault of kind {kind:?}, which the run was asked for, and it was switched off{when}: \
             the simulator's faults did not stay on (C-09)"
        )))
    }
    /// A fault, if this transition draws for one, and with no work asked for between faults each does.
    fn drawn_fault(&mut self) -> Option<Step> {
        if let Some(left) = self.moves_before_a_draw.checked_sub(1) {
            self.moves_before_a_draw = left;
            return None;
        }
        self.moves_before_a_draw = self.options.work_between_faults;
        let step = self.fault_step();
        self.drawn_now.clone_from(&step);
        step
    }
    /// A fault on this transition, if the seed draws one and one can happen now. Faults come per
    /// transition, so they are no likelier when little else can happen, except that while a node
    /// recovers some go for it as well.
    fn fault_step(&mut self) -> Option<Step> {
        if let Some(step) = self.kit_fault_step() {
            return Some(step);
        }
        let up = self.up();
        let recovering = self.recovering_nodes();
        let rate = self.fault_rate;
        let rates = self.options.rates.clone();
        let usual = |kind: FaultKind| {
            let set = rates.iter().find(|(of, _)| *of == kind);
            set.map_or(kind.weight() * rate, |(_, rate)| *rate)
        };
        if matches!(self.options.plant, Some(Plant::OwnRecoverySpared)) {
            let not_recovering = up
                .iter()
                .copied()
                .filter(|n| !recovering.contains(n))
                .collect::<Vec<u64>>();
            return self.draw_fault(usual, &not_recovering);
        }
        if !recovering.is_empty()
            && let Some(step) = self.draw_fault(FaultKind::weight_in_recovery, &recovering)
        {
            return Some(step);
        }
        self.draw_fault(usual, &up)
    }
    /// A fault of a kind drawn by these weights, if it can hit one of these nodes now.
    fn draw_fault(&mut self, weight_of: impl Fn(FaultKind) -> u32, on: &[u64]) -> Option<Step> {
        let mut at = u32::try_from(self.class.choose(FAULT_ODDS as usize)).unwrap_or(FAULT_ODDS);
        for kind in FaultKind::ALL {
            let weight = weight_of(kind);
            if at < weight {
                if !self.fault_on(kind) {
                    if self.options.faults.contains(&kind) {
                        self.switched_off = Some((kind, self.cluster.recovering()));
                    }
                    return None;
                }
                let mut steps = self.fault_steps(kind, on);
                steps.retain(|step| self.target_of(step).is_none_or(|node| on.contains(&node)));
                let step = (!steps.is_empty()).then(|| steps[self.pick.choose(steps.len())].clone());
                if let Some(step) = &step {
                    if kind.landing_is_seen_by_the_run() {
                        self.seen_fault = Some((step.clone(), kind));
                    }
                    if kind == FaultKind::MessageLost
                        && let Step::NetBreak(from, to) = step
                    {
                        self.lose_after_break = Some((*from, *to));
                    }
                }
                return step;
            }
            at -= weight;
        }
        None
    }
    /// One ordinary move that can happen now. Time always can.
    fn ordinary_step(&mut self, scenario: &mut impl Scenario) -> Step {
        if let Some(step) = self.change_step(scenario) {
            return step;
        }
        let stalled = self.options.nodes.iter().any(|n| self.cluster.paused(*n));
        // Once its lease has run out, the others need time to take over from it, and not to lose their own.
        let waiting_out_a_lease = !self.stalled_since.is_empty();
        let pressing = self.pressing();
        let weight = |chosen: Move, usual: u32| match chosen {
            Move::Advance if waiting_out_a_lease => STALLED_ADVANCE,
            Move::Advance if pressing => PRESSING_ADVANCE,
            Move::Resume if waiting_out_a_lease => WAITING_RESUME,
            Move::Resume if stalled => STALLED_RESUME,
            _ => usual,
        };
        let total: u32 = ORDINARY.iter().map(|(chosen, usual)| weight(*chosen, *usual)).sum();
        loop {
            let mut at = u32::try_from(self.class.choose(total as usize)).unwrap_or(0);
            let chosen = ORDINARY
                .iter()
                .find(|(chosen, usual)| {
                    let weight = weight(*chosen, *usual);
                    let here = at < weight;
                    at = at.saturating_sub(weight);
                    here
                })
                .map_or(Move::Executor, |(chosen, _)| *chosen);
            let steps = self.options_for(chosen, scenario);
            if !steps.is_empty() {
                return steps[self.pick.choose(steps.len())].clone();
            }
        }
    }
    fn up(&self) -> Vec<u64> {
        let up = |n: &&u64| self.cluster.booted(**n) && !self.cluster.paused(**n);
        self.options.nodes.iter().filter(up).copied().collect()
    }
    fn admitting(&self) -> Vec<u64> {
        let takes = |n: &u64| self.cluster.engine(*n).is_some_and(|e| e.execution().admitting());
        self.up().into_iter().filter(takes).collect()
    }
    fn options_for(&mut self, chosen: Move, scenario: &mut impl Scenario) -> Vec<Step> {
        match chosen {
            Move::Executor => self.up().into_iter().flat_map(|n| self.executor_steps(n)).collect(),
            Move::Store => {
                let steps = self.store_steps();
                self.hold_back(steps)
            }
            Move::Net => {
                let steps = self.cluster.net_steps();
                self.hold_back(steps)
            }
            Move::Timer => self.timer_steps(),
            // A wake's share of the moves, as it has always had, now goes to moving it along: the answer to its
            // lookup of its owner or to the scan that goes on after it, the frame that carries it, and an
            // answer that says only that it got there. With none of those on their way it has nothing to
            // offer, so a run without wakes draws as it always has.
            Move::Wake => {
                let net = &self.cluster.net;
                let carries_a_wake =
                    |frame: &u64| net.frames.get(frame).is_some_and(|frame| frame.wake_entry().is_some());
                let says_nothing = |stream: &u64| {
                    let answer = net.answers.get(stream).map(|waiting| &waiting.answer.kind);
                    matches!(answer, Some(Some(AnswerKind::Ok(reply))) if reply.is_empty())
                };
                let reads_for_a_wake = |id: &IoId| {
                    matches!(id, IoId::Messaging(_) | IoId::Timers(_))
                        && !self.cluster.wakes_out_of(id.process().node).is_empty()
                };
                let mut steps = self.cluster.net_steps();
                steps.extend(self.cluster.io_steps());
                steps.retain(|step| match step {
                    Step::NetCarry(frame) => carries_a_wake(frame),
                    Step::NetAnswer(stream) => says_nothing(stream),
                    Step::Deliver(id) => reads_for_a_wake(id),
                    _ => false,
                });
                self.hold_back(steps)
            }
            // A clock wait ends late only through a fault drawn and named (`woke_late`): an ordinary move of the clock
            // past a due timer would hold a healthy node's thread, a stall no fault declared, and its lease would run
            // out with nothing wrong (seed 114 of a_wait_answers_the_move_it_waits_for, 24 November); past an ask's end,
            // a program's sleep or a held request's deadline, it ends them late (a_clock_wait_ends_when_it_is_due). So
            // an ordinary move waits while a timer is due, and goes no further than the next clock wait.
            Move::Advance if self.a_due_timer_waits() => vec![],
            Move::Advance if self.pressing() => {
                let widest = self.cluster.timing().lease_ms / PRESSING_MOVES_PER_LEASE;
                let widest = usize::try_from(widest.max(1)).unwrap_or(usize::MAX);
                let by = 1 + self.fault.choose(widest) as u64;
                let by = self.up_to_the_next_wait(by);
                self.note_passed_waits(by);
                vec![Step::Advance(by)]
            }
            Move::Advance => {
                let by = 50 + self.fault.choose(300) as u64;
                // A stalled holder's lease is waited out by the clock, whatever the bucket serves.
                let ceiling = if self.stalled_since.is_empty() {
                    self.options.bucket_ceiling.max(1)
                } else {
                    1
                };
                let by = self.up_to_the_next_wait((by / ceiling).max(1));
                self.note_passed_waits(by);
                vec![Step::Advance(by)]
            }
            Move::Request => self.request_steps(scenario),
            Move::Revive => self.revive_steps(),
            Move::Resume => self
                .options
                .nodes
                .iter()
                .filter(|n| self.cluster.paused(**n))
                .map(|n| Step::Resume(*n))
                .collect(),
        }
    }
    /// Everything that moves work along, with no time passing.
    fn work_steps(&self) -> Vec<Step> {
        let mut steps = self.cluster.io_steps();
        for node in self.up() {
            steps.extend(self.executor_steps(node));
        }
        steps.extend(self.cluster.net_steps());
        steps.retain(|step| !self.crosses(step) && !self.held_for_its_drop(step));
        // Under a written schedule's slow store every request waits its trip out (`Sim::slow_store_requests`).
        if self.cluster.every_store_request_is_slow() {
            steps.retain(|step| !self.cluster.waits_for_the_store(step));
        }
        steps
    }
    /// The steps that move work along now, with no time passing: each node's executor polls, wakes and handler steps,
    /// the IO applies and deliveries, and the frames on their way. Read-only, for a named schedule (the suite's
    /// model-trace replay and written schedules) to choose from by node, as temperd's mbt `advance_node_until` does. A
    /// seeded run's scheduler draws from this same list and adds the seed's faults among them; a named schedule takes a
    /// fault only as its model's own step. A world's caller must not use it to decide what to send.
    #[must_use]
    pub fn enabled_steps(&self) -> Vec<Step> {
        self.work_steps()
    }
    /// The bucket's taking of a request handler's ask that a scenario or a seed's window of failed listings says is dropped on its
    /// way: the bucket never gets it, from the step the window begins on, as the store's own scheduler holds it here,
    /// so the drop that comes next (`actor_listings`) is all that becomes of it. While the ask's node is stalled the drop
    /// waits for the node to run again, as the harness delivers nothing to a stalled node, a drop included.
    fn held_for_its_drop(&self, step: &Step) -> bool {
        match step {
            Step::Apply(id @ IoId::Listing(_)) => {
                let node = id.process().node;
                (self.options.listings_fail || self.listings_failing_on(node)) && self.cluster.unanswered(*id)
            }
            _ => false,
        }
    }
    /// A node's executor steps. A start hook that waits for its app's pointer is not woken until its node has it, as a
    /// production waker does not fire, so a wait does not read as work to do. One that waits for its app's grants is not
    /// woken while its own entry stands in its app's place (`NodeGrants::holds_a_start_of`). Each entry is kept by its
    /// start's actor, so only an ask's end takes it out, all of them as it wakes them in serve, but for a start's own
    /// end, which takes out its own alone: so a start here goes on just when serve's would be woken. A caller's request
    /// that waits for grants heard within their window waits so too (DST-FINDINGS 248).
    fn executor_steps(&self, node: u64) -> Vec<Step> {
        let mut steps = self.cluster.executor_steps(node);
        let now_ms = self.cluster.elapsed_ms();
        steps.retain(|step| match step {
            Step::Wake(on, work) => {
                let actor = self.cluster.task_actor(*on, *work).unwrap_or_default();
                let unwoken = || {
                    let grants = self.grants.get(on);
                    let running = mint_running(&actor).ok();
                    grants
                        .zip(running)
                        .is_some_and(|(grants, running)| grants.holds_a_start_of(&running))
                };
                !self.cluster.board_has(*on, &waiting_key(&actor))
                    && !(self.cluster.board_has(*on, &unheard_key(&actor)) && unwoken())
            }
            // A handler a fault holds keeps its thread until its time.
            Step::Unblock(on, work) => {
                let held = self.held_handlers.get(&(*on, self.cluster.boots(*on), *work));
                held.is_none_or(|until_ms| *until_ms <= now_ms)
            }
            _ => true,
        });
        steps
    }
    /// The tasks on this node a fault can hold now: each that is not holding its thread already.
    fn unheld_tasks(&self, node: u64) -> Vec<u64> {
        let steps = self.cluster.executor_steps(node).into_iter();
        steps
            .filter_map(|step| match step {
                Step::Poll(_, work) | Step::Wake(_, work) => Some(work),
                _ => None,
            })
            .collect()
    }
    /// The answers waiting on this connection now.
    fn answers_on(&self, link: (u64, u64)) -> usize {
        let answers = self.cluster.net.answers.values();
        answers.filter(|answer| (answer.to.node, answer.by) == link).count()
    }
    /// This kind landed on this node, as the run saw it.
    fn land_seen(&mut self, kind: FaultKind, node: u64) {
        let recovering = self.cluster.node_recovering(node);
        self.seen_landed.push((kind, recovering, self.cluster.trace.len()));
        self.fire(kind);
    }
    /// What a fault the run must see land for itself did, now that its step has run.
    fn note_seen_fault(&mut self, step: &Step, kind: FaultKind, answers_before: usize) {
        match (kind, step) {
            (FaultKind::AskAnswerLost, Step::NetBreak(from, to)) => {
                if self.answers_on((*from, *to)) < answers_before {
                    let life = self.cluster.boots(*from);
                    let asking = self
                        .asks_out
                        .iter()
                        .filter(|(_, out)| out.node == *from && out.life == life);
                    self.asks_broken.extend(asking.map(|(call, _)| *call));
                }
            }
            (FaultKind::AskAnswerLost, Step::Block(node, work)) => {
                let Some(call) = self.block_calls.get(&(*node, *work)).copied() else {
                    return;
                };
                let Some(out) = self.asks_out.get(&call).copied() else {
                    return;
                };
                // Held until its asker's limit has run out on the asker's own clock, and a tick past it.
                let waited = self.cluster.mono_ms(out.node).saturating_sub(out.asked_at_ms);
                let left = ASK_HEARD_WITHIN_MS.saturating_sub(waited).saturating_add(TICK_MS);
                let until_ms = self.cluster.elapsed_ms().saturating_add(left);
                self.held_handlers
                    .insert((*node, self.cluster.boots(*node), *work), until_ms);
                self.asks_held.insert(call);
                self.ask_to_wait_out = Some(call);
            }
            (FaultKind::HandlerStalled, Step::Block(node, work)) => {
                let held_ms = STALL_LEAST_MS + self.fault.choose(STALL_SPREAD_MS) as u64;
                let until_ms = self.cluster.elapsed_ms().saturating_add(held_ms);
                self.held_handlers
                    .insert((*node, self.cluster.boots(*node), *work), until_ms);
                self.land_seen(kind, *node);
            }
            (FaultKind::StoreRequestTimedOut, Step::Timeout(id)) => self.land_seen(kind, id.process().node),
            (FaultKind::StoreConflict, Step::ContendEntries(node, count)) => {
                self.contended_node = Some(*node);
                self.contended_left = u64::from(*count);
            }
            (FaultKind::DiskReadsFail, Step::FailReads(node, true)) => {
                self.reads_failing.insert(*node);
                self.read_fail_wanted = self.read_fail_polls.get(node).map(|work| (*node, *work));
            }
            (FaultKind::SlowStore | FaultKind::SlowNetwork, _) => {
                self.slow.insert(kind);
            }
            _ => {}
        }
    }
    /// What lasts once a fault began, as the harness counts it: a timer entry that met a 409, a slow frame, a slow trip.
    /// Each is a landing in the windows open now; the first of a slow store's or network's is its landing in the run.
    fn note_lasting_bites(&mut self, step: &Step, slow_trip: bool) {
        // A drawn read failure's end has been taken, and what it did is now in the harness's records.
        if let Step::FailReads(node, false) | Step::RefuseNextRead(node, false) = step {
            self.reads_failing.remove(node);
        }
        let bitten = self.cluster.bitten();
        let contended = self.cluster.entries_contended();
        if contended > self.contended_seen {
            let met = contended - self.contended_seen;
            self.contended_seen = contended;
            if let Some(node) = self.contended_node.filter(|_| self.contended_left > 0) {
                self.contended_left = self.contended_left.saturating_sub(met);
                self.land_seen(FaultKind::StoreConflict, node);
            }
        }
        if bitten.slow_frames > self.slow_frames_seen {
            self.slow_frames_seen = bitten.slow_frames;
            self.bite_of(FaultKind::SlowNetwork, step);
        }
        if slow_trip {
            self.bite_of(FaultKind::SlowStore, step);
        }
    }
    fn bite_of(&mut self, kind: FaultKind, step: &Step) {
        let first = !self.seen_landed.iter().any(|(seen, ..)| *seen == kind);
        let node = node_of(step).unwrap_or_default();
        if first {
            self.land_seen(kind, node);
        } else {
            self.fire(kind);
        }
    }
    /// No fault has made this node late (`woke_late`), as of this transition.
    fn on_time(&self, node: u64) -> bool {
        self.woke_late.get(&node).is_none_or(|until| *until <= self.transitions)
    }
    /// A timer of this node is due and has not run at this time on the run's clock: what goes before its other waits.
    fn its_timer_waits(&self, node: u64) -> bool {
        self.cluster.next_wakeup_ms(node) == Some(0) && self.timer_ran_at.get(&node) != Some(&self.cluster.elapsed_ms())
    }
    /// Each up node's delay to its next timer, of the nodes no fault has made late.
    fn wakeups(&self) -> Vec<(u64, u64)> {
        self.up()
            .into_iter()
            .filter(|n| self.on_time(*n))
            .filter_map(|n| Some((n, self.cluster.next_wakeup_ms(n)?)))
            .collect()
    }
    /// A node's timer is due and has not run at this time on the run's clock. The other clock waits end at the step
    /// their time comes, as a node's turn looks at them after each, so only a timer needs a step of its own.
    fn a_due_timer_waits(&self) -> bool {
        self.clock_waits()
            .iter()
            .any(|(kind, n, ms)| *kind == WaitKind::Timer && *ms == 0 && self.its_timer_waits(*n))
    }
    /// `by`, or less, so that the clock stops at the next clock wait of an up node (`clock_waits`), which then ends when
    /// it is due. Under SlowNetwork or SlowStore the cluster also pays time a slow trip owed, up to the step again
    /// (`vendor/temperd/crates/dst/src/conditions.rs:53`), so such a wait can end late by one Advance: at most 350 ms,
    /// or lease/20 when pressing. That lateness is the declared slow fault's own: work runs late under it (the lead's
    /// ruling, 24 November).
    fn up_to_the_next_wait(&self, by: u64) -> u64 {
        let next = self
            .clock_waits()
            .into_iter()
            .map(|(_, _, ms)| ms)
            .filter(|ms| *ms > 0)
            .min();
        next.map_or(by, |ms| by.min(ms))
    }
    /// Each clock wait of an up node, its kind and how long it has left on its node's clock: the timers of the nodes no
    /// fault has made late (`wakeups`); each node's own asks, as a timer of that node; a node's program asleep during its
    /// start, as a production node's thread sleeps; each request a node's listener holds, given up at its deadline; and
    /// a step of the outside world on the wire (`wire_wait`).
    fn clock_waits(&self) -> Vec<(WaitKind, u64, u64)> {
        let mut waits: Vec<(WaitKind, u64, u64)> = self
            .wakeups()
            .into_iter()
            .map(|(node, ms)| (WaitKind::Timer, node, ms))
            .collect();
        let up = self.up();
        let left = |node: u64, until: u64| until.saturating_sub(self.cluster.mono_ms(node));
        waits.extend(self.asks_out.values().filter(|out| up.contains(&out.node)).map(|out| {
            let until = out.asked_at_ms.saturating_add(ASK_HEARD_WITHIN_MS);
            (WaitKind::Ask, out.node, left(out.node, until))
        }));
        waits.extend(
            self.programs
                .iter()
                .filter(|(node, program)| up.contains(node) && program.boots == self.cluster.boots(**node))
                .filter_map(|(node, program)| Some((WaitKind::Program, *node, left(*node, program.waits_until()?)))),
        );
        let held = self.held_requests.iter().map(|one| (one.node, one.held.until_ms()));
        waits.extend(
            held.chain(self.caller_held)
                .filter(|(node, _)| up.contains(node))
                .map(|(node, until)| (WaitKind::Held, node, left(node, until))),
        );
        waits.extend(self.wire_waits());
        if self.cluster.every_store_request_is_slow() {
            let store = self
                .cluster
                .store_waits()
                .into_iter()
                .filter(|(node, _)| up.contains(node));
            waits.extend(store.map(|(node, left)| (WaitKind::Store, node, left)));
        }
        waits
    }
    /// Each up node with a step of the run's outside world on the wire, due a turn from now (`WaitKind::Wire`), and the
    /// run's own (node 0) if a step no node's turns poll is. A step a front polls is due the front's next turn, which
    /// comes after the transition of the front's own turn (`Sim::a_fronts_turn`): it is the run's then, and no wait
    /// while the run takes steps for a caller the front is blocked on (`Sim::send`, `Sim::call`, a request's beginning),
    /// since no front polls it until that call returns.
    fn wire_waits(&self) -> Vec<(WaitKind, u64, u64)> {
        let worlds = [
            self.options.outside.as_ref().map(|work| &work.world),
            self.options.vault.as_ref().map(|at| &at.world),
        ];
        let mut on_the_wire: BTreeSet<Option<u64>> = worlds
            .into_iter()
            .flatten()
            .flat_map(outside::Outside::on_the_wire)
            .collect();
        if self.in_a_fronts_turn && worlds.into_iter().flatten().any(outside::Outside::on_a_fronts_wire) {
            on_the_wire.insert(None);
        }
        let up = self.up();
        on_the_wire
            .into_iter()
            .filter(|node| node.is_none_or(|node| up.contains(&node)))
            .map(|node| (WaitKind::Wire, node.unwrap_or(0), WIRE_TURN_MS))
            .collect()
    }
    /// Notes each clock wait but a timer that an ordinary move of `by` goes past: one due sooner than that, or due now
    /// and not ended, which any move passes. A node a fault made late (`woke_late`) has its waits end late by that
    /// fault, so none of its waits is noted; and the time a slow trip owed, which the cluster pays on top of `by`
    /// (`conditions.rs:53`), is the slow fault's own lateness, so it is not counted.
    fn note_passed_waits(&mut self, by: u64) {
        let transition = self.transitions;
        let waits: Vec<(WaitKind, u64, u64)> = self
            .clock_waits()
            .into_iter()
            .filter(|(kind, node, _)| self.on_time(*node) && *kind != WaitKind::Timer)
            .collect();
        let met = waits.iter().filter(|(_, _, left)| *left > 0).count();
        self.waits_met = self.waits_met.saturating_add(met as u64);
        let passed: Vec<PassedWait> = waits
            .into_iter()
            .filter(|(_, _, left)| *left < by)
            .map(|(kind, node, left_ms)| PassedWait {
                kind,
                node,
                left_ms,
                by_ms: by,
                transition,
            })
            .collect();
        self.passed_waits.extend(passed);
    }
    /// A node's timer when it is due. With nothing else to do, time jumps to the next clock wait due.
    fn timer_steps(&self) -> Vec<Step> {
        let waits = self.clock_waits();
        let due: Vec<Step> = waits
            .iter()
            .filter(|(kind, _, ms)| *kind == WaitKind::Timer && *ms == 0)
            .map(|(_, node, _)| Step::Timer(*node))
            .collect();
        if !due.is_empty() || !self.work_steps().is_empty() {
            return due;
        }
        waits
            .iter()
            .map(|(_, _, ms)| *ms)
            .filter(|ms| *ms > 0)
            .min()
            .map(Step::Advance)
            .into_iter()
            .collect()
    }
    fn request_steps(&mut self, scenario: &mut impl Scenario) -> Vec<Step> {
        let from = self.admitting();
        let out = self.calls.len().saturating_add(self.held_requests.len());
        if from.is_empty() || (self.options.seam && out >= CALLS_OUT) {
            return vec![];
        }
        let Some(request) = scenario.next_request(&mut self.work) else {
            return vec![];
        };
        // Decision 207: while the faults are held, a request of the workload's own is refused, at the step that drew it.
        if self.held_without_a_pass() {
            self.held_refused = Some((request.actor, request.body.len()));
            return vec![];
        }
        // A node whose clock creeps ahead is the one that can take an actor from a live holder.
        let creeping = self.later.iter().find_map(|(_, step)| match step {
            Step::ClockAhead(node, _) if from.contains(node) => Some(*node),
            _ => None,
        });
        let drawn = from[self.work.choose(from.len())];
        let node = creeping.unwrap_or(drawn);
        self.handed_on_or_held(node, request).into_iter().collect()
    }
    /// A request that comes to this node's listener, which no caller waits on in the run's own code: its send, if the
    /// listener hands it on at once, its node being ready (S-CLUSTER-03); otherwise it is held at the node with the
    /// others, looked at again each turn (`held_requests_turn`), and there is nothing to send now.
    fn handed_on_or_held(&mut self, node: u64, request: Request) -> Option<Step> {
        let ready = self.ready_of(node);
        let mut held = ingress::HeldAtItsNode::from(self.cluster.mono_ms(node), ready);
        if held.look(self.cluster.mono_ms(node)) == Some(Held::Goes) {
            return Some(self.send_step(node, self.next_call + 1, request));
        }
        let life = self.cluster.boots(node);
        self.next_call += 1;
        self.held_requests.push(HeldRequest {
            node,
            life,
            call: self.next_call,
            request,
            held,
        });
        None
    }
    /// A node's own ask of this actor, as `Node::ask` in production sends it, for its outside work, its pointers, its
    /// start or its grants.
    fn node_ask(&mut self, node: u64, call: u64, asked: (String, Vec<u8>)) -> Step {
        self.ask_step(node, call, asked)
    }
    /// An ask this node makes through `Node::ask`, its own or a request's at its request handler. It is sent as `Node::ask` sends
    /// it, `send_with_budget(call, actor, body, None, ASK_WITHIN_MS)`: a caller's send the core goes on with while what
    /// stops it can clear up, for `ASK_WITHIN_MS`; and its asker waits for its end for `ASK_HEARD_WITHIN_MS`, on its node's
    /// own clock.
    fn ask_step(&mut self, node: u64, call: u64, (actor, body): (String, Vec<u8>)) -> Step {
        let out = AskOut {
            node,
            life: self.cluster.boots(node),
            asked_at_ms: self.cluster.mono_ms(node),
        };
        self.asks_out.insert(call, out);
        self.asked_of.insert(call, actor.clone());
        Step::Send {
            node,
            actor,
            id: call,
            program: vec![Op::Raw(body)],
            limit_ms: None,
            wait_ms: None,
            has_caller: true,
            retry_ms: Some(ASK_WITHIN_MS),
        }
    }
    /// A request a caller makes of this node's request handler, which `Shell::ask` in production asks through `Node::ask`, so it has
    /// that ask's budget and its caller waits as long as that ask says before it hears that a handler may have run.
    fn send_step(&mut self, node: u64, call: u64, request: Request) -> Step {
        // A held request's ID was taken as it was drawn, so the next is never one taken already.
        self.next_call = self.next_call.max(call);
        self.calls.insert(call, request.clone());
        self.ask_step(node, call, (runtime_name(&request.actor), request.body))
    }
    /// Bring back what is down, as a supervisor would, and replace what has stopped. A node the script itself took down
    /// is left as it is until the script boots it, as `recoveries_while_waiting` leaves it.
    fn revive_steps(&self) -> Vec<Step> {
        let mut steps = vec![];
        for &node in self.options.nodes.iter().filter(|n| {
            !self.options.stay_dead.contains(n) && !self.gone.contains(n) && !self.scripted_down.contains(n)
        }) {
            if !self.cluster.booted(node) {
                steps.push(Step::Boot(node));
            } else if !self.cluster.paused(node) && self.cluster.stopped(node) {
                steps.push(Step::Crash(node));
            }
        }
        steps
    }
    /// What this kind of fault can do now to these nodes.
    fn fault_steps(&mut self, kind: FaultKind, on: &[u64]) -> Vec<Step> {
        let up = on.to_vec();
        match kind {
            FaultKind::CrashRestart => up.into_iter().map(Step::Crash).collect(),
            FaultKind::TornWrite => {
                let seed = self.fault.choose(1 << 16) as u64;
                up.into_iter().map(|n| Step::PowerLoss(n, seed)).collect()
            }
            FaultKind::CrashInCommit => self.crash_in_work_steps(&up, |kind| kind == JobKind::Commit),
            FaultKind::CrashBetweenWrites => self.crash_in_work_steps(&up, |kind| {
                matches!(kind, JobKind::Install | JobKind::Checkpoint | JobKind::Compact)
            }),
            FaultKind::StalledHolder => {
                if self.options.nodes.iter().any(|n| self.cluster.paused(*n)) {
                    return vec![];
                }
                let holds = |n: &u64| {
                    self.cluster
                        .engine(*n)
                        .is_some_and(|e| e.execution().actors().next().is_some())
                };
                // A holder stalled with a handler open is what a replaced holder's handler needs.
                let running = |n: &u64| {
                    self.cluster.engine(*n).is_some_and(|e| {
                        let core = e.execution();
                        core.actors().any(|a| core.view(a).is_some_and(|v| v.run_open))
                    })
                };
                let running_too: Vec<u64> = up.iter().copied().filter(running).collect();
                let stallable = if running_too.is_empty() { up } else { running_too };
                stallable.into_iter().filter(holds).map(Step::Pause).collect()
            }
            FaultKind::Takeover => self.creep_steps(&up),
            FaultKind::NodeLost => up.into_iter().map(Step::LoseNode).collect(),
            // No step of its own: from here on some steps are just not offered.
            FaultKind::Partition => {
                if !self.sustained_off() {
                    self.begin_partition(&up);
                }
                vec![]
            }
            // No step of its own: the next answer a destination gives comes late.
            FaultKind::DestinationsSlow => {
                if !self.sustained_off() {
                    self.slow_a_destination();
                }
                vec![]
            }
            // No step of its own: from here on, for a while, actor listings on one node are dropped (`actor_listings`).
            FaultKind::ListingsFail => {
                if !self.sustained_off() {
                    self.begin_failing_listings(&up);
                }
                vec![]
            }
            FaultKind::UploadCorrupted => self
                .cluster
                .operations()
                .filter(|(id, op, answered)| {
                    let upload = matches!(op, Operation::Put { checksum: Some(_), .. });
                    matches!(id, IoId::Storage(_)) && upload && !answered && !self.damaged.contains_key(id)
                })
                .map(|(id, ..)| Step::Corrupt(id))
                .collect(),
            FaultKind::DiskError => up
                .into_iter()
                .flat_map(|n| {
                    self.cluster
                        .disk_jobs(n)
                        .into_iter()
                        .map(move |work| Step::FailDisk(n, work))
                })
                .collect(),
            FaultKind::DiskFull if self.sustained_off() => vec![],
            FaultKind::DiskFull => {
                let room = [0, 0, 1 << 12][self.fault.choose(3)];
                let empty = |n: &u64| !self.full.contains_key(n);
                up.into_iter()
                    .filter(empty)
                    .map(|n| Step::FillDisk(n, Some(room)))
                    .collect()
            }
            FaultKind::DiskCorrupted => {
                let seed = self.fault.choose(1 << 16) as u64;
                up.into_iter().map(|n| Step::CorruptDisk(n, seed)).collect()
            }
            FaultKind::MessageLost => {
                let steps = self.cluster.net_fault_steps();
                let lost: Vec<Step> = steps
                    .iter()
                    .filter(|s| matches!(s, Step::NetLose(_)))
                    .cloned()
                    .collect();
                let mut steps = if !lost.is_empty() {
                    lost
                } else {
                    let carrying: Vec<Step> = steps
                        .iter()
                        .filter(|s| {
                            matches!(s, Step::NetBreak(from, to)
                                if self.cluster.net.frames.values().any(|f| f.link == (*from, *to)))
                        })
                        .cloned()
                        .collect();
                    if carrying.is_empty() { steps } else { carrying }
                };
                steps.retain(|s| !self.crosses(s));
                steps
            }
            FaultKind::MessageDelayed => {
                let until = self.cluster.elapsed_ms() + DELAYED_MS + self.fault.choose(2_000) as u64;
                let free = self.cluster.net.frames.keys().copied();
                let frames: Vec<u64> = free.filter(|f| self.cluster.net.held_until(*f).is_none()).collect();
                frames.into_iter().map(|frame| Step::NetHold(frame, until)).collect()
            }
            FaultKind::MessageDuplicated => {
                let mut steps = self.cluster.net_disorder_steps();
                steps.retain(|s| matches!(s, Step::NetCopy(_)) && !self.crosses(s));
                steps
            }
            FaultKind::MessageReordered => {
                let mut steps = self.cluster.net_disorder_steps();
                steps.retain(|s| matches!(s, Step::NetPass(_)) && !self.crosses(s));
                steps
            }
            FaultKind::StoreReplyLost => {
                let mut steps = self.cluster.loss_steps();
                steps.retain(|s| !self.crosses(s));
                steps
            }
            // A disk starts to lose its syncs, and later the power fails with them lost.
            FaultKind::LostFsync => {
                let seed = self.fault.choose(1 << 16) as u64;
                let step = |n: u64| {
                    if self.losing_syncs.contains(&n) {
                        Step::PowerLoss(n, seed)
                    } else {
                        Step::LoseSyncs(n, true)
                    }
                };
                up.into_iter().map(step).collect()
            }
            FaultKind::ClockSkew => {
                let span = 2 * WIDEST_SKEW_MS + 1;
                let widest = i64::try_from(WIDEST_SKEW_MS).unwrap_or(i64::MAX);
                let target = i64::try_from(self.fault.choose(span as usize)).unwrap_or(0) - widest;
                let delta = |n: u64| target - self.skews.get(&n).copied().unwrap_or(0);
                up.into_iter().map(|n| Step::SkewWall(n, delta(n))).collect()
            }
            // An ask's answer is lost at the boundary: the connection it waits on breaks, or the handler it waits on holds
            // its thread past its asker's limit (`Self::wait_out_an_ask`).
            FaultKind::AskAnswerLost => {
                let cluster = &self.cluster;
                let asking = |node: u64| {
                    let life = cluster.boots(node);
                    self.asks_out.values().any(|out| out.node == node && out.life == life)
                };
                let mut steps: Vec<Step> = cluster
                    .net
                    .answers
                    .values()
                    .map(|answer| (answer.to.node, answer.by))
                    .filter(|link| cluster.net.peer_of(*link).is_some() && asking(link.0))
                    .map(|(from, to)| Step::NetBreak(from, to))
                    .collect();
                steps.dedup();
                steps.retain(|step| !self.crosses(step));
                self.block_calls.clear();
                for (call, out) in &self.asks_out {
                    let Some(actor) = self.asked_of.get(call).filter(|_| cluster.boots(out.node) == out.life) else {
                        continue;
                    };
                    for node in on {
                        for work in self.unheld_tasks(*node) {
                            if cluster.task_actor(*node, work).as_deref() == Some(actor.as_str()) {
                                self.block_calls.insert((*node, work), *call);
                                steps.push(Step::Block(*node, work));
                            }
                        }
                    }
                }
                steps
            }
            FaultKind::StoreRequestTimedOut => {
                // Only a request its own process still waits on, on a node up: the harness hands that process its
                // timeout, and the request stays on its way.
                let cluster = &self.cluster;
                let waiting = |id: &IoId| {
                    let node = id.process().node;
                    !cluster.paused(node) && cluster.engine(node).is_some_and(|e| e.node().process() == id.process())
                };
                let open = cluster.operations().filter(|(id, _, answered)| {
                    !answered && !matches!(id, IoId::Listing(_)) && cluster.unanswered(*id) && waiting(id)
                });
                let mut steps: Vec<Step> = open.map(|(id, ..)| Step::Timeout(id)).collect();
                steps.retain(|step| !self.crosses(step));
                steps
            }
            // A node's disk fails its reads while one of its handlers runs: the reads fail for one poll of a handler at
            // work there, and then read again. Only for that long, since the harness's own audit reads an actor's rows
            // through the same disk after each commit, and a read it makes failing would end the run on the observer.
            FaultKind::DiskReadsFail => {
                self.read_fail_polls.clear();
                for node in &up {
                    let polls = self.cluster.executor_steps(*node).into_iter();
                    let mut work = polls.filter_map(|step| match step {
                        Step::Poll(_, work) => Some(work),
                        _ => None,
                    });
                    if let Some(work) = work.next_back() {
                        self.read_fail_polls.insert(*node, work);
                    }
                }
                self.read_fail_polls
                    .keys()
                    .map(|node| Step::FailReads(*node, true))
                    .collect()
            }
            FaultKind::StoreConflict => {
                let count = 1 + u32::try_from(self.fault.choose(3)).unwrap_or(0);
                up.into_iter().map(|n| Step::ContendEntries(n, count)).collect()
            }
            FaultKind::HandlerStalled => up
                .into_iter()
                .flat_map(|n| self.unheld_tasks(n).into_iter().map(move |w| Step::Block(n, w)))
                .collect(),
            FaultKind::SlowStore if !self.slow.contains(&kind) => {
                vec![Step::SlowStore(self.fault.choose(1 << 16) as u64)]
            }
            FaultKind::SlowNetwork if !self.slow.contains(&kind) => {
                vec![Step::SlowNetwork(self.fault.choose(1 << 16) as u64)]
            }
            FaultKind::SlowStore | FaultKind::SlowNetwork => vec![],
            // No step of its own: from here on the roll's moves are offered.
            FaultKind::RollingUpgrade => {
                self.begin_roll();
                vec![]
            }
        }
    }
    /// A node dies at any change of its disk in the largest commit's span, in work of these kinds. Smaller
    /// work may finish first, and then the node just dies after it, which the harness does not count as
    /// inside. Half the time the machine loses power, and half the time a process dies.
    fn crash_in_work_steps(&mut self, up: &[u64], of: impl Fn(JobKind) -> bool) -> Vec<Step> {
        let largest = usize::try_from(self.cluster.largest_commit_writes).unwrap_or(1).max(1);
        let writes = u32::try_from(self.fault.choose(largest)).unwrap_or(0);
        let power_loss = (self.fault.choose(2) == 0).then(|| self.fault.choose(1 << 16) as u64);
        let mut steps = vec![];
        for node in up {
            for work in self.cluster.outstanding(*node).jobs {
                if self.cluster.job_kind(*node, work).is_some_and(&of) {
                    steps.push(Step::CrashInWork(*node, work, writes, power_loss));
                }
            }
        }
        steps
    }
    /// One node's clock is to creep ahead of the others', if a holder among these has an actor to take.
    fn creep_steps(&mut self, on: &[u64]) -> Vec<Step> {
        let creeping = |step: &Step| matches!(step, Step::ClockAhead(..));
        let holds = |n: &&u64| {
            let engine = self.cluster.engine(**n);
            engine.is_some_and(|e| e.execution().actors().next().is_some())
        };
        let holders: Vec<u64> = on.iter().filter(holds).copied().collect();
        if self.later.iter().any(|(_, step)| creeping(step)) || holders.is_empty() {
            return vec![];
        }
        let holder = holders[self.fault.choose(holders.len())];
        let others: Vec<u64> = self.up().into_iter().filter(|n| *n != holder).collect();
        if others.is_empty() {
            return vec![];
        }
        self.creep_wanted = Some((others[self.fault.choose(others.len())], holder));
        vec![Step::Advance(0)]
    }
    /// A node's clock creeps past the others' leases, with every lease renewed on the way and no other
    /// work done. It breaks its connections, so that it forgets its routes and looks again, and for a
    /// time it asks for what it wants from a world in which every holder but itself looks gone. Then
    /// its clock goes back. If the holder this came for is restoring an actor, the node asks for that
    /// one now, and takes it from the holder before the restore is done.
    fn creep(&mut self, node: u64, holder: u64, scenario: &mut impl Scenario) -> Result<(), Failure> {
        let lease = self.lease_ms();
        let leases_only = |step: &Step| matches!(step, Step::Apply(IoId::Core(_)) | Step::Deliver(IoId::Core(_)));
        for creeps in 1..=CREEPS {
            // Each move ends at the next clock wait, so a renewal on the way is sent when its timer is due and answered
            // when its trip to the store ends (`up_to_the_next_wait`, t-v2-sim-store-waits-stop-the-clock). The moves go on
            // until the creeping node's own trips to the store have ended too, so its clock goes ahead with its renewal
            // answered, as under a fast store, and never past a renewal still on its way.
            let mut ahead_ms = lease / 3 + 1;
            loop {
                let waits = self.cluster.store_waits().into_iter();
                let trip_ms = waits.filter(|(on, _)| *on == node).map(|(_, left)| left).max();
                let left = ahead_ms.max(trip_ms.unwrap_or(0));
                if left == 0 {
                    break;
                }
                let by = self.up_to_the_next_wait(left);
                ahead_ms = ahead_ms.saturating_sub(by);
                self.take(Step::Advance(by), scenario)?;
                for up in self.up() {
                    if self.cluster.next_wakeup_ms(up) == Some(0) {
                        self.take(Step::Timer(up), scenario)?;
                    }
                }
                // The creep is a fault being carried out: no other is drawn inside it.
                self.drive_drawing(scenario, leases_only, |_| false, false)?;
            }
            if self.up().contains(&node) {
                let ahead = (creeps * lease / 3).min(WIDEST_CREEP_MS);
                self.take(Step::ClockAhead(node, ahead), scenario)?;
            }
        }
        for peer in self.options.nodes.clone() {
            let breaks = Step::NetBreak(node, peer);
            if self.up().contains(&node) && self.cluster.net.peer_of((node, peer)).is_some() && !self.crosses(&breaks) {
                self.take(breaks, scenario)?;
            }
        }
        self.later
            .push((self.cluster.elapsed_ms() + lease / 3, Step::ClockAhead(node, 0)));
        let restoring = self.cluster.engine(holder).and_then(|engine| {
            let mut actors = engine.execution().actors();
            actors
                .find(|actor| !self.cluster.status(holder, actor).active)
                .map(str::to_owned)
        });
        if let Some(actor) = restoring.filter(|_| self.admitting().contains(&node))
            && let Some(request) = scenario.next_request(&mut self.work)
        {
            let epoch = self.cluster.owner_of(&actor).map(|owner| owner.epoch);
            let request = if keeps_its_actor(&request) || names_its_actor_whole(&request) {
                request
            } else {
                Request {
                    actor: scenario_name(&actor),
                    ..request
                }
            };
            // Its node's listener holds it as any caller's until the node is ready, and then the aimed take is the
            // schedule's to make.
            let Some(step) = self.handed_on_or_held(node, request) else {
                return Ok(());
            };
            self.take(step, scenario)?;
            for _ in 0..CLAIM_STEPS {
                let mut steps = self.work_steps();
                steps.retain(|step| node_of(step) == Some(node));
                if steps.is_empty() || self.cluster.owner_of(&actor).map(|owner| owner.epoch) != epoch {
                    break;
                }
                let step = steps[self.pick.choose(steps.len())].clone();
                self.take(step, scenario)?;
            }
        }
        Ok(())
    }

    // ---- One transition ----

    fn fire(&mut self, kind: FaultKind) {
        *self.fired.entry(kind).or_default() += 1;
        for window in self.open_windows() {
            self.count_during(window, kind);
        }
    }
    /// What the harness saw a fault do since it last looked, in the windows open now.
    fn note_landed(&mut self) {
        let from = self.landed_seen;
        let new = self.cluster.landed[from..].to_vec();
        self.landed_seen = self.cluster.landed.len();
        for (at, record) in new.into_iter().enumerate() {
            let drawn_read = record.harm == Harm::ReadFailed && self.reads_failing.contains(&record.node);
            if drawn_read {
                self.read_failures_drawn.insert(from + at);
            }
            let kind = if drawn_read {
                Some(FaultKind::DiskReadsFail)
            } else {
                FaultKind::of(record.harm)
            };
            if let Some(kind) = kind {
                if kind == FaultKind::DiskCorrupted {
                    self.disks_damaged.insert(record.node);
                }
                self.fire(kind);
            }
        }
    }
    /// What the run must remember of a step. A skew and lost syncs are the machine's, so a restart ends
    /// neither. A new machine has neither.
    fn note_step(&mut self, step: &Step) {
        if !matches!(step, Step::Timer(_)) {
            self.timer_ran_at.clear();
        }
        match step {
            Step::LoseNode(n) => {
                self.losing_syncs.remove(n);
                self.disks_damaged.remove(n);
                self.skews.remove(n);
                let its_own = |step: &Step| {
                    matches!(step, Step::LoseSyncs(on, _) | Step::ClockAhead(on, _) | Step::FailReads(on, _)
                        | Step::RefuseNextRead(on, _) if on == n)
                };
                self.later.retain(|(_, step)| !its_own(step));
                self.note_disk_lost(*n);
            }
            Step::LoseSyncs(n, true) => {
                self.losing_syncs.insert(*n);
                let lasts = LOST_SYNCS_LEASES * self.lease_ms();
                let until = self.cluster.elapsed_ms() + lasts + self.fault.choose(lasts as usize) as u64;
                self.later.push((until, Step::LoseSyncs(*n, false)));
            }
            Step::LoseSyncs(n, false) => {
                self.losing_syncs.remove(n);
            }
            Step::SkewWall(n, delta) => {
                *self.skews.entry(*n).or_default() += delta;
            }
            Step::Pause(n) => {
                self.stalled_since.insert(*n, self.cluster.elapsed_ms());
            }
            Step::Resume(n) => {
                self.stalled_since.remove(n);
                self.stalled_by_a_wait.remove(n);
                let late = self.fault.choose(WOKEN_TIMERS_LATE);
                self.woke_late.insert(*n, self.transitions + late);
            }
            Step::Boot(n) => {
                self.starts.insert(*n, NodeStarts::booted_on(&self.options.operator));
                self.booted_on.insert(*n, self.options.operator.clone());
                self.programs.remove(n);
                self.program_listings.retain(|_, (on, ..)| on != n);
                self.program_calls.retain(|_, (on, ..)| on != n);
                self.a_life_follows_its_grants(*n);
                if self.cluster.boots(*n) > 0 {
                    self.note_restart(*n);
                }
            }
            Step::Shutdown(n) => self.note_shutdown(*n),
            Step::Timer(n) => {
                self.timer_ran_at.insert(*n, self.cluster.elapsed_ms());
            }
            Step::FillDisk(n, room) => self.note_fill(*n, *room),
            Step::FreeDisk(n) => self.note_fill(*n, None),
            _ => {}
        }
    }
    /// The plant that returns a crash as an error: the machine is set up to meet one, and nothing dies.
    fn crash_as_planted(&self, step: Step) -> Step {
        let Some(Plant::CrashesReturnedAsErrors(return_an_error)) = self.options.plant else {
            return step;
        };
        match step {
            Step::Crash(n) if self.cluster.stopped(n) => step,
            Step::Crash(_) | Step::CrashInWork(..) => {
                return_an_error();
                Step::Advance(0)
            }
            step => step,
        }
    }
    /// The machine is gone. As a fault, the seed says whether a blank one takes its number, while enough
    /// others are left for a cluster. A script that loses a node says for itself what comes next.
    fn note_disk_lost(&mut self, node: u64) {
        self.full.remove(&node);
        self.booted_full.remove(&node);
        self.freed.remove(&node);
        let out = self.gone.len() + self.options.stay_dead.len();
        let can_go = self.options.faults.contains(&FaultKind::NodeLost) && out + 2 < self.options.nodes.len();
        let returns = !self.options.stay_dead.contains(&node) && !(can_go && self.fault.choose(3) == 0);
        if returns {
            self.blank.insert(node);
        } else {
            self.gone.insert(node);
            self.sustained.gone_for_good += 1;
        }
        let holding = self.watch_loss(node, returns);
        self.news.push(Event::NodeLost { node, returns, holding });
    }
    /// What this step did to an upload that was damaged: a damaged one must not land.
    fn note_damage(&mut self, step: &Step) -> Result<(), String> {
        match step {
            Step::Corrupt(id) => {
                let upload = self.cluster.operations().find(|(of, ..)| of == id);
                if let Some((_, Operation::Put { key, bytes, .. }, _)) = upload {
                    self.damaged.insert(*id, (key.clone(), bytes.clone()));
                }
            }
            Step::Apply(id) => {
                if let Some((key, bytes)) = self.damaged.remove(id) {
                    let mut stored = self.cluster.stored_objects(&key);
                    if stored.any(|(at, held)| at == key && held == bytes) {
                        return Err(format!("a damaged upload landed at {key}"));
                    }
                    self.sustained.damaged_refused += 1;
                }
            }
            _ => {}
        }
        Ok(())
    }
    /// What [`keep_steps`] asked this run to keep of the step about to be taken as its next transition.
    fn keep_step(&mut self, step: &Step) {
        let at = self.transitions + 1;
        let drawn = self.drawn_now.take().is_some_and(|drawn| drawn == *step);
        match self.kept {
            KeptSteps::Nothing => {}
            KeptSteps::Digests => {
                let every = usize::try_from(TRACE_DIGEST_EVERY.value().0).unwrap_or(usize::MAX);
                if self.transitions.is_multiple_of(every) {
                    let line = format!("at {} {}", self.transitions, self.trace_hash());
                    self.step_lines.push(line);
                }
            }
            KeptSteps::Faults => {
                if drawn {
                    self.step_lines.push(format!("fault {at} {step:?}"));
                }
            }
            KeptSteps::Steps { from, to } => {
                if (from..to).contains(&at) {
                    let line = format!("step {at} {} {step:?}", self.trace_hash());
                    self.step_lines.push(line);
                }
            }
        }
    }
    fn failure(&self, message: String) -> Failure {
        Failure {
            seed: self.seed,
            transition: self.transitions,
            message,
            trace: self.trace_hash(),
        }
    }
    fn take(&mut self, step: Step, scenario: &mut impl Scenario) -> Result<(), Failure> {
        self.take_alone(step, scenario)?;
        self.stopped_nodes_exit(scenario)?;
        self.outside_turns(scenario)?;
        self.node_turns(scenario)
    }
    /// A node whose runtime stopped exits, as a production node's process does (`std::process::exit(1)` on
    /// `Event::Stopped`), at the end of the `take` that heard the stop at the latest: after that step's checks, its
    /// events and its start turns, any of whose own `take`s may take the exit sooner. Its engine, program, listings,
    /// asks and connections go with it.
    /// What it already sent goes on, as a request already at the store does. Its work left on its way would otherwise
    /// keep the harness from seeing it stopped, so that nothing would bring it back until that work drained. The crash
    /// is the process's own end, no fault's: none of its harm is counted. Only the life that stopped exits. A step taken
    /// alone, outside `take`, leaves the exit to the next `take`.
    fn stopped_nodes_exit(&mut self, scenario: &mut impl Scenario) -> Result<(), Failure> {
        for (node, life) in std::mem::take(&mut self.exiting) {
            if self.in_life(node, life) {
                self.exiting_now = Some(node);
                let taken = self.take_alone(Step::Crash(node), scenario);
                self.exiting_now = None;
                taken?;
            }
        }
        Ok(())
    }
    /// Whether this node is up in this life: not gone down since, and not booted again.
    fn in_life(&self, node: u64, life: u64) -> bool {
        self.cluster.booted(node) && self.cluster.boots(node) == life
    }
    /// Each node's turn at its apps' pointers, as often as one leaves more to do. The node's own work goes through the
    /// same steps as a caller's.
    fn node_turns(&mut self, scenario: &mut impl Scenario) -> Result<(), Failure> {
        if self.in_node_turn {
            return Ok(());
        }
        self.in_node_turn = true;
        let went = self.node_turns_while_any_works(scenario);
        self.in_node_turn = false;
        went
    }
    fn node_turns_while_any_works(&mut self, scenario: &mut impl Scenario) -> Result<(), Failure> {
        loop {
            let mut any = false;
            for node in self.up() {
                any |= self.node_turn(node, scenario)?;
            }
            if !any {
                return Ok(());
            }
        }
    }
    /// What a node's handlers do between a turn and its work. Serve's driver is a thread of its own (`temper-serve`'s
    /// `keep_running`) and its board a call away, so a handler can start here, and read a row a turn has decided to move and
    /// has not moved yet. So when a turn would move a row, the node's executor goes on for as many steps as the seed draws,
    /// and what a script held for this moment reaches its node first. A turn with no row to move has nothing to lose to this.
    fn between_a_turn_and_its_work(&mut self, node: u64, scenario: &mut impl Scenario) -> Result<(), Failure> {
        let (held, others): (Vec<_>, Vec<_>) = std::mem::take(&mut self.when_a_row_moves)
            .into_iter()
            .partition(|(on, ..)| *on == node);
        self.when_a_row_moves = others;
        let most = if held.is_empty() {
            self.between_a_turn.choose(MOST_STEPS_BETWEEN_A_TURN)
        } else {
            MOST_STEPS_BETWEEN_A_TURN
        };
        // What a script held for this moment comes to the node's listener, which holds it as any caller's until the node is
        // ready, and the turn goes on meanwhile.
        for (_, actor, body) in held {
            self.refuse_while_held("a script's request held for a row's move", &actor, &body)?;
            if let Some(step) = self.handed_on_or_held(node, Request { actor, body }) {
                self.take(step, scenario)?;
            }
        }
        for _ in 0..most {
            let steps = self.executor_steps(node);
            if steps.is_empty() {
                break;
            }
            let step = steps[self.between_a_turn.choose(steps.len())].clone();
            self.take(step, scenario)?;
        }
        Ok(())
    }
    /// This node's turns at its apps' pointers, as a node's program takes them (`temper_host::pointers::PointerTurns`):
    /// how its ask out ended, a turn begun once `POINTER_TURN_EVERY` has passed on its clock since the last ended, and the
    /// turn's work in its order, an ask waited out before the next. A node that has never been told of an app has nothing
    /// on its board, and nothing to do. Says whether it did anything.
    fn node_turn(&mut self, node: u64, scenario: &mut impl Scenario) -> Result<bool, Failure> {
        let boots = self.cluster.boots(node);
        // Its turns begin with its program (`temper_host::program`).
        let program = self.programs.get(&node);
        if !program.is_some_and(|program| program.boots == boots && program.keeps_the_pointers()) {
            return Ok(false);
        }
        let mono_ms = self.cluster.mono_ms(node);
        let life = self
            .pointers
            .entry(node)
            .or_insert_with(|| PointersOfALife::of(boots, mono_ms));
        if life.boots != boots {
            *life = PointersOfALife::of(boots, mono_ms);
            self.node_calls.retain(|_, (on, _)| *on != node);
        }
        let replies = std::mem::take(&mut self.node_replies);
        let (now, others): (Vec<_>, Vec<_>) = replies.into_iter().partition(|(on, ..)| *on == node);
        self.node_replies = others;
        let Some(mut life) = self.pointers.remove(&node) else {
            return Ok(false);
        };
        for (_, of, reply) in now {
            if of == boots {
                self.log_pointers(node, || {
                    format!("ask heard, {}", if reply.is_some() { "a reply" } else { "no reply" })
                });
                life.turns.heard(reply);
            }
        }
        let went = self.a_nodes_turn_goes_on(node, &mut life, scenario);
        // What the turn's work did may have ended this life, and the next starts over, its asks with it.
        if self.cluster.boots(node) == life.boots {
            self.pointers.insert(node, life);
        } else {
            self.node_calls.retain(|_, (on, _)| *on != node);
        }
        went
    }
    /// A node's pointer reader begins each read it was asked once it is free, makes it then, and is busy for as long as
    /// that read's requests take, each behind the node's requests already out, as serve's reader thread does.
    fn the_reader_goes_on(&mut self, node: u64, life: &mut PointersOfALife) {
        let Some(now_ms) = self.wall_on(node) else {
            return;
        };
        while life.reader_busy_ms <= self.cluster.mono_ms(node) {
            let Some(read) = life.reads_asked.pop_front() else {
                return;
            };
            let reader = std::cell::Cell::new(0);
            let reads = OnThisNode {
                cluster: &self.cluster,
                node,
                now_ms,
                looking: None,
                trips: Some(&reader),
            };
            let answer = read.made(&FactsOf(&reads));
            let took_ms = self.store_trips_ms(reader.get());
            let trips = reader.get();
            life.reader_busy_ms = self.cluster.mono_ms(node).saturating_add(took_ms);
            if took_ms > 0 {
                self.reader_reads = self.reader_reads.saturating_add(1);
            }
            life.reads_out.push_back((life.reader_busy_ms, answer));
            self.log_pointers(node, || format!("store read begun: {trips} trips, {took_ms} ms"));
        }
    }
    fn a_nodes_turn_goes_on(
        &mut self,
        node: u64,
        life: &mut PointersOfALife,
        scenario: &mut impl Scenario,
    ) -> Result<bool, Failure> {
        self.the_reader_goes_on(node, life);
        let mut did = false;
        if !life.turns.is_turning() {
            // A turn whose last ask has just been heard, with nothing left, ends now, and the next begins
            // `POINTER_TURN_EVERY` from here, as serve's driver waits that long once its turn returns.
            if life.turn_open {
                life.turn_open = false;
                let wait_ms = if life.turns.has_heard() {
                    0
                } else {
                    PointerTurns::every_ms()
                };
                life.next_turn_ms = self.cluster.mono_ms(node).saturating_add(wait_ms);
                return Ok(false);
            }
            // A turn under way goes on and hears its asks' replies; a held node begins no next one (`hold_pointer_turns`).
            if self.cluster.mono_ms(node) < life.next_turn_ms || self.turns_held_on(node) {
                return Ok(false);
            }
            // A node with no process takes no turn.
            let Some(now_ms) = self.wall_on(node) else {
                return Ok(false);
            };
            life.turn_open = true;
            let board = self.cluster.board_rows(node);
            // What the node's reader has made by now, which this turn takes up.
            while life
                .reads_out
                .front()
                .is_some_and(|(due, _)| *due <= self.cluster.mono_ms(node))
            {
                if let Some((_, answer)) = life.reads_out.pop_front() {
                    life.turns.store_read(answer);
                }
            }
            life.trips.set(0);
            let facts = OnThisNode {
                cluster: &self.cluster,
                node,
                now_ms,
                looking: Some(&life.looking),
                trips: Some(&life.trips),
            };
            let begun = life.turns.begin(&board, &FactsOf(&facts));
            begun.map_err(|why| self.failure(format!("a node's pointers: {why:?}")))?;
            if life.turns.is_turning() {
                let kinds: Vec<String> = board
                    .iter()
                    .map(|(key, _)| String::from_utf8_lossy(key).chars().take(8).collect())
                    .collect();
                self.log_pointers(node, || format!("turn begins on board {kinds:?}"));
            }
            // The reads of the store the turn asked go to the node's reader as soon as the turn begins, off the turn.
            life.reads_asked.extend(life.turns.store_reads());
            self.the_reader_goes_on(node, life);
            // The turn's reads of the store held its thread for their trips before any of its work went out.
            let reading_ms = self.store_trips_ms(life.trips.get());
            life.reading_until_ms = self.cluster.mono_ms(node).saturating_add(reading_ms);
            if life.turns.moves_a_row() {
                self.between_a_turn_and_its_work(node, scenario)?;
                if !self.in_life(node, life.boots) {
                    return Ok(true);
                }
            }
        }
        // A turn's work goes out once its reads are done.
        if self.cluster.mono_ms(node) < life.reading_until_ms {
            return Ok(did);
        }
        while let Some(one) = life.turns.next_work() {
            did = true;
            self.log_pointers(node, || match &one {
                NodeWork::Put { key, .. } => format!(
                    "put {}",
                    String::from_utf8_lossy(key).chars().take(8).collect::<String>()
                ),
                NodeWork::Remove { key } => format!(
                    "remove {}",
                    String::from_utf8_lossy(key).chars().take(8).collect::<String>()
                ),
                NodeWork::LoadToRead { .. } => "load to read".to_owned(),
                NodeWork::Ask { actor, .. } => format!("ask {actor}"),
            });
            match one {
                NodeWork::Put { key, value } => self.cluster.board_put(node, &key, &value),
                NodeWork::Remove { key } => {
                    self.led_to.taken_off((node, life.boots), &key);
                    self.cluster.board_remove(node, &key);
                }
                NodeWork::LoadToRead { actor } => self.take(Step::LoadToRead(node, actor), scenario)?,
                NodeWork::Ask { actor, body, .. } => {
                    self.next_call += 1;
                    self.node_calls.insert(self.next_call, (node, life.boots));
                    self.led_to
                        .asked_by_its_node((node, life.boots), &actor, self.next_call);
                    let step = self.node_ask(node, self.next_call, (actor, body));
                    self.take(step, scenario)?;
                }
            }
            // A step of this work may end the node's life (an exit, or a death in a step), and a process that has ended
            // does no more of it.
            if !self.in_life(node, life.boots) {
                return Ok(true);
            }
        }
        if !life.turns.is_turning() {
            life.turn_open = false;
            let wait_ms = if life.turns.has_heard() {
                0
            } else {
                PointerTurns::every_ms()
            };
            life.next_turn_ms = self.cluster.mono_ms(node).saturating_add(wait_ms);
            if did {
                self.log_pointers(node, || "turn ends".to_owned());
            }
        }
        Ok(did)
    }
    /// Each node up and not stalled moves its outside work along, and what that asks are steps of their own, which
    /// themselves let it move again. A node that is down has none, and a node that boots starts with none.
    fn outside_turns(&mut self, scenario: &mut impl Scenario) -> Result<(), Failure> {
        let Some(outside) = self.options.outside.clone() else {
            return Ok(());
        };
        if self.taking_outside_turns {
            return Ok(());
        }
        self.taking_outside_turns = true;
        let went = self.outside_turns_of(&outside, scenario);
        self.taking_outside_turns = false;
        went
    }
    fn outside_turns_of(&mut self, outside: &OutsideWork, scenario: &mut impl Scenario) -> Result<(), Failure> {
        loop {
            // A node's outside work is its life's: it ends with the node, and a node that came back since its work began,
            // within one step, starts a fresh one, as a process's work dies with it.
            for node in self.options.nodes.clone() {
                if !self.cluster.booted(node) || self.outside_work.life(node) != Some(self.cluster.boots(node)) {
                    self.outside_work.node_down(node);
                }
            }
            // A node's outside work begins once its program runs it off its handlers (`temper_host::program`), as serve's
            // does, under the life that life's program drew: its jitter is drawn under it, as serve's under the one it
            // drew once `Node::start` returned.
            for node in self.options.nodes.clone() {
                let life = self
                    .programs
                    .get(&node)
                    .filter(|program| program.boots == self.cluster.boots(node))
                    .and_then(|program| program.life);
                if self.cluster.booted(node)
                    && self.runs_off_handlers(node)
                    && !self.outside_work.has_begun(node, self.cluster.boots(node))
                    && let Some(life) = life
                {
                    let finding = match (self.found.get(&node), &self.options.store, &self.modules_store) {
                        (Some(found), Some(store), Some(modules)) => {
                            let found_in = FoundIn {
                                store: store.clone(),
                                modules: *modules,
                            };
                            Some((found_in, found.clone()))
                        }
                        _ => None,
                    };
                    let bundles = match (self.found.get(&node), &self.options.store) {
                        (Some(found), Some(store)) => Some((found.clone(), store.clone())),
                        _ => None,
                    };
                    let vault = self.vault(node);
                    let reach = node_work::Reach {
                        world: &outside.world,
                        apps: &self.outside_apps,
                        modules: &self.options.modules,
                        api_names: &self.api_hosts,
                        caps: self.caps,
                        finding,
                        bundles,
                        vault,
                        life: (self.root_key(), life),
                        grants: self.grants.get(&node).cloned().unwrap_or_default(),
                    };
                    self.outside_work.begin((node, self.cluster.boots(node)), &reach);
                }
            }
            // What a step took up comes before what it committed, as a start ends before any commit under its epoch.
            for (node, actor, epoch) in std::mem::take(&mut self.taken_up_heard) {
                if self.cluster.booted(node) {
                    self.outside_work.pointed(node, &self.cluster.board_rows(node));
                    self.outside_work.took_up(node, &actor, epoch);
                }
            }
            for (node, actor, epoch) in std::mem::take(&mut self.confirmed_heard) {
                if self.cluster.booted(node) {
                    // A commit is heard under the pointers its node's board names now, as serve's turn tells its work
                    // its board before the commit it confirmed.
                    self.outside_work.pointed(node, &self.cluster.board_rows(node));
                    self.outside_work.heard(node, &actor, epoch);
                }
            }
            let mut asked = vec![];
            let mut listed_any = false;
            for node in self.options.nodes.clone() {
                // A node's outside work begins once its program runs it off its handlers (`temper_host::program`).
                if self.cluster.booted(node) && !self.cluster.paused(node) && self.runs_off_handlers(node) {
                    // What the node's work reads of time itself is its node's clock, as anything a node runs reads. A
                    // node with no clock now has no process, so its work takes no turn, as its program takes none.
                    let Some(wall_ms) = self.wall_on(node) else {
                        continue;
                    };
                    let mono_ms = self.cluster.mono_ms(node);
                    // Every app this node's board says it serves has its index's passes here, which pass while this node
                    // holds the index, as serve's turns hear.
                    let board = self.cluster.board_rows(node);
                    self.outside_work.pointed(node, &board);
                    let served = served_on_board(&board);
                    self.outside_work.serves(node, served.into_iter().map(|app| app.actors));
                    let (cluster, work) = (&self.cluster, &mut self.outside_work);
                    let asks = cluster.on_its_clock(node, || work.turn(node, (cluster.elapsed_ms(), mono_ms, wall_ms)));
                    asked.extend(asks.into_iter().map(|ask| (node, ask)));
                    // What the work said to keep loaded reaches the node's engine as `Node::keep_loaded` sends it there.
                    let said = self.outside_work.said(node);
                    self.node_said.extend(said.into_iter().map(|line| (node, line)));
                    for (actor, keep) in self.outside_work.kept(node) {
                        let step = if keep {
                            Step::Pin(node, actor)
                        } else {
                            Step::Unpin(node, actor)
                        };
                        self.take_alone(step, scenario)?;
                    }
                    // A listing of the store it asked for is answered from the bucket as this node reads it, as its
                    // pointers' facts read it (`temper_host::node_task::files_for_named_index`), for its next turn to take.
                    for (ticket, index, under) in self.outside_work.listings_asked(node) {
                        let facts = OnThisNode {
                            cluster: &self.cluster,
                            node,
                            now_ms: wall_ms,
                            looking: None,
                            trips: None,
                        };
                        let found = node_task::files_for_named_index(&facts, &index, &under);
                        self.outside_work.listed(node, ticket, found);
                        listed_any = true;
                    }
                }
            }
            self.note_late_answers();
            if asked.is_empty() && !listed_any {
                return Ok(());
            }
            for (node, asking) in asked {
                let call = self.next_call + 1;
                self.outside_work.asked(call, node, asking.ticket);
                let request = Request {
                    actor: asking.actor,
                    body: asking.body,
                };
                // Its asker is also a caller, whose events a scenario hears as a request's.
                let step = self.send_step(node, call, request);
                self.take_alone(step, scenario)?;
            }
        }
    }
    /// What this step asks of the bucket, if it is a request reaching it and this run counts them.
    fn count_bucket_work(&mut self, step: &Step) {
        let Step::Apply(id) = step else { return };
        if !self.options.count_bucket {
            return;
        }
        let Some((_, operation, _)) = self.cluster.operations().find(|(other, ..)| other == id) else {
            return;
        };
        let mut work = BucketWork::default();
        match operation {
            Operation::Get { key } => {
                let stored = self.cluster.stored_objects(key).find(|(other, _)| *other == key);
                work.gets = 1;
                work.bytes_read = stored.map_or(0, |(_, bytes)| bytes.len() as u64);
            }
            Operation::List { .. } => work.lists = 1,
            Operation::Put { bytes, .. } => {
                work.puts = 1;
                work.bytes_written = bytes.len() as u64;
            }
            Operation::Delete { .. } => work.deletes = 1,
        }
        let key = operation.key().to_owned();
        let counted = self.bucket_work.entry(key).or_default();
        *counted = counted.and(work);
    }
    fn take_alone(&mut self, step: Step, scenario: &mut impl Scenario) -> Result<(), Failure> {
        let step = self.crash_as_planted(step);
        if self.crosses(&step) {
            return Err(self.failure(format!("{step:?} crossed a partition")));
        }
        // A caller's request handler's asks, and not a start's listing of the cluster's log, which is its node's own.
        if let Step::Drop(id @ IoId::Listing(_)) | Step::Lose(id @ IoId::Listing(_)) = &step
            && !self.own_listings.contains(id)
        {
            self.ingress_asks_lost += 1;
        }
        self.watch_before(&step).map_err(|message| self.failure(message))?;
        let seen = step.clone();
        // A node the roll stops at its turn is no fault's doing, and nor is a stopped node's own exit.
        let exits_own = matches!(step, Step::Crash(n) if self.exiting_now == Some(n));
        let rolls_own = matches!(step, Step::Crash(n) if self.roll_is_stopping(n));
        let harms_before = self.cluster.landed.len();
        self.note_step(&step);
        self.keep_step(&step);
        self.trace.absorb(&step);
        self.transitions += 1;
        if self.transitions.is_multiple_of(PROGRESS_EVERY) {
            eprintln!(
                "progress: transition {} at {} simulated ms",
                self.transitions,
                self.cluster.elapsed_ms()
            );
        }
        let up = self.options.nodes.iter().copied().filter(|n| self.cluster.booted(*n));
        let up: Vec<u64> = up.collect();
        let before = recording::before_step(&step, &self.cluster);
        let transactions = self.runs.before_step(&step, &self.cluster, self.options.plant);
        self.count_bucket_work(&step);
        // What a fault the harness keeps no harm for will have done is read from the harness as the step leaves it.
        let seen_fault = self.seen_fault.take().filter(|(fault, _)| *fault == step);
        let answers_before = match &seen_fault {
            Some((Step::NetBreak(from, to), _)) => self.answers_on((*from, *to)),
            _ => 0,
        };
        let slow_trip = self.slow.contains(&FaultKind::SlowStore)
            && matches!(&step, Step::Apply(id @ IoId::Storage(_))
                if self.cluster.operations().any(|(of, op, _)| of == *id && matches!(op, Operation::Put { .. })));
        if let Step::Boot(node) = &step {
            self.scripted_down.remove(node);
        }
        let ran = self.cluster.step(step);
        if let Step::NetBreak(from, to) = &seen
            && self.lose_after_break.take() == Some((*from, *to))
        {
            let broken: Vec<u64> = self
                .cluster
                .net_fault_steps()
                .into_iter()
                .filter_map(|s| match s {
                    Step::NetLose(frame)
                        if self
                            .cluster
                            .net
                            .frames
                            .get(&frame)
                            .is_some_and(|f| f.link == (*from, *to)) =>
                    {
                        Some(frame)
                    }
                    _ => None,
                })
                .collect();
            if !broken.is_empty() {
                let frame = broken[self.fault.choose(broken.len())];
                self.later.push((self.cluster.elapsed_ms(), Step::NetLose(frame)));
            }
        }
        if let Some(work) = &self.options.outside {
            work.world.tell_time(self.cluster.elapsed_ms());
        }
        if let Some(at) = &self.options.vault {
            at.world.tell_time(self.cluster.elapsed_ms());
        }
        self.deaths += up.into_iter().filter(|n| !self.cluster.booted(*n)).count() as u64;
        let outputs = self.cluster.take_outputs();
        for output in &outputs {
            // A wake's times are telemetry's, which nothing decides by, so the run's trace is what it was without them.
            if let (node, Output::Engine(EngineOutput::Woke { activation, times })) = output {
                self.woken.entry(*node).or_default().woke(&activation.actor, *times);
                continue;
            }
            self.trace.absorb(output);
            // A commit its node confirmed is a file that node knows of, whether or not its program runs yet, as a
            // production node's events thread marks it (`Node::start`'s `hear_events`).
            if let (_, Output::Engine(EngineOutput::Confirmed { activation, .. })) = output {
                self.listed_on(activation.holder, &activation.actor, true);
            }
            // A node hears the commits it confirms only once its program has begun to run off its handlers, as a
            // production node's does after its start: one confirmed before then is told to no one.
            if let (
                node,
                Output::Engine(EngineOutput::Confirmed {
                    activation,
                    notes,
                    times,
                    ..
                }),
            ) = output
                && self.runs_off_handlers(*node)
            {
                // Each move it noted, as serve's node writes it for its collector (`tell_the_collector`), said here so a
                // scenario reads what the node told: at the node's wall clock as it heard the confirmation.
                let mut told = Vec::new();
                if let Some(now_ms) = self.wall_on(*node) {
                    temper_host::told::tell_moves(&activation.actor, notes, (*times, now_ms), |view| {
                        told.push(view.to_string())
                    });
                }
                self.node_said.extend(told.into_iter().map(|line| (*node, line)));
                self.confirmed_heard
                    .push((*node, activation.actor.clone(), activation.epoch));
                self.grants_commits.push((*node, activation.actor.clone()));
                self.news.push(Event::CommitConfirmed {
                    node: *node,
                    actor: scenario_name(&activation.actor),
                });
            }
            // A start that ended well, as serve's node tells its work off any handler (`TakenUp`): told only once that
            // work has begun, as a commit is.
            if let (
                node,
                Output::Engine(EngineOutput::StartEnded {
                    activation,
                    ended: Ok(_),
                }),
            ) = output
                && self.runs_off_handlers(*node)
            {
                self.taken_up_heard
                    .push((*node, activation.actor.clone(), activation.epoch));
            }
        }
        self.runs.after_step(&outputs, &self.cluster);
        // The trace check speaks first: whatever else this step broke, what it did is judged.
        self.check_trace(&seen, before, &outputs)
            .map_err(|message| self.failure(message))?;
        ran.map_err(|message| self.failure(message))?;
        self.note_damage(&seen).map_err(|message| self.failure(message))?;
        self.note_refusals();
        // An exit's crash is its process's own end, so the harness's records of it, the last on its list, go: no reader
        // of harm counts them, and what an earlier step left still reaches `fired`. The roll's own stop skips to the end.
        if exits_own {
            self.cluster.landed.truncate(harms_before);
        } else if rolls_own {
            self.landed_seen = self.cluster.landed.len();
        }
        self.note_landed();
        if let Some((fault, kind)) = seen_fault {
            self.note_seen_fault(&fault, kind, answers_before);
        }
        self.note_lasting_bites(&seen, slow_trip);
        self.advance_roll();
        let mut events = transactions;
        events.extend(outputs.into_iter().flat_map(|(node, output)| self.event(node, output)));
        events.extend(self.callers_gone());
        events.extend(self.asks_out_of_time());
        self.note_overdue();
        events.append(&mut self.news);
        events.extend(self.kit.take_events());
        for event in &events {
            match event {
                Event::Answered { .. } if self.partition.is_none() && self.sustained.partitions_healed > 0 => {
                    self.sustained.answered_after_heal += 1;
                }
                Event::Finished { node, .. } if self.freed.contains(node) => {
                    self.sustained.finished_after_free += 1;
                }
                Event::RestoreBegan { actor, .. } => self.led_to.taken_up(&runtime_name(actor), &self.asked_of),
                _ => {}
            }
        }
        self.watch_after(&seen, &events)
            .map_err(|message| self.failure(message))?;
        let checked = self.check(&events, scenario);
        checked.map_err(|message| self.failure(message))?;
        let still_going = scenario.installing(&self.world());
        self.watch_install_ended(still_going);
        self.start_turns(scenario)
    }
    /// Each node's program as it starts, as `temper-serve` runs it (`temper_host::program`): its pointer turns begin, its
    /// first start asks the cluster's log through the log's request handler (S-CLUSTER-02), the grants of the apps it was started
    /// with are asked, and then its outside work begins with its hearing of commits. Each listing and each ask it makes is
    /// a step, as an actor listing and a node's ask are.
    fn start_turns(&mut self, scenario: &mut impl Scenario) -> Result<(), Failure> {
        if self.in_start_turn {
            return Ok(());
        }
        self.in_start_turn = true;
        let went = self
            .a_program_turn_on_each_node(scenario)
            .and_then(|()| self.held_requests_turn(scenario));
        self.in_start_turn = false;
        went
    }
    fn a_program_turn_on_each_node(&mut self, scenario: &mut impl Scenario) -> Result<(), Failure> {
        let out: Vec<(IoId, (u64, u64, u64, String))> =
            self.program_listings.iter().map(|(id, on)| (*id, on.clone())).collect();
        for (id, (node, life, ticket, actor)) in out {
            if !self.cluster.booted(node) || self.cluster.boots(node) != life {
                self.program_listings.remove(&id);
                continue;
            }
            if let Some(has_files) = self.cluster.listing_ended(id) {
                self.program_listings.remove(&id);
                if let Some(any) = has_files {
                    self.listed_on(id.process(), &actor, any);
                }
                if let Some(program) = self.programs.get(&node) {
                    program.listed(ticket, has_files);
                }
            }
        }
        // A node's program begins as its node starts, lease or none, as serve begins it once `Node::start` returns.
        for node in self.up() {
            let boots = self.cluster.boots(node);
            self.program_of_this_life(node);
            // A node that lost its process in an earlier node's turn takes none.
            let Some(wall_ms) = self.wall_on(node) else {
                continue;
            };
            let mono_ms = self.cluster.mono_ms(node);
            let Some(asked) = self
                .programs
                .get_mut(&node)
                .map(|program| program.turn(wall_ms, mono_ms))
            else {
                continue;
            };
            // A step of this turn may end the node's life (an exit, or a death in a step), and a process that has ended
            // lists and asks nothing more.
            for (ticket, actor) in asked.to_list {
                if !self.in_life(node, boots) {
                    break;
                }
                let Some(process) = self.cluster.engine(node).map(|engine| engine.node().process()) else {
                    continue;
                };
                // As a node's program asks `Node::has_files` in production, which lists no actor its life has seen a
                // file of.
                if self.seen_files_of(process, &actor) {
                    if let Some(program) = self.programs.get(&node) {
                        program.listed(ticket, Some(true));
                    }
                    continue;
                }
                self.ingress_asks += 1;
                let sequence = self.ingress_asks;
                let id = IoId::Listing(RequestId { process, sequence });
                self.program_listings.insert(id, (node, boots, ticket, actor.clone()));
                self.own_listings.insert(id);
                self.take(Step::ListFiles { node, sequence, actor }, scenario)?;
            }
            for ask in asked.to_ask {
                if !self.in_life(node, boots) {
                    break;
                }
                self.next_call += 1;
                self.program_calls.insert(self.next_call, (node, boots, ask.ticket));
                let step = self.node_ask(node, self.next_call, (runtime_name(&ask.actor), ask.body));
                self.take(step, scenario)?;
            }
        }
        self.a_grants_turn_on_each_node(scenario)
    }
    /// This node's program for the life it is in, begun if it has not begun yet, as a node's program begins with its life.
    fn program_of_this_life(&mut self, node: u64) {
        let boots = self.cluster.boots(node);
        if self.programs.get(&node).is_none_or(|program| program.boots != boots) {
            let followed = self.grants.get(&node).map(NodeGrants::started).unwrap_or_default();
            let config = self.booted_on.get(&node).unwrap_or(&self.options.operator).clone();
            // The number its program draws as it begins, as serve draws its life once `Node::start` returns: none for a
            // node with no process, as it has no clock either.
            let life = self.wall_on(node).map(|_| self.a_life_drawn(node, boots));
            let program = node_work::ProgramOfALife::begins((boots, life), config, followed);
            self.programs.insert(node, program);
        }
    }
    /// What this node's callers are held until, for the life it is in: its program's start having ended.
    fn ready_of(&mut self, node: u64) -> Ready {
        self.program_of_this_life(node);
        self.programs
            .get(&node)
            .map_or_else(Ready::not_yet, node_work::ProgramOfALife::ready)
    }
    /// Each workload request a node's listener holds, looked at again at its node's time: one whose node is now ready
    /// goes on, as its node's listener hands it on, one whose deadline came first never ran and its caller hears so,
    /// and one whose node's life ended went with the connection. A stalled node's listener looks at nothing.
    fn held_requests_turn(&mut self, scenario: &mut impl Scenario) -> Result<(), Failure> {
        for mut one in std::mem::take(&mut self.held_requests) {
            let node = one.node;
            let lives = self.cluster.booted(node) && self.cluster.boots(node) == one.life;
            let ended = if lives {
                if self.cluster.paused(node) {
                    None
                } else {
                    one.held.look(self.cluster.mono_ms(node)).map(Some)
                }
            } else {
                Some(None)
            };
            match ended {
                None => self.held_requests.push(one),
                Some(Some(Held::Goes)) => {
                    let step = self.send_step(node, one.call, one.request);
                    self.take(step, scenario)?;
                }
                Some(held) => {
                    let Request { actor, body } = one.request;
                    self.told_while_held_as(one.call, node, (&actor, &body), held, scenario)?;
                }
            }
        }
        Ok(())
    }
    /// Whether this node's program has begun its outside work and its hearing of the commits it confirms, as a
    /// production node's does once its start has ended and its apps' grants have been asked.
    fn runs_off_handlers(&self, node: u64) -> bool {
        let boots = self.cluster.boots(node);
        self.programs
            .get(&node)
            .is_some_and(|program| program.boots == boots && program.runs_off_handlers())
    }
    /// A node is about to boot. What this life holds of each app whose policy reads a grant is its own, starts empty, and
    /// fills as it follows that app's control actor. With no such app, a life starts as every other does.
    fn a_life_follows_its_grants(&mut self, node: u64) {
        self.grant_calls.retain(|_, (on, ..)| *on != node);
        self.grant_replies.retain(|(on, ..)| *on != node);
        self.ingress_grant_asks.retain(|_, (on, ..)| *on != node);
        let asks = &self.ingress_grant_asks;
        self.ingress_grant_replies.retain(|call, _| asks.contains_key(call));
        self.grants_commits.retain(|(on, _)| *on != node);
        if !self.served.iter().any(|(_, bundle)| bundle.reads_grants()) && self.options.store.is_none() {
            return;
        }
        let mut held = NodeBundles::default();
        if let (Some(bundle), Ok(RunningScope::Actor(actor))) =
            (&self.options.bundle, mint_running(&runtime_name("the-one-app")))
        {
            held.hold(&actor.app(), bundle.clone());
        }
        let mut grants = if self.options.store.is_some() {
            NodeGrants::finding_others()
        } else {
            NodeGrants::new()
        };
        for (named, bundle) in &self.served {
            let Ok(RunningScope::Actor(actor)) = mint_running(named) else {
                continue;
            };
            let app = actor.app();
            held.hold(&app, grants.hold(&app, bundle.clone()));
        }
        for (named, stored, serving) in &self.options.stored_apps {
            if let Ok(RunningScope::Actor(actor)) = mint_running(named) {
                held.hold_stored(&actor.app(), stored, serving.clone());
            }
        }
        let mut held = Given::from(held)
            .under_caps(self.caps)
            .following_grants_by(grants.follower());
        self.found.remove(&node);
        if let Some(store) = self.options.store.clone() {
            let found = FoundBundles::default();
            held = held.finding_others_in(store).keeping_what_it_finds_in(found.clone());
            self.found.insert(node, found);
        }
        self.shells_grants.insert(node, Arc::new(grants.clone()));
        self.grants.insert(node, grants);
        self.cluster.start_node_with(node, Arc::new(held));
    }
    /// This node's own wall clock, skewed as its machine's is, which what a production node runs reads as
    /// `Node::now_ms`: its request handler, its start's asks, its following of grants and its pointer turns. It is the node's
    /// view's (`NodeView::wall_ms`), the one read of it. A node with no process has none, and nothing on it reads one.
    fn wall_on(&self, node: u64) -> Option<u64> {
        self.world().node(node).and_then(|view| view.wall_ms())
    }

    /// The span of this call's ask, if a request handler handed it on in a request's trace, said by its request handler's node now that it has
    /// ended, at that node's wall clock, with the stages of the latest wake of its actor there if it is the ask that wake
    /// is told under, as serve's request handler asks its node (`Node::woke`).
    fn tell_an_ask_in_a_trace(&mut self, call: u64) {
        let Some((node, actor, body, step, from_ms)) = self.asks_in_a_trace.remove(&call) else {
            return;
        };
        let Some(to_ms) = self.wall_on(node) else {
            return;
        };
        let woke = self
            .woken
            .get_mut(&node)
            .and_then(|woken| woken.told_within(&actor, (from_ms, to_ms)));
        let mut told = Vec::new();
        step.tell_the_ask(&body, (from_ms, to_ms), woke, |view| told.push(view.to_string()));
        if let Some(span) = step.traceparent().split('-').nth(2) {
            self.asks_told.insert((node, span.to_owned()), actor);
        }
        self.node_said.extend(told.into_iter().map(|line| (node, line)));
    }

    /// What this life of this node draws as its program begins, where serve draws its life from the randomness its
    /// process's I/O boundary gives (`temper_sdk::determinism::rand`): the run's seed's, a stream of its own for each life
    /// of each node, as the simulator gives every random draw at that boundary. No clock is read, so a life that begins at
    /// an earlier life's ms on its clock draws a number of its own (DST-FINDINGS 233).
    fn a_life_drawn(&self, node: u64, boots: u64) -> u64 {
        let mut drawn = Schedule::stream(self.seed, &format!("the life drawn by boot {boots} of node {node}"));
        u64::try_from(drawn.choose(usize::MAX)).unwrap_or(u64::MAX)
    }

    /// The root key's seed each node is configured with, as serve reads its `--root-key`: the run's, or else one of the
    /// run's own from its seed, since every node of serve has one.
    fn root_key(&self) -> temper_kernel::seal::KeyBytes {
        self.options
            .root_key
            .unwrap_or_else(|| temper_ir::hash::sha256(&self.seed.to_be_bytes()).0)
    }

    /// Each node's turn at following its apps' grants, as serve's program does (`temper_host::grants::NodeGrants`):
    /// what came of each ask; what each commit of a control actor it confirms asks again, as serve's `hear_grants` asks;
    /// what a machine left wanting, asked something with none adopted; each by the same steps as a caller's. Nothing asks on a clock alone (S-WORK-04, decision 177): what a caller asks
    /// is asked before at the shell (`before_a_request`, and production's request handler before an ask through it, `temper_host::intercept`).
    fn a_grants_turn_on_each_node(&mut self, scenario: &mut impl Scenario) -> Result<(), Failure> {
        if self.grants.is_empty() {
            self.grants_commits.clear();
            return Ok(());
        }
        for (node, ask, reply, (asked_ms, asked_at)) in std::mem::take(&mut self.grant_replies) {
            if let Some(grants) = self.grants.get(&node) {
                let (mono_ms, transition) = (self.cluster.mono_ms(node), self.cluster.transitions());
                grants.heard(&ask, reply.as_deref(), asked_ms);
                let life = self.cluster.boots(node);
                let (control, reply) = (ask.control, reply);
                self.grants_heard.push(GrantsHeard {
                    node,
                    life,
                    mono_ms,
                    transition,
                    asked: (asked_ms, asked_at),
                    control,
                    reply,
                });
            }
        }
        let mut asks: Vec<(u64, GrantsAsk)> = vec![];
        for (node, actor) in std::mem::take(&mut self.grants_commits) {
            let (Some(grants), Ok(running)) = (self.grants.get(&node), mint_running(&actor)) else {
                continue;
            };
            asks.extend(grants.on_commit(&running).into_iter().map(|ask| (node, ask)));
        }
        // What a machine left wanting, asked something with none of its app's grants adopted, as a node's program asks at
        // each turn of its pointers (DST-FINDINGS 161): an app the node found as it ran among them, looked for among the
        // actors it holds, each by the runtime's own name, as serve's program lists them.
        for (node, grants) in &self.grants {
            if let Some(now_ms) = self.wall_on(*node)
                && !self.cluster.paused(*node)
            {
                let facts = OnThisNode {
                    cluster: &self.cluster,
                    node: *node,
                    now_ms,
                    looking: None,
                    trips: None,
                };
                let held = || {
                    let held = FactsOf(&facts).held_under("");
                    held.iter().filter_map(|actor| mint_running(actor).ok()).collect()
                };
                let waiting = || {
                    let rows = facts.cluster.board_rows(facts.node);
                    waits_for_grants(&rows)
                        .filter_map(|name| mint_running(name).ok())
                        .collect()
                };
                let wanted = grants.wanted(self.cluster.mono_ms(*node), held, waiting);
                asks.extend(wanted.into_iter().map(|ask| (*node, ask)));
            }
        }
        for (node, ask) in asks {
            if !self.cluster.booted(node) {
                continue;
            }
            self.next_call += 1;
            let step = self.node_ask(node, self.next_call, (ask.control.clone(), ask.body.clone()));
            let sent = (self.cluster.mono_ms(node), self.cluster.transitions());
            self.grant_calls
                .insert(self.next_call, (node, self.cluster.boots(node), ask, sent));
            self.take(step, scenario)?;
        }
        Ok(())
    }
    /// The trace check (C-11): this step of the run, replayed through the copy of the protocol.
    fn check_trace(&mut self, taken: &Step, before: recording::Before, said: &[(u64, Output)]) -> Result<(), String> {
        let cluster = &self.cluster;
        let nodes_up = self
            .options
            .nodes
            .iter()
            .copied()
            .filter(|n| cluster.booted(*n))
            .collect();
        let steps = self.recording.steps_of(taken, before, said, nodes_up, cluster);
        for step in &steps {
            if self.options.keep_log {
                self.log.push(protocol_log::line_of(step));
            }
            if let ProtocolStep::ReadEpochRecord { read, found, .. } = step {
                self.epoch_reads.insert(*read, *found);
            }
            self.protocol.take_step(step).map_err(|illegal| illegal.to_string())?;
            self.plant_after(step)?;
        }
        Ok(())
    }
    /// A plant's steps after an actual one. Only its last step may be refused, by the rule the plant is
    /// about: the steps before it are what make it illegal, and must all be legal themselves. A plant
    /// that all went through ends the run there, so nothing later can pass for catching it.
    fn plant_after(&mut self, step: &ProtocolStep) -> Result<(), String> {
        let planted = match self.options.plant_illegal_steps {
            Some(plant) if !self.plant_fired => plant(step),
            _ => vec![],
        };
        if planted.is_empty() {
            return Ok(());
        }
        self.plant_fired = true;
        let last = planted.len() - 1;
        for (at, illegal) in planted.iter().enumerate() {
            self.protocol.take_step(illegal).map_err(|refused| {
                if at == last {
                    format!("{LAST_PLANTED_STEP}: {refused}")
                } else {
                    format!("planted step {at} of {last}, before the last: {refused}")
                }
            })?;
        }
        Err(PLANTED_STEPS_WENT_THROUGH.to_owned())
    }
    fn check(&mut self, events: &[Event], scenario: &mut impl Scenario) -> Result<(), String> {
        let world = World {
            cluster: &self.cluster,
            nodes: &self.options.nodes,
            starts: &self.starts,
            programs: &self.programs,
            fired: &self.fired,
            fired_in_recovery: self.cluster.landed.iter().filter(|record| record.recovering).count() as u64,
            disks_damaged: &self.disks_damaged,
            reads_failing: &self.reads_failing,
            panics: &self.cluster.panics,
            seam: self.options.seam,
            outside: self.options.outside.as_ref().map(|work| &work.world),
            kernel_commit: self.kernel_commit.as_ref(),
            vault: self.options.vault.as_ref(),
            root_key: self.options.root_key,
            vaults: &self.vaults,
            connections_cut: self.cut_now(),
            grants_heard: &self.grants_heard,
            passed_waits: &self.passed_waits,
            waits_met: self.waits_met,
            intercepted_requests: &self.intercepted_requests,
            actor_listings: &self.actor_listings,
        };
        // The library judges every event of every run, a damaged disk's included: it reads no rows from a node
        // whose disk was damaged, and the rest of what that node and every other does is held to every property.
        // The library decides first, and a scenario still hears what the library judged: a backend it
        // holds must hear the same run, and what the scenario says of it comes second.
        for event in events {
            let verdict = self.assertions.hear_event(event, &world);
            let said = scenario.heard(event, &world);
            verdict?;
            said?;
        }
        let looks = (self.transitions as u64).is_multiple_of(self.options.steps_between_whole_looks);
        let verdict = if looks {
            self.assertions.hear_world(&world)
        } else {
            Ok(())
        };
        let said = world
            .nodes()
            .iter()
            .try_for_each(|node| scenario.in_node(node))
            .and_then(|()| scenario.across_nodes(&world));
        verdict?;
        said
    }
    /// What the asker of an ask a node made through `Node::ask` hears of how it ended: its reply, or none, as `Node::ask`
    /// reads a reply and anything else (`temper-serve`'s `reply_of`, and `AskFailed` for the outside work): the node's
    /// pointers, its outside work, its grants or its start. Says whether it was one of those that hears no event; the
    /// outside work's asker is also a caller, as a request's at the request handler is, whose event follows.
    fn tell_a_nodes_asker(&mut self, call: u64, reply: Option<Vec<u8>>) -> bool {
        if let Some((on, life)) = self.node_calls.remove(&call) {
            self.node_replies.push((on, life, reply));
            return true;
        }
        self.outside_work.answered(call, reply.as_deref());
        if let Some((on, life, ..)) = self.ingress_grant_asks.get(&call) {
            if *life == self.cluster.boots(*on) {
                self.ingress_grant_replies.insert(call, reply);
            }
            return true;
        }
        if let Some((on, life, ask, sent)) = self.grant_calls.remove(&call) {
            if life == self.cluster.boots(on) {
                self.grant_replies.push((on, ask, reply, sent));
            }
            return true;
        }
        if let Some((on, life, ticket)) = self.program_calls.remove(&call) {
            if life == self.cluster.boots(on)
                && let Some(program) = self.programs.get(&on)
            {
                program.replied(ticket, reply);
            }
            return true;
        }
        false
    }
    /// Each ask a node made through `Node::ask` whose asker has waited `ASK_HEARD_WITHIN_MS`, on its node's
    /// clock, with no end heard: it hears that a handler may have run, and an end that comes later reaches no one. The
    /// node's own timers due by now go first, as the core's budget for the ask runs out before its asker stops waiting.
    /// An asker whose node's life ended went with it. Its clock is read before the walk of its timers; both only read.
    fn asks_out_of_time(&mut self) -> Vec<Event> {
        let cluster = &self.cluster;
        self.asks_out
            .retain(|_, out| cluster.booted(out.node) && cluster.boots(out.node) == out.life);
        let (asks_out, asks_held) = (&self.asks_out, &mut self.asks_held);
        asks_held.retain(|call| asks_out.contains_key(call));
        self.asked_of.retain(|call, _| asks_out.contains_key(call));
        self.asks_broken.retain(|call| asks_out.contains_key(call));
        let out_of_time = |out: &AskOut| {
            waited_out(out.asked_at_ms, self.cluster.mono_ms(out.node)) && !self.its_timer_waits(out.node)
        };
        let due: Vec<(u64, AskOut)> = self
            .asks_out
            .iter()
            .filter(|(_, out)| out_of_time(out))
            .map(|(call, out)| (*call, *out))
            .collect();
        let mut events = vec![];
        for (call, out) in due {
            self.asks_out.remove(&call);
            self.asked_of.remove(&call);
            // A drawn break lost answers on their way to this asker while it was out, and it has heard nothing by its
            // limit: an ask's answer lost, landing as the base's did, at the limit.
            if self.asks_broken.remove(&call) && !self.asks_held.contains(&call) {
                self.land_seen(FaultKind::AskAnswerLost, out.node);
            }
            // The handler this ask waited on was held past its asker's limit, and its asker has now heard nothing by it.
            if self.asks_held.contains(&call) {
                self.unheard_by_their_limit.push(self.cluster.trace.len());
            }
            if self.asks_held.remove(&call) {
                self.land_seen(FaultKind::AskAnswerLost, out.node);
            }
            if self.tell_a_nodes_asker(call, None) {
                continue;
            }
            if let Some(Request { actor, body }) = self.calls.remove(&call) {
                events.push(Event::NotAnswered {
                    node: out.node,
                    call,
                    actor,
                    body,
                    may_have_run: true,
                    error: WAITED_OUT.to_owned(),
                    told: SendError::Unknown(WAITED_OUT.to_owned()),
                });
            }
        }
        events
    }
    /// A caller on a node that died hears nothing. The message may still have run.
    fn callers_gone(&mut self) -> Vec<Event> {
        let sends = &self.cluster.sends.sent;
        let gone: Vec<(u64, u64)> = self
            .calls
            .keys()
            .copied()
            .filter_map(|call| {
                let sent = sends.get(&call).filter(|sent| sent.sender_died)?;
                Some((call, sent.sender.map_or(0, |sender| sender.node)))
            })
            .collect();
        gone.into_iter()
            .filter_map(|(call, node)| {
                let Request { actor, body } = self.calls.remove(&call)?;
                Some(Event::NotAnswered {
                    node,
                    call,
                    actor,
                    body,
                    may_have_run: true,
                    error: "the caller's node died".to_owned(),
                    told: SendError::Unknown("the caller's node died".to_owned()),
                })
            })
            .collect()
    }
    fn event(&mut self, node: u64, output: Output) -> Option<Event> {
        let wake = wake_sent(&output);
        match output {
            Output::Finish { call, result } => {
                // An end that comes after its asker's limit reaches no one: that asker heard a handler may have run, and
                // its ask is gone, as `Node::ask` in production has dropped its waiter.
                let asked = self.asks_out.remove(&call).is_some();
                self.asked_of.remove(&call);
                self.asks_held.remove(&call);
                if !asked && !self.calls.contains_key(&call) {
                    return None;
                }
                if self.tell_a_nodes_asker(call, result.as_ref().ok().cloned()) {
                    return None;
                }
                self.tell_an_ask_in_a_trace(call);
                let Request { actor, body } = self.calls.remove(&call)?;
                Some(match result {
                    Ok(reply) => Event::Answered {
                        node,
                        call,
                        actor,
                        body,
                        reply,
                    },
                    Err(error) => {
                        if !matches!(error, SendError::Handler(_)) {
                            self.watch_told(node);
                        }
                        let may_have_run = matches!(error, SendError::Unknown(_));
                        Event::NotAnswered {
                            node,
                            call,
                            actor,
                            body,
                            may_have_run,
                            error: format!("{error:?}"),
                            told: error,
                        }
                    }
                })
            }
            Output::Engine(EngineOutput::StartEnded { activation, ended }) => {
                if let Some(starts) = self.starts.get_mut(&node) {
                    match &ended {
                        Ok(said) => starts.hook_said(&activation.actor, activation.epoch, said),
                        Err(error) => match store_said(Some(error.kind)) {
                            StoreSaid::Other => starts.hook_failed(&activation.actor, activation.epoch, &error.said),
                            said @ (StoreSaid::FileUnreadable | StoreSaid::DiskRefused) => {
                                starts.store_failed(&activation.actor, activation.epoch, said);
                            }
                        },
                    }
                }
                Some(Event::StartEnded {
                    node,
                    actor: scenario_name(&activation.actor),
                })
            }
            Output::Engine(EngineOutput::Notice(Notice::Failed { activation, reason })) => {
                if let Some(starts) = self.starts.get_mut(&node) {
                    starts.store_failed(&activation.actor, activation.epoch, store_said(Some(reason.kind)));
                }
                Some(Event::StoreFailed {
                    node,
                    actor: scenario_name(&activation.actor),
                })
            }
            Output::Engine(EngineOutput::Work(Work::Start {
                activation, message, ..
            })) => {
                self.handlers += 1;
                self.nodes_that_ran.insert(node);
                self.bodies
                    .insert((node, activation.actor.clone(), message.id), message.body.clone());
                Some(Event::Started {
                    node,
                    actor: scenario_name(&activation.actor),
                    epoch: activation.epoch,
                    body: message.body,
                })
            }
            Output::Engine(EngineOutput::Work(Work::StartTimer { work, activation, .. })) => {
                let firing = self.cluster.firing_of(node, work)?;
                let set = !self.runs.a_failed_run_left(&activation.actor, firing);
                Some(Event::TimerStarted {
                    node,
                    actor: scenario_name(&activation.actor),
                    timer: firing.name.clone(),
                    set,
                })
            }
            Output::Engine(EngineOutput::Held {
                activation,
                ticket,
                message,
                ..
            }) => {
                let body = message.and_then(|m| self.bodies.get(&(node, activation.actor.clone(), m)).cloned());
                // A ticket is the process's number, so one left by the boot before it may have this one's.
                self.tickets.remove(&(node, ticket));
                if let Some(body) = &body {
                    self.tickets.insert((node, ticket), body.clone());
                }
                let owner = self.cluster.owner_of(&activation.actor);
                let replaced = owner.is_some_and(|owner| owner.epoch > activation.epoch);
                Some(Event::Finished {
                    node,
                    actor: scenario_name(&activation.actor),
                    epoch: activation.epoch,
                    body,
                    replaced,
                })
            }
            Output::Engine(EngineOutput::Owner(Effect::Release {
                check,
                activation,
                replies,
            })) => {
                let found = self.epoch_reads.remove(&recording::read_id(check)).flatten();
                self.news.push(Event::OutcomesLeft {
                    node,
                    actor: scenario_name(&activation.actor),
                    count: replies.len(),
                });
                let requests = replies
                    .iter()
                    .filter_map(|ticket| self.tickets.remove(&(node, *ticket)));
                Some(Event::Released {
                    requests: requests.collect(),
                    found_own: found.is_some_and(|found| recording::is_own_record(found, &activation)),
                    node,
                    epoch: activation.epoch,
                    actor: scenario_name(&activation.actor),
                })
            }
            Output::Engine(EngineOutput::Owner(Effect::Restore(activation))) => Some(Event::RestoreBegan {
                node,
                actor: scenario_name(&activation.actor),
                epoch: activation.epoch,
            }),
            Output::Engine(EngineOutput::Notice(Notice::Installed { activation, .. })) => {
                let restored = self.cluster.restored_rows.iter();
                let at = restored.into_iter().position(|(of, _)| *of == activation);
                let rows = at.map(|at| self.cluster.restored_rows.remove(at).1);
                Some(Event::Restored {
                    node,
                    actor: scenario_name(&activation.actor),
                    epoch: activation.epoch,
                    rows: rows.unwrap_or_default(),
                })
            }
            Output::Engine(EngineOutput::Deliver { from, message }) => Some(Event::SendLeft {
                node,
                from: scenario_name(&from),
                to: scenario_name(&message.to),
                id: message.id,
            }),
            Output::Transmit { peer, .. } => Some(match wake {
                Some((actor, entry)) => Event::WakeSent {
                    from: node,
                    to: peer,
                    actor: scenario_name(&actor),
                    entry,
                },
                None => Event::Transmitted { from: node, to: peer },
            }),
            Output::Open { peer, .. } => Some(Event::ConnectionAsked { from: node, to: peer }),
            Output::Engine(EngineOutput::Owner(Effect::HandedOff(activation))) => {
                self.watch_handed_off(node);
                Some(Event::HandedOff {
                    node,
                    actor: scenario_name(&activation.actor),
                })
            }
            Output::Engine(EngineOutput::Owner(Effect::Evicted(activation))) => Some(Event::Unloaded {
                node,
                actor: scenario_name(&activation.actor),
            }),
            Output::Engine(EngineOutput::Owner(Effect::Stopped(reason))) => {
                self.exiting.insert((node, self.cluster.boots(node)));
                Some(Event::Stopped { node, reason })
            }
            other => {
                self.kit.heard(node, &other);
                None
            }
        }
    }
}
