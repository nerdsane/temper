//! The simulator's surface, with nothing behind it yet. Scenarios are written against this first
//! and must fail on their assertions until the simulator exists.
#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::marker::PhantomData;

pub use temper_host::Hosted;
use temper_kernel::ActorMachine;
pub use temperd_dst::{IoId, Schedule, Step};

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
    /// This holder's database is ready, with what a restore gave it.
    Restored { node: u64, actor: String, epoch: u64 },
}

/// One node, as checks inside it see it.
#[derive(Debug)]
pub struct NodeView<'a> {
    id: u64,
    marker: PhantomData<&'a ()>,
}
impl NodeView<'_> {
    #[must_use]
    pub const fn id(&self) -> u64 {
        self.id
    }
    #[must_use]
    pub const fn paused(&self) -> bool {
        false
    }
    #[must_use]
    pub fn actors(&self) -> Vec<String> {
        vec![]
    }
    /// Some run holds this actor's handler slot here.
    #[must_use]
    pub const fn run_open(&self, _actor: &str) -> bool {
        false
    }
    /// The earliest timer this node knows the actor has.
    #[must_use]
    pub const fn earliest_timer_ms(&self, _actor: &str) -> Option<u64> {
        None
    }
    /// Committed rows under a prefix. `None` while a handler has the database open.
    pub const fn rows(&self, _actor: &str, _prefix: &[u8]) -> Result<Option<Vec<(Vec<u8>, Vec<u8>)>>, String> {
        Ok(None)
    }
}

/// Every node at one moment.
#[derive(Debug)]
pub struct World<'a> {
    marker: PhantomData<&'a ()>,
}
impl World<'_> {
    /// The nodes up now.
    #[must_use]
    pub fn nodes(&self) -> Vec<NodeView<'_>> {
        vec![]
    }
    /// The epoch the bucket's owner record names, which a claim moves.
    #[must_use]
    pub const fn owner_epoch(&self, _actor: &str) -> Option<u64> {
        None
    }
    /// Simulated time since the run began.
    #[must_use]
    pub const fn elapsed_ms(&self) -> u64 {
        0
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

/// The node a step happens on, if it happens on one.
#[must_use]
pub fn node_of(step: &Step) -> Option<u64> {
    match step {
        Step::Apply(id) | Step::Deliver(id) | Step::Lose(id) | Step::Drop(id) | Step::Timeout(id) => {
            Some(id.process().node)
        }
        Step::Poll(n, _)
        | Step::Wake(n, _)
        | Step::Block(n, _)
        | Step::Unblock(n, _)
        | Step::Work(n, _)
        | Step::Report(n, _)
        | Step::FailDisk(n, _)
        | Step::Timer(n)
        | Step::NetOpen(n, _)
        | Step::NetRefuseOpen(n, _)
        | Step::NetBreak(n, _)
        | Step::NetStall(n, _) => Some(*n),
        Step::DeliverWake { node, .. } => Some(*node),
        _ => None,
    }
}

/// One run of one seed.
#[derive(Debug)]
pub struct Sim<M> {
    machine: PhantomData<M>,
}
impl<M: ActorMachine + Default + Send + 'static> Sim<M> {
    pub fn start(_seed: u64, _options: Options) -> Result<Self, Failure> {
        Ok(Self { machine: PhantomData })
    }
    /// Run the seed's schedule under this scenario.
    pub fn run(&mut self, _scenario: &mut impl Scenario) -> Result<(), Failure> {
        Ok(())
    }
    /// Send a message now, from this node.
    pub fn send(
        &mut self,
        _from: u64,
        _actor: &str,
        _body: &[u8],
        _scenario: &mut impl Scenario,
    ) -> Result<(), Failure> {
        Ok(())
    }
    /// Take one step exactly as written.
    pub fn apply(&mut self, _step: Step, _scenario: &mut impl Scenario) -> Result<(), Failure> {
        Ok(())
    }
    /// Take seeded fault-free steps that `allowed` lets through, until `until` holds.
    pub fn drive(
        &mut self,
        _scenario: &mut impl Scenario,
        _allowed: impl Fn(&Step) -> bool,
        _until: impl Fn(&World<'_>) -> bool,
    ) -> Result<bool, Failure> {
        Ok(false)
    }
    /// Time passes on these nodes in small moves, with their timers running.
    pub fn pass(&mut self, _ms: u64, _nodes: &[u64], _scenario: &mut impl Scenario) -> Result<(), Failure> {
        Ok(())
    }
    /// The hash of every step and everything every node said.
    #[must_use]
    pub fn trace_hash(&self) -> String {
        "0000000000000000".to_owned()
    }
    /// How often each fault kind fired.
    #[must_use]
    pub const fn fired(&self) -> BTreeMap<FaultKind, u64> {
        BTreeMap::new()
    }
    /// Faults that landed while some node was recovering from a restart.
    #[must_use]
    pub const fn fired_in_recovery(&self) -> u64 {
        0
    }
    /// The run tested what a run is for: real handlers on several nodes.
    pub fn self_check(&self) -> Result<(), String> {
        Err("no transitions ran".to_owned())
    }
    /// The nodes that ran a handler.
    #[must_use]
    pub const fn nodes_that_ran(&self) -> usize {
        0
    }
    /// The world as it stands.
    #[must_use]
    pub const fn world(&self) -> World<'_> {
        World { marker: PhantomData }
    }
}
