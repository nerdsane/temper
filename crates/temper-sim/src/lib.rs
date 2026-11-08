//! One seeded scheduler over the pinned runtime's real engine and its simulated bucket, disk and
//! network. Several whole nodes run in one thread, each with its own skewable clock, and each step
//! is one transition: a handler polled, a file uploaded, a frame carried, a fault.
//!
//! The same seed on the same commit gives the same steps and the same outputs, so the same hash. A
//! run takes faults from its seed while it runs and never switches them off, and a scenario's checks
//! run on every transition, inside each node. See `AGENTS.md`, "What DST means".
#![forbid(unsafe_code)]

mod roll;
mod sustained;
mod watch;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Debug, Write};

pub use temper_host::Hosted;
use temper_kernel::{ActorMachine, Row};
use temperd_dst::exec::{ExecTuning, JobKind, Op};
use temperd_dst::messaging::MessagingTuning;
use temperd_dst::{Cluster, Tuning, stream_seed};
pub use temperd_dst::{IoId, Schedule, Step};
use temperd_execution::actor::Actor;
use temperd_execution::engine::{Engine, Output as EngineOutput, Work};
use temperd_messaging::SendError;
use temperd_messaging::router::Output;
use temperd_ownership::store::Operation;
use temperd_ownership::{Effect, Process, Timing};
use temperd_storage::node::Notice;
pub use watch::{
    BootSeen, CutSeen, CutShape, ENDED_EARLY, FullBootSeen, FullSeen, HeldBack, InstallSeen, LossSeen, RollSeen,
    TurnSeen, Watch,
};

/// How many transitions after a restart count as that node's recovery. Long enough for a claim, a
/// restore and a few handlers at the scheduler's rates.
const RECOVERY_TRANSITIONS: usize = 400;
/// A frame this much older than when it was sent counts as delayed.
const DELAYED_MS: u64 = 200;
/// The widest step a skew moves one wall clock, either way.
const WIDEST_SKEW_MS: u64 = 4_000;
/// A scripted drive that takes more steps than this has wedged.
const DRIVE_STEPS: usize = 20_000;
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

/// The kinds of fault a seed can inject. Each is recorded when it fires.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum FaultKind {
    CrashRestart,
    CrashInCommit,
    StalledHolder,
    Takeover,
    MessageLost,
    MessageDelayed,
    MessageDuplicated,
    MessageReordered,
    StoreReplyLost,
    TornWrite,
    LostFsync,
    ClockSkew,
    /// Some nodes are cut off from each other or from the bucket, for longer than a lease.
    Partition,
    /// A disk has no room, through restarts, until the room comes back.
    DiskFull,
    /// An upload's bytes are damaged on the way, and its checksum is not.
    CorruptedUpload,
    /// A machine is gone, disk and all.
    NodeLostWithDisk,
    /// The cluster rolls: each node drains, exits and comes back, one at a time. It is no fault, but
    /// it comes from the seed as they do, a run can leave it out, and a seed set must reach it.
    RollingUpgrade,
}
impl FaultKind {
    pub const ALL: [Self; 17] = [
        Self::CrashRestart,
        Self::CrashInCommit,
        Self::StalledHolder,
        Self::Takeover,
        Self::MessageLost,
        Self::MessageDelayed,
        Self::MessageDuplicated,
        Self::MessageReordered,
        Self::StoreReplyLost,
        Self::TornWrite,
        Self::LostFsync,
        Self::ClockSkew,
        Self::Partition,
        Self::DiskFull,
        Self::CorruptedUpload,
        Self::NodeLostWithDisk,
        Self::RollingUpgrade,
    ];
    /// How likely this is against the scheduler's ordinary moves, which weigh 10,000.
    const fn weight(self) -> u32 {
        match self {
            Self::CrashRestart | Self::TornWrite => 6,
            Self::CrashInCommit => 60,
            Self::StalledHolder | Self::LostFsync | Self::ClockSkew => 8,
            Self::Takeover => 2,
            Self::MessageLost | Self::MessageDelayed | Self::StoreReplyLost => 30,
            Self::MessageDuplicated | Self::MessageReordered => 60,
            Self::Partition | Self::DiskFull | Self::NodeLostWithDisk | Self::RollingUpgrade => 2,
            Self::CorruptedUpload => 20,
        }
    }
}

/// A stretch of a run that faults must stay on through.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Window {
    /// Some node has just restarted.
    Recovery,
    /// A scenario's install is going, from `Scenario::begin_install` until `Scenario::installing` ends.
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
    /// How likely these kinds are, against the scheduler's ordinary moves, which weigh 10,000, in place
    /// of their usual weights and the seed's rate. For a scenario that looks hard at a few kinds.
    pub rates: Vec<(FaultKind, u32)>,
    /// The kinds of partition a seed picks from.
    pub cut_shapes: Vec<CutShape>,
    /// One ordinary move in this many is the elected scanner's next scan, as if its time had come, so a
    /// run of a few simulated minutes sees wakes. None by default.
    pub scan_every: usize,
    /// A planted defect: faults stop for good once a node has died, so none lands in its recovery.
    pub plant_faults_off_before_restart: bool,
    /// A planted defect: while a node is down no partition or full disk is on, so none meets a restart.
    pub plant_sustained_faults_off_while_a_node_is_down: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            nodes: vec![1, 2, 3],
            steps: 1_500,
            faults: FaultKind::ALL.to_vec(),
            stay_dead: vec![],
            idle_ms: 300_000,
            rates: vec![],
            cut_shapes: CutShape::ALL.to_vec(),
            scan_every: 0,
            plant_faults_off_before_restart: false,
            plant_sustained_faults_off_while_a_node_is_down: false,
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
        /// The caller's node.
        node: u64,
        call: u64,
        actor: String,
        body: Vec<u8>,
        may_have_run: bool,
        /// What the caller was told, in the words of whatever told it.
        error: String,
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
        /// The bucket's owner record had already moved past this holder, so no reply to this run may
        /// ever reach its caller.
        replaced: bool,
    },
    /// This holder's database is ready, with what a restore gave it.
    Restored { node: u64, actor: String, epoch: u64 },
    /// This node's machine is gone, disk and all. If `returns`, a blank one takes its number.
    NodeLost {
        node: u64,
        returns: bool,
        /// The actors it had a place for when it went.
        holding: Vec<String>,
    },
    /// In a roll, this node came back on this version. Today every version is the same program.
    Upgraded { node: u64, version: u64 },
}

/// Committed rows under a prefix. `None` while a handler has the database open.
pub type Rows = Result<Option<Vec<Row>>, String>;

/// What checks may read of a cluster, whichever actor it runs.
trait Peek {
    fn booted(&self, node: u64) -> bool;
    fn engine(&self, node: u64) -> Option<&Engine>;
    fn rows(&self, node: u64, actor: &str, prefix: &[u8]) -> Rows;
    fn owner_epoch(&self, actor: &str) -> Option<u64>;
    fn elapsed_ms(&self) -> u64;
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
    fn owner_epoch(&self, actor: &str) -> Option<u64> {
        self.owner_of(actor).map(|owner| owner.epoch)
    }
    fn elapsed_ms(&self) -> u64 {
        Self::elapsed_ms(self)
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
    /// The earliest timer this node knows the actor has.
    #[must_use]
    pub fn earliest_timer_ms(&self, actor: &str) -> Option<u64> {
        self.cluster.engine(self.id)?.timers().earliest_ms(actor)
    }
    pub fn rows(&self, actor: &str, prefix: &[u8]) -> Rows {
        self.cluster.rows(self.id, actor, prefix)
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
    /// A roll's moves and installs have a stream of their own, so a run with neither is the run it was.
    changes: Schedule,
    /// One seed's faults are this many times as likely.
    fault_rate: u32,
    trace: Trace,
    transitions: usize,
    next_call: u64,
    /// Each caller's message still out, by its call number.
    calls: BTreeMap<u64, Request>,
    /// What each message Execution knows by a name holds, by the process that named it.
    bodies: BTreeMap<(u64, u64), Vec<u8>>,
    fired: BTreeMap<FaultKind, u64>,
    fired_in_recovery: u64,
    recovering_until: BTreeMap<u64, usize>,
    /// A node has died, whatever else has happened.
    deaths: u64,
    booted_once: BTreeSet<u64>,
    /// Who last claimed each actor, and whether it has let the actor go since.
    holders: BTreeMap<String, (Process, bool)>,
    /// Nodes whose disks lose their syncs now.
    losing_syncs: BTreeSet<u64>,
    /// When each frame on its way left, on the run's clock.
    frames_sent: BTreeMap<u64, u64>,
    handlers: u64,
    nodes_that_ran: BTreeSet<u64>,
    /// The partition in force, if one is.
    partition: Option<sustained::Partition>,
    /// The kinds of partition this run has not had since it last had them all.
    cut_shapes_left: Vec<CutShape>,
    /// Connections a partition stalled, across it now that it has healed.
    pinging_again: BTreeSet<(u64, u64)>,
    /// Full disks, and when each gets its room back.
    full: BTreeMap<u64, u64>,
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
    /// Who sent each wake on its way.
    wake_from: BTreeMap<(String, String), u64>,
    during: BTreeMap<(Window, FaultKind), u64>,
    sustained: Sustained,
    watch: Watch,
    lookout: watch::Lookout,
    /// The call and body an install has asked for and not yet sent.
    pending_install: Option<(u64, Vec<u8>)>,
    /// When each stalled node stalled, while its lease has not been seen to run out.
    stalled_since: BTreeMap<u64, u64>,
    /// Actors another node is to load now, because their stalled holder's lease has run out.
    to_load: Vec<String>,
    /// How long each node that woke from a stall goes before its own timers get a look.
    woke_late: BTreeMap<u64, usize>,
    /// What scenarios hear at the end of this transition.
    news: Vec<Event>,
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
    pub fn start(seed: u64, options: Options) -> Result<Self, Failure> {
        let mut sim = Self {
            cluster: Cluster::of_actor(),
            seed,
            class: Schedule::stream(seed, "class"),
            pick: Schedule::stream(seed, "pick"),
            work: Schedule::stream(seed, "work"),
            fault: Schedule::stream(seed, "fault"),
            changes: Schedule::stream(seed, "change"),
            fault_rate: [1, 2, 4][Schedule::stream(seed, "rate").choose(3)],
            options,
            trace: Trace(0xcbf2_9ce4_8422_2325),
            transitions: 0,
            next_call: 0,
            calls: BTreeMap::new(),
            bodies: BTreeMap::new(),
            fired: BTreeMap::new(),
            fired_in_recovery: 0,
            recovering_until: BTreeMap::new(),
            deaths: 0,
            booted_once: BTreeSet::new(),
            holders: BTreeMap::new(),
            losing_syncs: BTreeSet::new(),
            frames_sent: BTreeMap::new(),
            handlers: 0,
            nodes_that_ran: BTreeSet::new(),
            partition: None,
            cut_shapes_left: vec![],
            pinging_again: BTreeSet::new(),
            full: BTreeMap::new(),
            booted_full: BTreeSet::new(),
            freed: BTreeSet::new(),
            damaged: BTreeMap::new(),
            blank: BTreeSet::new(),
            gone: BTreeSet::new(),
            roll: None,
            next_version: 0,
            installing: false,
            wake_from: BTreeMap::new(),
            during: BTreeMap::new(),
            sustained: Sustained::default(),
            watch: Watch::default(),
            lookout: watch::Lookout::default(),
            pending_install: None,
            stalled_since: BTreeMap::new(),
            to_load: vec![],
            woke_late: BTreeMap::new(),
            news: vec![],
        };
        sim.cluster.record_outputs();
        let lease_ms = [3_000, 10_000, 10_000, 20_000][Schedule::stream(seed, "lease").choose(4)];
        let timing = Timing {
            lease_ms,
            renew_ms: lease_ms / 3,
            request_ms: lease_ms / 5,
            retry_ms: [50, 250, 1_000][Schedule::stream(seed, "retry").choose(3)],
        };
        let mut quiet = Quiet;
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
            ..ExecTuning::default()
        };
        sim.take(Step::Configure(tuning), &mut quiet)?;
        sim.take(Step::UseEngine(engine), &mut quiet)?;
        sim.take(Step::UseRouter(Some(MessagingTuning::default())), &mut quiet)?;
        for node in sim.options.nodes.clone() {
            sim.take(Step::Boot(node), &mut quiet)?;
        }
        sim.drive(&mut quiet, |_| true, |_| false)?;
        Ok(sim)
    }

    /// Run the seed's schedule under this scenario, until it is done or its steps are used.
    pub fn run(&mut self, scenario: &mut impl Scenario) -> Result<(), Failure> {
        for _ in 0..self.options.steps {
            if scenario.done(&self.world()) {
                return Ok(());
            }
            let step = match self.sustained_step() {
                Some(step) => step,
                None => match self.fault_step() {
                    Some(step) => {
                        if self.recovering_until.values().any(|until| *until > self.transitions) {
                            self.fired_in_recovery += 1;
                        }
                        step
                    }
                    None => self.ordinary_step(scenario),
                },
            };
            self.take(step, scenario)?;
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
        let mut left = ms;
        while left > 0 {
            let by = left.min(TICK_MS);
            left -= by;
            self.take(Step::Advance(by), scenario)?;
            let mine = |step: &Step| node_of(step).is_none_or(|n| nodes.contains(&n));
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

    /// The hash of every step and everything every node said.
    #[must_use]
    pub fn trace_hash(&self) -> String {
        format!("{:016x}", self.trace.0)
    }
    /// How often each fault kind fired.
    #[must_use]
    pub fn fired(&self) -> BTreeMap<FaultKind, u64> {
        self.fired.clone()
    }
    /// Faults that landed while some node was recovering from a restart.
    #[must_use]
    pub const fn fired_in_recovery(&self) -> u64 {
        self.fired_in_recovery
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
    /// The real code reached this path, by the name the runtime's harness knows it by.
    #[must_use]
    pub fn reached(&self, path: &str) -> bool {
        self.cluster.coverage.contains(path)
    }
    /// The run tested what a run is for: real handlers, on several nodes up.
    pub fn self_check(&self) -> Result<(), String> {
        if self.handlers == 0 {
            return Err(format!("{} transitions and no handler ran", self.transitions));
        }
        if self.booted_once.len() < 2 {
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
        self.options.faults.contains(&kind) && !(self.options.plant_faults_off_before_restart && self.deaths > 0)
    }
    /// A fault on this transition, if the seed draws one and one can happen now. Faults come per
    /// transition, so they are no likelier when little else can happen.
    fn fault_step(&mut self) -> Option<Step> {
        let mut at = u32::try_from(self.class.choose(FAULT_ODDS as usize)).unwrap_or(FAULT_ODDS);
        for kind in FaultKind::ALL {
            let set = self.options.rates.iter().find(|(of, _)| *of == kind);
            let weight = set.map_or(kind.weight() * self.fault_rate, |(_, rate)| *rate);
            if at < weight {
                if !self.fault_on(kind) {
                    return None;
                }
                let steps = self.fault_steps(kind);
                return (!steps.is_empty()).then(|| steps[self.pick.choose(steps.len())].clone());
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
            Move::Executor => self
                .up()
                .into_iter()
                .flat_map(|n| self.cluster.executor_steps(n))
                .collect(),
            Move::Store => {
                let steps = self.cluster.io_steps();
                self.hold_back(steps)
            }
            Move::Net => {
                let steps = self.cluster.net_steps();
                self.hold_back(steps)
            }
            Move::Timer => self.timer_steps(),
            Move::Wake => self.wake_steps(),
            Move::Advance if self.pressing() => {
                let widest = self.cluster.timing().lease_ms / PRESSING_MOVES_PER_LEASE;
                let widest = usize::try_from(widest.max(1)).unwrap_or(usize::MAX);
                vec![Step::Advance(1 + self.fault.choose(widest) as u64)]
            }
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
        steps.retain(|step| !self.crosses(step));
        steps
    }
    /// A node's timer when it is due. With nothing else to do, time jumps to the next one due.
    fn timer_steps(&self) -> Vec<Step> {
        let on_time = |n: &u64| self.woke_late.get(n).is_none_or(|until| *until <= self.transitions);
        let wakeups: Vec<(u64, u64)> = self
            .up()
            .into_iter()
            .filter(on_time)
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
    /// The wake goes to the node holding the actor, or to the one ownership named, or to any. A wake
    /// waits while a partition cuts it off from every node that could take it.
    fn wake_steps(&self) -> Vec<Step> {
        let admitting = self.admitting();
        for (actor, entry) in &self.cluster.wakes {
            let from = self.wake_from.get(&(actor.clone(), entry.clone()));
            let cut = |n: &u64| {
                let partition = self.partition.as_ref();
                from.is_some_and(|from| partition.is_some_and(|p| p.cuts(*from, *n)))
            };
            let takes: Vec<u64> = admitting.iter().copied().filter(|n| !cut(n)).collect();
            if takes.is_empty() && !admitting.is_empty() {
                continue;
            }
            let holder = takes
                .iter()
                .copied()
                .find(|n| self.cluster.activation(*n, actor).is_some());
            let named = self
                .cluster
                .wake_routes
                .get(actor)
                .copied()
                .filter(|n| takes.contains(n));
            let (actor, entry) = (actor.clone(), entry.clone());
            return match holder.or(named).or_else(|| takes.first().copied()) {
                Some(node) => vec![Step::DeliverWake { node, actor, entry }],
                None => vec![Step::LoseWake { actor, entry }],
            };
        }
        vec![]
    }
    fn request_steps(&mut self, scenario: &mut impl Scenario) -> Vec<Step> {
        let from = self.admitting();
        if from.is_empty() {
            return vec![];
        }
        let Some(request) = scenario.next_request(&mut self.work) else {
            return vec![];
        };
        let node = from[self.work.choose(from.len())];
        vec![self.send_step(node, self.next_call + 1, request)]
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
            .filter(|n| !self.options.stay_dead.contains(n) && !self.gone.contains(n))
        {
            if !self.cluster.booted(node) {
                steps.push(Step::Boot(node));
            } else if !self.cluster.paused(node) && self.cluster.stopped(node) {
                steps.push(Step::Crash(node));
            }
        }
        steps
    }
    fn fault_steps(&mut self, kind: FaultKind) -> Vec<Step> {
        let up = self.up();
        match kind {
            FaultKind::CrashRestart => up.into_iter().map(Step::Crash).collect(),
            FaultKind::TornWrite => {
                let seed = self.fault.choose(1 << 16) as u64;
                up.into_iter().map(|n| Step::PowerLoss(n, seed)).collect()
            }
            FaultKind::CrashInCommit => {
                let writes = u32::try_from(self.fault.choose(6)).unwrap_or(0);
                let mut steps = vec![];
                for node in up {
                    for work in self.cluster.outstanding(node).jobs {
                        if self.cluster.job_kind(node, work) == Some(JobKind::Commit) {
                            steps.push(Step::CrashInCommit(node, work, writes));
                        }
                    }
                }
                steps
            }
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
            FaultKind::Takeover => vec![Step::Advance(self.cluster.timing().lease_ms + 1)],
            FaultKind::MessageLost => {
                let steps = self.cluster.net_fault_steps();
                let lost: Vec<Step> = steps
                    .iter()
                    .filter(|s| matches!(s, Step::NetLose(_)))
                    .cloned()
                    .collect();
                let mut steps = if lost.is_empty() { steps } else { lost };
                steps.retain(|s| !self.crosses(s));
                steps
            }
            FaultKind::MessageDelayed => {
                if self.cluster.net.frames.is_empty() {
                    vec![]
                } else {
                    vec![Step::Advance(DELAYED_MS + self.fault.choose(1_000) as u64)]
                }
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
                let losing: Vec<u64> = up.iter().copied().filter(|n| self.losing_syncs.contains(n)).collect();
                if losing.is_empty() {
                    up.into_iter().map(|n| Step::LoseSyncs(n, true)).collect()
                } else {
                    losing.into_iter().map(|n| Step::PowerLoss(n, seed)).collect()
                }
            }
            FaultKind::ClockSkew => {
                let span = 2 * WIDEST_SKEW_MS + 1;
                let delta = self.fault.choose(span as usize) as i64 - WIDEST_SKEW_MS as i64;
                up.into_iter().map(|n| Step::SkewWall(n, delta)).collect()
            }
            // No step of its own: from here on some steps are just not offered.
            FaultKind::Partition => {
                if !self.sustained_off() {
                    self.begin_partition();
                }
                vec![]
            }
            FaultKind::DiskFull if self.sustained_off() => vec![],
            FaultKind::DiskFull => {
                let room = [0, 0, 1 << 12][self.fault.choose(3)];
                let empty = |n: &u64| !self.full.contains_key(n);
                up.into_iter()
                    .filter(empty)
                    .map(|n| Step::FillDisk(n, Some(room)))
                    .collect()
            }
            FaultKind::CorruptedUpload => {
                let on_its_way = |id: &IoId, op: &Operation, applied: bool| {
                    !applied && !self.damaged.contains_key(id) && matches!(op, Operation::Put { checksum: Some(_), .. })
                };
                let uploads = self.cluster.operations();
                uploads
                    .filter(|(id, op, applied)| on_its_way(id, op, *applied))
                    .map(|(id, ..)| Step::Corrupt(id))
                    .collect()
            }
            FaultKind::NodeLostWithDisk => up.into_iter().map(Step::LoseDisk).collect(),
            // No step of its own: from here on the roll's moves are offered.
            FaultKind::RollingUpgrade => {
                self.begin_roll();
                vec![]
            }
        }
    }

    // ---- One transition ----

    fn fire(&mut self, kind: FaultKind) {
        *self.fired.entry(kind).or_default() += 1;
        for window in self.open_windows() {
            self.count_during(window, kind);
        }
    }
    /// What this step is, as a fault, on what it finds.
    fn note_step(&mut self, step: &Step) {
        match step {
            // Replacing a node that stopped by itself is a death, and no fault of the seed's.
            Step::Crash(n) => {
                self.deaths += 1;
                if !self.cluster.stopped(*n) && !self.roll_is_stopping(*n) {
                    self.fire(FaultKind::CrashRestart);
                }
            }
            Step::CrashInCommit(..) => {
                self.deaths += 1;
                self.fire(FaultKind::CrashInCommit);
            }
            Step::PowerLoss(n, _) => {
                self.deaths += 1;
                self.losing_syncs.remove(n);
            }
            Step::Pause(n) => {
                self.stalled_since.insert(*n, self.cluster.elapsed_ms());
                self.fire(FaultKind::StalledHolder);
            }
            Step::Resume(n) => {
                self.stalled_since.remove(n);
                let late = self.fault.choose(WOKEN_TIMERS_LATE);
                self.woke_late.insert(*n, self.transitions + late);
            }
            Step::Lose(_) => self.fire(FaultKind::StoreReplyLost),
            Step::NetLose(_) => self.fire(FaultKind::MessageLost),
            Step::NetCopy(_) => self.fire(FaultKind::MessageDuplicated),
            Step::NetPass(_) => self.fire(FaultKind::MessageReordered),
            Step::NetCarry(frame) => {
                let sent = self.frames_sent.remove(frame).unwrap_or(self.cluster.elapsed_ms());
                if self.cluster.elapsed_ms().saturating_sub(sent) >= DELAYED_MS {
                    self.fire(FaultKind::MessageDelayed);
                }
            }
            Step::SkewWall(..) => self.fire(FaultKind::ClockSkew),
            Step::LoseSyncs(n, _) => {
                self.losing_syncs.insert(*n);
            }
            Step::Boot(n) if !self.booted_once.insert(*n) => {
                self.recovering_until
                    .insert(*n, self.transitions + RECOVERY_TRANSITIONS);
                self.note_restart(*n);
            }
            Step::Shutdown(n) => self.note_shutdown(*n),
            Step::FillDisk(n, room) => self.note_fill(*n, *room),
            Step::Corrupt(_) => self.fire(FaultKind::CorruptedUpload),
            Step::LoseDisk(n) => self.note_disk_lost(*n),
            _ => {}
        }
    }
    /// The machine is gone. The seed says whether a blank one takes its number, while enough others
    /// are left for a cluster.
    fn note_disk_lost(&mut self, node: u64) {
        self.deaths += 1;
        self.fire(FaultKind::NodeLostWithDisk);
        self.losing_syncs.remove(&node);
        self.full.remove(&node);
        self.booted_full.remove(&node);
        self.freed.remove(&node);
        let out = self.gone.len() + self.options.stay_dead.len();
        let can_go = out + 2 < self.options.nodes.len();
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
    fn failure(&self, message: String) -> Failure {
        Failure {
            seed: self.seed,
            transition: self.transitions,
            message,
            trace: self.trace_hash(),
        }
    }
    fn take(&mut self, step: Step, scenario: &mut impl Scenario) -> Result<(), Failure> {
        if self.crosses(&step) {
            return Err(self.failure(format!("{step:?} crossed a partition")));
        }
        self.watch_before(&step).map_err(|message| self.failure(message))?;
        let seen = step.clone();
        self.note_step(&step);
        self.trace.absorb(&step);
        self.transitions += 1;
        let power_lost = matches!(step, Step::PowerLoss(..));
        let ran = self.cluster.step(step);
        // These show only once the power has gone.
        if power_lost {
            let (torn, took_syncs) = self.cluster.last_power_loss();
            if torn {
                self.fire(FaultKind::TornWrite);
            }
            if took_syncs {
                self.fire(FaultKind::LostFsync);
            }
        }
        let outputs = self.cluster.take_outputs();
        for output in &outputs {
            self.trace.absorb(output);
        }
        ran.map_err(|message| self.failure(message))?;
        self.note_damage(&seen).map_err(|message| self.failure(message))?;
        self.note_refusals();
        self.note_partition_on();
        self.advance_roll();
        for frame in self.cluster.net.frames.keys() {
            self.frames_sent
                .entry(*frame)
                .or_insert_with(|| self.cluster.elapsed_ms());
        }
        let mut events: Vec<Event> = outputs
            .into_iter()
            .flat_map(|(node, output)| self.event(node, output))
            .collect();
        events.extend(self.callers_gone());
        self.note_overdue();
        events.append(&mut self.news);
        for event in &events {
            match event {
                Event::Answered { .. } if self.partition.is_none() && self.sustained.partitions_healed > 0 => {
                    self.sustained.answered_after_heal += 1;
                }
                Event::Finished { node, .. } if self.freed.contains(node) => {
                    self.sustained.finished_after_free += 1;
                }
                _ => {}
            }
        }
        self.watch_after(&seen, &events)
            .map_err(|message| self.failure(message))?;
        let checked = self.check(&events, scenario);
        checked.map_err(|message| self.failure(message))?;
        let still_going = scenario.installing(&self.world());
        self.watch_install_ended(still_going);
        Ok(())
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
                let owner = self.cluster.owner_of(&activation.actor);
                let replaced = owner.is_some_and(|owner| owner.epoch > activation.epoch);
                Some(Event::Finished {
                    node,
                    actor: activation.actor,
                    epoch: activation.epoch,
                    body,
                    replaced,
                })
            }
            Output::Engine(EngineOutput::Notice(Notice::Installed { activation, .. })) => Some(Event::Restored {
                node,
                actor: activation.actor,
                epoch: activation.epoch,
            }),
            Output::Engine(EngineOutput::Wake { actor, entry }) => {
                self.wake_from.insert((actor, entry), node);
                None
            }
            Output::Engine(EngineOutput::Owner(Effect::Restore(activation))) => {
                self.note_claim(&activation.actor, activation.holder);
                None
            }
            Output::Engine(EngineOutput::Owner(Effect::Evicted(activation))) => {
                if let Some(holder) = self.holders.get_mut(&activation.actor) {
                    holder.1 = true;
                }
                None
            }
            Output::Engine(EngineOutput::Owner(Effect::HandedOff(activation))) => {
                if let Some(holder) = self.holders.get_mut(&activation.actor) {
                    holder.1 = true;
                }
                self.watch_handed_off(node);
                None
            }
            _ => None,
        }
    }
    /// A claim on an actor its last holder never let go of is a takeover.
    fn note_claim(&mut self, actor: &str, holder: Process) {
        let last = self.holders.insert(actor.to_owned(), (holder, false));
        if last.is_some_and(|(before, released)| before != holder && !released) {
            self.fire(FaultKind::Takeover);
        }
    }
}

/// For the steps of a run's own setting up, which nobody checks yet.
struct Quiet;
impl Scenario for Quiet {}
