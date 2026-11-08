//! One seeded scheduler over the pinned runtime's real engine and its simulated bucket, disk and
//! network. Several whole nodes run in one thread, each with its own skewable clock, and each step
//! is one transition: a handler polled, a file uploaded, a frame carried, a fault.
//!
//! The same seed on the same commit gives the same steps and the same outputs, so the same hash. A
//! run takes faults from its seed while it runs and never switches them off, and a scenario's checks
//! run on every transition, inside each node. See `AGENTS.md`, "What DST means".
#![forbid(unsafe_code)]

pub mod protocol;
pub mod protocol_log;
mod recording;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Debug, Write};

use protocol::{Protocol, ProtocolStep};
use recording::Recording;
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
use temperd_ownership::{Effect, Process, Timing};
use temperd_storage::node::Notice;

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
/// While a holder stalls, time moves far more than usual and it wakes far less, so that it is often
/// replaced before it wakes.
const STALLED_ADVANCE: u32 = 3_000;
const STALLED_RESUME: u32 = 60;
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
}
impl FaultKind {
    pub const ALL: [Self; 12] = [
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
        }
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
    /// A planted defect: faults stop for good once a node has died, so none lands in its recovery.
    pub plant_faults_off_before_restart: bool,
    /// A planted defect: the first real step of a run this answers for is followed in the run's
    /// recording by the steps it answers with, as if the program had taken them.
    pub plant_illegal_steps: Option<PlantedSteps>,
    /// Keep the run's steps as the lines a log would hold.
    pub keep_log: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            nodes: vec![1, 2, 3],
            steps: 1_500,
            faults: FaultKind::ALL.to_vec(),
            stay_dead: vec![],
            idle_ms: 300_000,
            plant_faults_off_before_restart: false,
            plant_illegal_steps: None,
            keep_log: false,
        }
    }
}

/// What a plant adds to a run's recording after a real step. Nothing, until the step it waits for.
pub type PlantedSteps = fn(&ProtocolStep) -> Vec<ProtocolStep>;
/// How a run says a plant's last step, and no other, was what the trace check refused.
pub const LAST_PLANTED_STEP: &str = "the last planted step";
/// How a run says every step of a plant was allowed.
pub const PLANTED_STEPS_WENT_THROUGH: &str = "the planted steps all went through";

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
    /// This holder's database is ready, with what a restore gave it.
    Restored { node: u64, actor: String, epoch: u64 },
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
    /// The trace check (C-11): every step of the run goes through it, whatever the scenario.
    protocol: Protocol,
    recording: Recording,
    plant_fired: bool,
    log: Vec<String>,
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
            protocol: Protocol::default(),
            recording: Recording::default(),
            plant_fired: false,
            log: vec![],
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
            let step = match self.fault_step() {
                Some(step) => {
                    if self.recovering_until.values().any(|until| *until > self.transitions) {
                        self.fired_in_recovery += 1;
                    }
                    step
                }
                None => self.ordinary_step(scenario),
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
            let weight = kind.weight() * self.fault_rate;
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
        let stalled = self.options.nodes.iter().any(|n| self.cluster.paused(*n));
        let weight = |chosen: Move, usual: u32| match chosen {
            Move::Advance if stalled => STALLED_ADVANCE,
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
    /// The wake goes to the node holding the actor, or to the one ownership named, or to any.
    fn wake_steps(&self) -> Vec<Step> {
        let Some((actor, entry)) = self.cluster.wakes.first().cloned() else {
            return vec![];
        };
        let takes = self.admitting();
        let holder = takes
            .iter()
            .copied()
            .find(|n| self.cluster.activation(*n, &actor).is_some());
        let named = self
            .cluster
            .wake_routes
            .get(&actor)
            .copied()
            .filter(|n| takes.contains(n));
        match holder.or(named).or_else(|| takes.first().copied()) {
            Some(node) => vec![Step::DeliverWake { node, actor, entry }],
            None => vec![Step::LoseWake { actor, entry }],
        }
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
                up.into_iter().filter(holds).map(Step::Pause).collect()
            }
            FaultKind::Takeover => vec![Step::Advance(self.cluster.timing().lease_ms + 1)],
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
                if self.cluster.net.frames.is_empty() {
                    vec![]
                } else {
                    vec![Step::Advance(DELAYED_MS + self.fault.choose(1_000) as u64)]
                }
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
                let delta = self.fault.choose(span as usize) as i64 - WIDEST_SKEW_MS as i64;
                up.into_iter().map(|n| Step::SkewWall(n, delta)).collect()
            }
        }
    }

    // ---- One transition ----

    fn fire(&mut self, kind: FaultKind) {
        *self.fired.entry(kind).or_default() += 1;
    }
    /// What this step is, as a fault, on what it finds.
    fn note_step(&mut self, step: &Step) {
        match step {
            // Replacing a node that stopped by itself is a death, and no fault of the seed's.
            Step::Crash(n) => {
                self.deaths += 1;
                if !self.cluster.stopped(*n) {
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
            Step::Pause(_) => self.fire(FaultKind::StalledHolder),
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
            }
            _ => {}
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
        self.note_step(&step);
        self.trace.absorb(&step);
        self.transitions += 1;
        let power_lost = matches!(step, Step::PowerLoss(..));
        let taken = step.clone();
        let before = recording::before_step(&step, &self.cluster);
        let ran = self.cluster.step(step);
        // These show only once the power has gone. A run counts each of them at most once.
        for (kind, path) in [
            (FaultKind::TornWrite, "a power loss tore a file"),
            (FaultKind::LostFsync, "a power loss took what a sync had promised"),
        ] {
            if power_lost && self.cluster.coverage.contains(path) && !self.fired.contains_key(&kind) {
                self.fire(kind);
            }
        }
        let outputs = self.cluster.take_outputs();
        for output in &outputs {
            self.trace.absorb(output);
        }
        // The trace check speaks first: whatever else this step broke, what it did is judged.
        self.check_trace(&taken, before, &outputs)
            .map_err(|message| self.failure(message))?;
        ran.map_err(|message| self.failure(message))?;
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
        let checked = self.check(&events, scenario);
        checked.map_err(|message| self.failure(message))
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
            self.protocol.take_step(step).map_err(|illegal| illegal.to_string())?;
            self.plant_after(step)?;
        }
        Ok(())
    }
    /// A plant's steps after a real one. Only its last step may be refused, by the rule the plant is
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
            Output::Engine(EngineOutput::Notice(Notice::Installed { activation, .. })) => Some(Event::Restored {
                node,
                actor: activation.actor,
                epoch: activation.epoch,
            }),
            Output::Engine(EngineOutput::Owner(Effect::Restore(activation))) => {
                self.note_claim(&activation.actor, activation.holder);
                None
            }
            Output::Engine(EngineOutput::Owner(Effect::Evicted(activation) | Effect::HandedOff(activation))) => {
                if let Some(holder) = self.holders.get_mut(&activation.actor) {
                    holder.1 = true;
                }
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
