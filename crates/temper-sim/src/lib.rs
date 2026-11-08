//! One seeded scheduler over the pinned runtime's real engine and its simulated bucket, disk and
//! network. Several whole nodes run in one thread, each with its own skewable clock, and each step
//! is one transition: a handler polled, a file uploaded, a frame carried, a fault.
//!
//! The same seed on the same commit gives the same steps and the same outputs, so the same hash. A
//! run takes faults from its seed while it runs, and goes for a node in its own recovery. It never
//! switches them off, unless a scenario that has seen a run through asks for a last look with
//! [`Sim::quiet`]. A scenario's checks run on every transition, inside each node. What a fault did is what the harness saw it do, read from
//! the harness, so a fault that changed nothing does not count. See `AGENTS.md`, "What DST means".
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Debug, Write};

pub use temper_host::Hosted;
use temper_kernel::{ActorMachine, Row};
pub use temperd_dst::exec::JobKind;
use temperd_dst::exec::{ExecTuning, Op};
use temperd_dst::messaging::MessagingTuning;
use temperd_dst::replay::parse_file_key;
use temperd_dst::{Cluster, Harm, Tuning, stream_seed};
pub use temperd_dst::{IoId, Schedule, Step};
use temperd_execution::actor::Actor;
use temperd_execution::engine::{Engine, Output as EngineOutput, Work};
use temperd_messaging::SendError;
use temperd_messaging::router::Output;
use temperd_ownership::store::Operation;
use temperd_ownership::{Effect, Timing};
use temperd_storage::node::Notice;

/// A frame held back waits at least this long.
const DELAYED_MS: u64 = 200;
/// How far a skew puts one wall clock from the others, either way.
const WIDEST_SKEW_MS: u64 = 4_000;
/// A scripted drive that takes more steps than this has wedged.
const DRIVE_STEPS: usize = 20_000;
/// A fault's weight counts against this, per transition.
const FAULT_ODDS: u32 = 10_000;
/// While a holder stalls, time moves far more than usual and it wakes far less, so that it is often
/// replaced before it wakes.
const STALLED_ADVANCE: u32 = 3_000;
const STALLED_RESUME: u32 = 60;
/// How long a move through time goes before leases get a look.
const TICK_MS: u64 = 1_000;
/// While a fault with a length runs, time moves by a part of a lease this many transitions apart, with
/// timers looked at far more than usual, so that it lasts in time and leases keep being renewed.
const PACE_TRANSITIONS: usize = 40;
const PACED_TIMER: u32 = 3_000;
/// How many leases a network split lasts, a full disk and a disk that loses its syncs: this, and up to
/// as long again. A restart ends none of them.
const SPLIT_LEASES: u64 = 2;
const DISK_FULL_LEASES: u64 = 1;
const LOST_SYNCS_LEASES: u64 = 2;
/// The most steps a node with its clock ahead gets to make its claim on an actor mid-restore.
const CLAIM_STEPS: usize = 40;
/// How many leases pass once the faults have ended, so that every lease left behind has run out.
const QUIET_LEASES: u64 = 2;
/// How many small moves a creeping clock takes, a third of a lease each with a renewal between. Then it
/// reads other nodes' leases as lapsed, and it has kept its own.
const CREEPS: u64 = 4;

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
}
impl FaultKind {
    const ALL: [Self; 19] = [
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
    ];
    /// How likely this is against the scheduler's ordinary moves, which weigh 10,000.
    const fn weight(self) -> u32 {
        match self {
            Self::NodeLost | Self::Partition => 3,
            Self::CrashRestart | Self::TornWrite | Self::DiskFull => 6,
            Self::StalledHolder | Self::LostFsync | Self::ClockSkew => 8,
            Self::Takeover => 12,
            Self::MessageLost | Self::MessageDelayed | Self::StoreReplyLost => 30,
            Self::UploadCorrupted | Self::DiskError => 30,
            Self::DiskCorrupted => 8,
            Self::CrashBetweenWrites => 30,
            Self::CrashInCommit | Self::MessageDuplicated | Self::MessageReordered => 60,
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
            Self::MessageDelayed | Self::MessageDuplicated | Self::MessageReordered => 300,
            Self::CrashInCommit | Self::CrashBetweenWrites | Self::UploadCorrupted | Self::DiskError => 300,
        }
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
            Harm::Skewed => Self::ClockSkew,
        })
    }
}

/// A defect planted in the simulator, which its own checks must notice.
#[derive(Clone, Copy, Debug)]
pub enum Plant {
    /// Faults stop for good once a node has died, so none lands in its recovery.
    FaultsOffOnceANodeDied,
    /// No fault while any node is down, not serving yet or restoring an actor.
    FaultsOffThroughRecovery,
    /// No fault that has a target hits a node in its own recovery, though faults go on elsewhere.
    OwnRecoverySpared,
    /// A crash is only an error the machine meets, set up by this function. Nothing dies.
    CrashesReturnedAsErrors(fn()),
}

/// How often a kind of fault did harm, and how often that hit a node during its own recovery.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Landings {
    pub times: u64,
    pub in_recovery: u64,
}

/// How one run goes.
#[derive(Clone, Debug)]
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
    pub plant: Option<Plant>,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            nodes: vec![1, 2, 3],
            steps: 1_500,
            // Damage to a node's disk has a scenario of its own, since the pinned runtime does not
            // keep its facts under it.
            faults: FaultKind::ALL
                .into_iter()
                .filter(|kind| *kind != FaultKind::DiskCorrupted)
                .collect(),
            stay_dead: vec![],
            idle_ms: 300_000,
            log_limit_frames: ExecTuning::default().log_limit_frames,
            plant: None,
        }
    }
}

/// A message a workload wants sent.
#[derive(Clone, Debug)]
pub struct Request {
    pub actor: String,
    pub body: Vec<u8>,
}

/// Something a scenario hears of, as it happens.
#[derive(Clone, Debug)]
pub enum Event {
    /// A caller got this reply.
    Answered {
        call: u64,
        actor: String,
        body: Vec<u8>,
        reply: Vec<u8>,
    },
    /// A caller got an error. If the handler might have run, `may_have_run` says so.
    NotAnswered {
        call: u64,
        actor: String,
        body: Vec<u8>,
        may_have_run: bool,
    },
    /// A handler started on this holder.
    Started {
        node: u64,
        actor: String,
        epoch: u64,
        body: Vec<u8>,
    },
    /// A run's transaction ended on this holder, and its outcome waits behind the ownership check.
    /// A message's run has its body.
    Finished {
        node: u64,
        actor: String,
        epoch: u64,
        body: Option<Vec<u8>>,
    },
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
    /// A planned handoff of this actor finished, as the release runtime tells whoever runs a node.
    HandedOff { node: u64, actor: String },
    /// This node stopped and holds nothing now, as the release runtime tells whoever runs a node.
    Stopped { node: u64, reason: String },
    /// This node unloaded an idle actor.
    Unloaded { node: u64, actor: String },
}

/// Committed rows under a prefix. `None` while a handler has the database open.
pub type Rows = Result<Option<Vec<Row>>, String>;

/// What checks may read of a cluster, whichever actor it runs.
trait Peek {
    fn booted(&self, node: u64) -> bool;
    fn engine(&self, node: u64) -> Option<&Engine>;
    fn rows(&self, node: u64, actor: &str, prefix: &[u8]) -> Rows;
    fn timers(&self, node: u64, actor: &str) -> Result<Option<Vec<String>>, String>;
    fn owner_epoch(&self, actor: &str) -> Option<u64>;
    fn elapsed_ms(&self) -> u64;
    fn transitions(&self) -> usize;
    fn job_waiting(&self, node: u64, kind: JobKind) -> Option<u64>;
    fn ready(&self, node: u64, actor: &str) -> bool;
    fn stored_keys(&self, actor: &str) -> Vec<String>;
}
impl<A: Actor> Peek for Cluster<A> {
    fn booted(&self, node: u64) -> bool {
        Self::booted(self, node)
    }
    fn engine(&self, node: u64) -> Option<&Engine> {
        Self::engine(self, node)
    }
    fn rows(&self, node: u64, actor: &str, prefix: &[u8]) -> Rows {
        self.committed_rows(node, actor, prefix)
    }
    fn timers(&self, node: u64, actor: &str) -> Result<Option<Vec<String>>, String> {
        self.committed_timers(node, actor)
    }
    fn owner_epoch(&self, actor: &str) -> Option<u64> {
        self.owner_of(actor).map(|owner| owner.epoch)
    }
    fn elapsed_ms(&self) -> u64 {
        Self::elapsed_ms(self)
    }
    fn transitions(&self) -> usize {
        self.trace.len()
    }
    fn job_waiting(&self, node: u64, kind: JobKind) -> Option<u64> {
        let jobs = self.outstanding(node).jobs;
        jobs.into_iter().find(|work| self.job_kind(node, *work) == Some(kind))
    }
    fn ready(&self, node: u64, actor: &str) -> bool {
        self.booted(node) && self.status(node, actor).active
    }
    fn stored_keys(&self, actor: &str) -> Vec<String> {
        Self::stored_keys(self, actor)
    }
}

/// One node, as checks inside it see it.
pub struct NodeView<'a> {
    cluster: &'a dyn Peek,
    id: u64,
}
impl NodeView<'_> {
    #[must_use]
    pub const fn id(&self) -> u64 {
        self.id
    }
    /// The actors this node has a place for.
    #[must_use]
    pub fn actors(&self) -> Vec<String> {
        self.cluster
            .engine(self.id)
            .map_or_else(Vec::new, |e| e.execution().actors().map(str::to_owned).collect())
    }
    /// Some run holds this actor's handler slot here.
    #[must_use]
    pub fn run_open(&self, actor: &str) -> bool {
        let view = self.cluster.engine(self.id).and_then(|e| e.execution().view(actor));
        view.is_some_and(|v| v.run_open)
    }
    /// This node's holder of the actor has finished its restore.
    #[must_use]
    pub fn ready(&self, actor: &str) -> bool {
        self.cluster.ready(self.id, actor)
    }
    /// The earliest timer this node knows the actor has.
    #[must_use]
    pub fn earliest_timer_ms(&self, actor: &str) -> Option<u64> {
        self.cluster.engine(self.id)?.timers().earliest_ms(actor)
    }
    pub fn rows(&self, actor: &str, prefix: &[u8]) -> Rows {
        self.cluster.rows(self.id, actor, prefix)
    }
    /// The timers committed here, by name. `None` while a handler has the database open.
    pub fn timers(&self, actor: &str) -> Result<Option<Vec<String>>, String> {
        self.cluster.timers(self.id, actor)
    }
}

/// Every node at one moment.
pub struct World<'a> {
    cluster: &'a dyn Peek,
    nodes: &'a [u64],
}
impl World<'_> {
    /// The nodes up now.
    #[must_use]
    pub fn nodes(&self) -> Vec<NodeView<'_>> {
        self.nodes
            .iter()
            .filter(|n| self.cluster.booted(**n))
            .map(|&id| NodeView {
                cluster: self.cluster,
                id,
            })
            .collect()
    }
    /// The epoch the bucket's owner record names, which a claim moves.
    #[must_use]
    pub fn owner_epoch(&self, actor: &str) -> Option<u64> {
        self.cluster.owner_epoch(actor)
    }
    /// Simulated time since the run began.
    #[must_use]
    pub fn elapsed_ms(&self) -> u64 {
        self.cluster.elapsed_ms()
    }
    /// How many transitions the harness has taken, this one included.
    #[must_use]
    pub fn transition(&self) -> usize {
        self.cluster.transitions()
    }
    /// Disk work of this kind that this node could run now.
    #[must_use]
    pub fn job_waiting(&self, node: u64, kind: JobKind) -> Option<u64> {
        self.cluster.job_waiting(node, kind)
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
        Step::DeliverWake { node, .. } => Some(*node),
        _ => None,
    }
}

/// One run of one seed.
#[derive(Debug)]
pub struct Sim<M: ActorMachine + Default + Send + 'static> {
    cluster: Cluster<Hosted<M>>,
    seed: u64,
    options: Options,
    /// Each kind of choice has a stream of its own, so more of one moves no draw of another.
    class: Schedule,
    pick: Schedule,
    work: Schedule,
    fault: Schedule,
    /// One seed's faults are this many times as likely.
    fault_rate: u32,
    trace: Trace,
    transitions: usize,
    next_call: u64,
    /// Each caller's message still out, by its call number.
    calls: BTreeMap<u64, Request>,
    /// What each message Execution knows by a name holds, by the process that named it.
    bodies: BTreeMap<(u64, u64), Vec<u8>>,
    /// A node has died, whatever else has happened.
    deaths: u64,
    /// Nodes whose disks lose their syncs now.
    losing_syncs: BTreeSet<u64>,
    /// Where each node's skew has put its wall clock.
    skews: BTreeMap<u64, i64>,
    /// Wakes on their way, with the node each loops back to. The node's death takes it.
    wakes: Vec<(Option<u64>, String, String)>,
    /// What a fault with a length still has to do, and when on the run's clock.
    later: Vec<(u64, Step)>,
    /// Until when, on the run's clock, a fault wants time to pass.
    pace_until_ms: u64,
    /// The fault drew this node's clock to creep past this holder's lease, which takes several steps.
    creep_wanted: Option<(u64, u64)>,
    handlers: u64,
    nodes_that_ran: BTreeSet<u64>,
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

impl<M: ActorMachine + Default + Send + 'static> Sim<M> {
    /// Boot the nodes, and let them take their leases.
    pub fn start(seed: u64, options: Options, scenario: &mut impl Scenario) -> Result<Self, Failure> {
        let mut sim = Self {
            cluster: Cluster::of_actor(),
            seed,
            class: Schedule::stream(seed, "class"),
            pick: Schedule::stream(seed, "pick"),
            work: Schedule::stream(seed, "work"),
            fault: Schedule::stream(seed, "fault"),
            fault_rate: [1, 2, 4][Schedule::stream(seed, "rate").choose(3)],
            options,
            trace: Trace(0xcbf2_9ce4_8422_2325),
            transitions: 0,
            next_call: 0,
            calls: BTreeMap::new(),
            bodies: BTreeMap::new(),
            deaths: 0,
            losing_syncs: BTreeSet::new(),
            skews: BTreeMap::new(),
            wakes: vec![],
            later: vec![],
            pace_until_ms: 0,
            creep_wanted: None,
            handlers: 0,
            nodes_that_ran: BTreeSet::new(),
        };
        sim.cluster.record_outputs();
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
        };
        let engine = ExecTuning {
            scanner: true,
            idle_ms: sim.options.idle_ms,
            log_limit_frames: sim.options.log_limit_frames,
            ..ExecTuning::default()
        };
        sim.take(Step::Configure(tuning), scenario)?;
        sim.take(Step::UseEngine(engine), scenario)?;
        sim.take(Step::UseRouter(Some(MessagingTuning::default())), scenario)?;
        for node in sim.options.nodes.clone() {
            sim.take(Step::Boot(node), scenario)?;
        }
        sim.drive(scenario, |_| true, |_| false)?;
        Ok(sim)
    }

    /// Run the seed's schedule under this scenario, until it is done or its steps are used.
    pub fn run(&mut self, scenario: &mut impl Scenario) -> Result<(), Failure> {
        for _ in 0..self.options.steps {
            if scenario.done(&self.world()) {
                return Ok(());
            }
            for step in self.due_later() {
                self.take(step, scenario)?;
            }
            let step = match self.paced_step().or_else(|| self.fault_step()) {
                Some(step) => step,
                None => self.ordinary_step(scenario),
            };
            self.take(step, scenario)?;
            if let Some((node, holder)) = self.creep_wanted.take() {
                self.creep(node, holder, scenario)?;
            }
        }
        Ok(())
    }

    /// Send a message now, from this node.
    pub fn send(&mut self, from: u64, actor: &str, body: &[u8], scenario: &mut impl Scenario) -> Result<(), Failure> {
        let request = Request {
            actor: actor.to_owned(),
            body: body.to_vec(),
        };
        let step = self.send_step(from, self.next_call + 1, request);
        self.take(step, scenario)
    }

    /// Take one step exactly as written.
    pub fn apply(&mut self, step: Step, scenario: &mut impl Scenario) -> Result<(), Failure> {
        self.take(step, scenario)
    }

    /// Take seeded steps that move work along, with no faults and no time passing, as far as
    /// `allowed` lets them, or until `until` holds. Returns whether it does.
    pub fn drive(
        &mut self,
        scenario: &mut impl Scenario,
        allowed: impl Fn(&Step) -> bool,
        until: impl Fn(&World<'_>) -> bool,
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
        }
        Err(self.failure(format!("a drive was still going after {DRIVE_STEPS} steps")))
    }

    /// Time passes in small moves, with the timers of these nodes running and their work done.
    pub fn pass(&mut self, ms: u64, nodes: &[u64], scenario: &mut impl Scenario) -> Result<(), Failure> {
        self.pass_where(ms, |_| true, nodes, scenario)
    }

    /// As [`Self::pass`], but only the steps `allowed` lets through move work along.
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
            let by = left.min(TICK_MS);
            left -= by;
            self.take(Step::Advance(by), scenario)?;
            self.drive(scenario, mine, |_| false)?;
            for node in nodes {
                if self.cluster.booted(*node)
                    && !self.cluster.paused(*node)
                    && self.cluster.next_wakeup_ms(*node) == Some(0)
                {
                    self.take(Step::Timer(*node), scenario)?;
                    self.drive(scenario, mine, |_| false)?;
                }
            }
        }
        Ok(())
    }

    /// The faults end, for a last look at what a run left once it has run under them: what has a length
    /// ends, every node is up and serving, and time passes until any lease left behind has run out.
    pub fn quiet(&mut self, scenario: &mut impl Scenario) -> Result<(), Failure> {
        self.options.faults.clear();
        for (_, step) in std::mem::take(&mut self.later) {
            self.take(step, scenario)?;
        }
        for node in self.options.nodes.clone() {
            if self.cluster.paused(node) {
                self.take(Step::Resume(node), scenario)?;
            }
        }
        // A node that stopped is replaced, and then it is down like any other.
        for _ in 0..2 {
            for step in self.revive_steps() {
                self.take(step, scenario)?;
            }
        }
        let nodes = self.options.nodes.clone();
        self.pass(QUIET_LEASES * self.lease_ms(), &nodes, scenario)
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
        for record in &self.cluster.landed {
            if let Some(kind) = FaultKind::of(record.harm) {
                let landings = landed.entry(kind).or_default();
                landings.times += 1;
                landings.in_recovery += u64::from(record.recovering);
            }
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
        let records = self.cluster.landed.iter();
        records.filter(|record| record.at_step >= from).count()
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
        self.cluster.timing().lease_ms
    }
    /// The run tested what a run is for: real handlers, on several nodes up.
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
    /// The nodes that ran a handler.
    #[must_use]
    pub fn nodes_that_ran(&self) -> usize {
        self.nodes_that_ran.len()
    }
    /// The world as it stands.
    #[must_use]
    pub fn world(&self) -> World<'_> {
        World {
            cluster: &self.cluster,
            nodes: &self.options.nodes,
        }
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
            | Step::DiskFull(n, _)
            | Step::CorruptDisk(n, _)
            | Step::FailDisk(n, _)
            | Step::SkewWall(n, _)
            | Step::Pause(n)
            | Step::NetBreak(n, _)
            | Step::NetStall(n, _) => Some(*n),
            Step::Lose(id) | Step::Corrupt(id) => Some(id.process().node),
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
    /// While a fault with a length runs, time moves on at a pace leases can keep up with.
    fn paced_step(&self) -> Option<Step> {
        let pacing = self.cluster.elapsed_ms() < self.pace_until_ms;
        (pacing && self.transitions.is_multiple_of(PACE_TRANSITIONS)).then(|| Step::Advance(self.lease_ms() / 4))
    }
    /// A fault on this transition, if the seed draws one and one can happen now. Faults come per
    /// transition, so they are no likelier when little else can happen, except that while a node
    /// recovers some go for it as well.
    fn fault_step(&mut self) -> Option<Step> {
        let up = self.up();
        let recovering = self.recovering_nodes();
        let rate = self.fault_rate;
        if matches!(self.options.plant, Some(Plant::OwnRecoverySpared)) {
            let not_recovering = up
                .iter()
                .copied()
                .filter(|n| !recovering.contains(n))
                .collect::<Vec<u64>>();
            return self.draw_fault(|kind| kind.weight() * rate, &not_recovering);
        }
        if !recovering.is_empty()
            && let Some(step) = self.draw_fault(FaultKind::weight_in_recovery, &recovering)
        {
            return Some(step);
        }
        self.draw_fault(|kind| kind.weight() * rate, &up)
    }
    /// A fault of a kind drawn by these weights, if it can hit one of these nodes now.
    fn draw_fault(&mut self, weight_of: impl Fn(FaultKind) -> u32, on: &[u64]) -> Option<Step> {
        let mut at = u32::try_from(self.class.choose(FAULT_ODDS as usize)).unwrap_or(FAULT_ODDS);
        for kind in FaultKind::ALL {
            let weight = weight_of(kind);
            if at < weight {
                if !self.fault_on(kind) {
                    return None;
                }
                let mut steps = self.fault_steps(kind, on);
                steps.retain(|step| self.target_of(step).is_none_or(|node| on.contains(&node)));
                return (!steps.is_empty()).then(|| steps[self.pick.choose(steps.len())].clone());
            }
            at -= weight;
        }
        None
    }
    /// One ordinary move that can happen now. Time always can.
    fn ordinary_step(&mut self, scenario: &mut impl Scenario) -> Step {
        let stalled = self.options.nodes.iter().any(|n| self.cluster.paused(*n));
        let pacing = self.cluster.elapsed_ms() < self.pace_until_ms;
        let weight = |chosen: Move, usual: u32| match chosen {
            Move::Advance if stalled => STALLED_ADVANCE,
            Move::Resume if stalled => STALLED_RESUME,
            Move::Timer if pacing => PACED_TIMER,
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
            Move::Executor => self
                .up()
                .into_iter()
                .flat_map(|n| self.cluster.executor_steps(n))
                .collect(),
            Move::Store => self.cluster.io_steps(),
            Move::Net => self.cluster.net_steps(),
            Move::Timer => self.timer_steps(),
            Move::Wake => self.wake_steps(),
            Move::Advance => vec![Step::Advance(50 + self.fault.choose(300) as u64)],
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
            steps.extend(self.cluster.executor_steps(node));
        }
        steps.extend(self.cluster.net_steps());
        steps.extend(self.wake_steps());
        steps
    }
    /// A node's timer when it is due. With nothing else to do, time jumps to the next one due.
    fn timer_steps(&self) -> Vec<Step> {
        let wakeups: Vec<(u64, u64)> = self
            .up()
            .into_iter()
            .filter_map(|n| Some((n, self.cluster.next_wakeup_ms(n)?)))
            .collect();
        let due: Vec<Step> = wakeups
            .iter()
            .filter(|(_, ms)| *ms == 0)
            .map(|(n, _)| Step::Timer(*n))
            .collect();
        if !due.is_empty() || !self.work_steps().is_empty() {
            return due;
        }
        wakeups
            .iter()
            .map(|(_, ms)| *ms)
            .min()
            .map(Step::Advance)
            .into_iter()
            .collect()
    }
    /// As the release runtime has it: a wake goes back to the node whose scan found it, where it waits
    /// while that node stalls and is gone if that node dies. A route from a refused load reaches nobody.
    fn wake_steps(&self) -> Vec<Step> {
        let mut steps = vec![];
        for (origin, actor, entry) in &self.wakes {
            let (actor, entry) = (actor.clone(), entry.clone());
            match origin {
                Some(node) if self.cluster.paused(*node) => {}
                Some(node) => steps.push(Step::DeliverWake {
                    node: *node,
                    actor,
                    entry,
                }),
                None => steps.push(Step::LoseWake { actor, entry }),
            }
        }
        steps
    }
    fn request_steps(&mut self, scenario: &mut impl Scenario) -> Vec<Step> {
        let from = self.admitting();
        if from.is_empty() {
            return vec![];
        }
        let Some(request) = scenario.next_request(&mut self.work) else {
            return vec![];
        };
        // A node whose clock creeps ahead is the one that can take an actor from a live holder.
        let creeping = self.later.iter().find_map(|(_, step)| match step {
            Step::ClockAhead(node, _) if from.contains(node) => Some(*node),
            _ => None,
        });
        let drawn = from[self.work.choose(from.len())];
        vec![self.send_step(creeping.unwrap_or(drawn), self.next_call + 1, request)]
    }
    fn send_step(&mut self, node: u64, call: u64, request: Request) -> Step {
        self.next_call = call;
        let retry_ms = [None, Some(2_000), Some(20_000)][self.work.choose(3)];
        self.calls.insert(call, request.clone());
        Step::Send {
            node,
            actor: request.actor,
            id: call,
            program: vec![Op::Body(request.body)],
            limit_ms: None,
            wait_ms: None,
            has_caller: true,
            retry_ms,
        }
    }
    /// Bring back what is down, as a supervisor would, and replace what has stopped.
    fn revive_steps(&self) -> Vec<Step> {
        let mut steps = vec![];
        for &node in self
            .options
            .nodes
            .iter()
            .filter(|n| !self.options.stay_dead.contains(n))
        {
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
                up.into_iter().filter(holds).map(Step::Pause).collect()
            }
            FaultKind::Takeover => self.creep_steps(&up),
            FaultKind::NodeLost => up.into_iter().map(Step::LoseNode).collect(),
            FaultKind::Partition => self.split_steps(&up),
            FaultKind::UploadCorrupted => self
                .cluster
                .operations()
                .filter(|(id, op, answered)| {
                    let upload = matches!(op, Operation::Put { checksum: Some(_), .. });
                    matches!(id, IoId::Storage(_)) && upload && !answered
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
            FaultKind::DiskFull => self.full_disk_steps(&up),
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
                if lost.is_empty() { steps } else { lost }
            }
            FaultKind::MessageDelayed => {
                let until = self.cluster.elapsed_ms() + DELAYED_MS + self.fault.choose(2_000) as u64;
                let free = self.cluster.net.frames.keys().copied();
                let frames: Vec<u64> = free.filter(|f| self.cluster.net.held_until(*f).is_none()).collect();
                frames.into_iter().map(|frame| Step::NetHold(frame, until)).collect()
            }
            FaultKind::MessageDuplicated => {
                let mut steps = self.cluster.net_disorder_steps();
                steps.retain(|s| matches!(s, Step::NetCopy(_)));
                steps
            }
            FaultKind::MessageReordered => {
                let mut steps = self.cluster.net_disorder_steps();
                steps.retain(|s| matches!(s, Step::NetPass(_)));
                steps
            }
            FaultKind::StoreReplyLost => self.cluster.loss_steps(),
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
            self.take(Step::Advance(lease / 3 + 1), scenario)?;
            for up in self.up() {
                if self.cluster.next_wakeup_ms(up) == Some(0) {
                    self.take(Step::Timer(up), scenario)?;
                }
            }
            self.drive(scenario, leases_only, |_| false)?;
            if self.up().contains(&node) {
                self.take(Step::ClockAhead(node, creeps * lease / 3), scenario)?;
            }
        }
        for peer in self.options.nodes.clone() {
            if self.up().contains(&node) && self.cluster.net.peer_of((node, peer)).is_some() {
                self.take(Step::NetBreak(node, peer), scenario)?;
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
            let request = Request {
                actor: actor.clone(),
                ..request
            };
            let step = self.send_step(node, self.next_call + 1, request);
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
    /// One of these nodes is cut off from the others for a time, and time passes while it is.
    fn split_steps(&mut self, on: &[u64]) -> Vec<Step> {
        let split = |step: &Step| matches!(step, Step::NetSplit(_));
        if on.is_empty() || self.later.iter().any(|(_, step)| split(step)) {
            return vec![];
        }
        let now = self.cluster.elapsed_ms();
        let lasts = SPLIT_LEASES * self.lease_ms();
        let until = now + lasts + self.fault.choose(lasts as usize) as u64;
        self.later.push((until, Step::NetSplit(vec![])));
        self.pace_until_ms = self.pace_until_ms.max(until);
        on.iter().map(|node| Step::NetSplit(vec![*node])).collect()
    }
    /// A node's disk fills for a time. A disk already full stays as it is.
    fn full_disk_steps(&mut self, up: &[u64]) -> Vec<Step> {
        let now = self.cluster.elapsed_ms();
        let lasts = DISK_FULL_LEASES * self.lease_ms();
        let until = now + lasts + self.fault.choose(lasts as usize) as u64;
        let full = |n: &u64| {
            self.later
                .iter()
                .any(|(_, step)| matches!(step, Step::DiskFull(on, _) if on == n))
        };
        let free: Vec<u64> = up.iter().copied().filter(|n| !full(n)).collect();
        let Some(node) = free.get(self.fault.choose(free.len().max(1))).copied() else {
            return vec![];
        };
        self.later.push((until, Step::DiskFull(node, false)));
        self.pace_until_ms = self.pace_until_ms.max(until);
        vec![Step::DiskFull(node, true)]
    }

    // ---- One transition ----

    /// What the run must remember of a step. A skew and lost syncs are the machine's, so a restart ends
    /// neither. A new machine has neither.
    fn note_step(&mut self, step: &Step) {
        match step {
            Step::LoseNode(n) => {
                self.losing_syncs.remove(n);
                self.skews.remove(n);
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
            Step::DeliverWake { actor, entry, .. } | Step::LoseWake { actor, entry } => {
                let at = self.wakes.iter().position(|(_, a, e)| a == actor && e == entry);
                if let Some(at) = at {
                    self.wakes.remove(at);
                }
            }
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
    fn failure(&self, message: String) -> Failure {
        Failure {
            seed: self.seed,
            transition: self.transitions,
            message,
            trace: self.trace_hash(),
        }
    }
    fn take(&mut self, step: Step, scenario: &mut impl Scenario) -> Result<(), Failure> {
        // Red: no step reaches the harness yet, so no transition has ever happened.
        if self.transitions == 0 {
            return Ok(());
        }
        let step = self.crash_as_planted(step);
        self.note_step(&step);
        self.trace.absorb(&step);
        self.transitions += 1;
        let up = self.options.nodes.iter().copied().filter(|n| self.cluster.booted(*n));
        let up: Vec<u64> = up.collect();
        let ran = self.cluster.step(step);
        for node in up.into_iter().filter(|n| !self.cluster.booted(*n)) {
            self.deaths += 1;
            for (origin, ..) in &mut self.wakes {
                origin.take_if(|on| *on == node);
            }
        }
        let outputs = self.cluster.take_outputs();
        for output in &outputs {
            self.trace.absorb(output);
        }
        ran.map_err(|message| self.failure(message))?;
        let mut events: Vec<Event> = outputs
            .into_iter()
            .flat_map(|(node, output)| self.event(node, output))
            .collect();
        events.extend(self.callers_gone());
        let checked = self.check(&events, scenario);
        checked.map_err(|message| self.failure(message))
    }
    fn check(&self, events: &[Event], scenario: &mut impl Scenario) -> Result<(), String> {
        let world = self.world();
        for event in events {
            scenario.heard(event, &world)?;
        }
        for node in world.nodes() {
            scenario.in_node(&node)?;
        }
        scenario.across_nodes(&world)
    }
    /// A caller on a node that died hears nothing. The message may still have run.
    fn callers_gone(&mut self) -> Vec<Event> {
        let sends = &self.cluster.sends.sent;
        let gone: Vec<u64> = self
            .calls
            .keys()
            .copied()
            .filter(|call| sends.get(call).is_some_and(|sent| sent.sender_died))
            .collect();
        gone.into_iter()
            .filter_map(|call| {
                let Request { actor, body } = self.calls.remove(&call)?;
                Some(Event::NotAnswered {
                    call,
                    actor,
                    body,
                    may_have_run: true,
                })
            })
            .collect()
    }
    fn event(&mut self, node: u64, output: Output) -> Option<Event> {
        match output {
            Output::Finish { call, result } => {
                let Request { actor, body } = self.calls.remove(&call)?;
                Some(match result {
                    Ok(reply) => Event::Answered {
                        call,
                        actor,
                        body,
                        reply,
                    },
                    Err(error) => {
                        let may_have_run = matches!(error, SendError::Unknown(_));
                        Event::NotAnswered {
                            call,
                            actor,
                            body,
                            may_have_run,
                        }
                    }
                })
            }
            Output::Engine(EngineOutput::Work(Work::Start {
                activation, message, ..
            })) => {
                self.handlers += 1;
                self.nodes_that_ran.insert(node);
                self.bodies.insert((node, message.id), message.body.clone());
                Some(Event::Started {
                    node,
                    actor: activation.actor,
                    epoch: activation.epoch,
                    body: message.body,
                })
            }
            Output::Engine(EngineOutput::Held {
                activation, message, ..
            }) => {
                let body = message.and_then(|m| self.bodies.get(&(node, m)).cloned());
                Some(Event::Finished {
                    node,
                    actor: activation.actor,
                    epoch: activation.epoch,
                    body,
                })
            }
            Output::Engine(EngineOutput::Owner(Effect::Restore(activation))) => Some(Event::RestoreBegan {
                node,
                actor: activation.actor,
                epoch: activation.epoch,
            }),
            Output::Engine(EngineOutput::Notice(Notice::Installed { activation, .. })) => {
                let restored = self.cluster.restored_rows.iter();
                let at = restored.into_iter().position(|(of, _)| *of == activation);
                let rows = at.map(|at| self.cluster.restored_rows.remove(at).1);
                Some(Event::Restored {
                    node,
                    actor: activation.actor,
                    epoch: activation.epoch,
                    rows: rows.unwrap_or_default(),
                })
            }
            Output::Engine(EngineOutput::Deliver { from, message }) => Some(Event::SendLeft {
                node,
                from,
                to: message.to,
                id: message.id,
            }),
            Output::Engine(EngineOutput::Wake { actor, entry }) => {
                self.wakes.push((Some(node), actor, entry));
                None
            }
            Output::Transmit { peer, .. } => Some(Event::Transmitted { from: node, to: peer }),
            Output::Engine(EngineOutput::Owner(Effect::HandedOff(activation))) => Some(Event::HandedOff {
                node,
                actor: activation.actor,
            }),
            Output::Engine(EngineOutput::Owner(Effect::Evicted(activation))) => Some(Event::Unloaded {
                node,
                actor: activation.actor,
            }),
            Output::Engine(EngineOutput::Owner(Effect::Stopped(reason))) => Some(Event::Stopped { node, reason }),
            _ => None,
        }
    }
}
