//! A whole cluster in one test, on the simulator, with the same actor code as production.
//!
//! ```ignore
//! let mut c = TestCluster::builder().nodes(2).seed(7).register::<Account>().start()?;
//! let one = c.actor::<Account>("1");
//! c.call(1, &one, Deposit { amount: 100 })?;
//! c.call(2, &one, Transfer { id: "t7".into(), to: "2".into(), amount: 10 })?;
//! c.settle();
//! ```
//!
//! One seed gives one run, so long as handlers reach the world only through their context. The determinism linter cannot see
//! an author's handler here: one that reads the real clock, or a prost `map` field, which encodes a `HashMap` in a random
//! order, makes a run irreproducible. Use `btree_map`, and run the linter on your own crate.
//!
//! Nothing outside the simulator runs under it. A real client finds no async runtime and panics, which a call reports as a
//! handler's failure with a hint, and a handler that waits on anything else is reported by name once it has been polled many
//! times. Give a handler a fake through `provide`, as `ctx.dep::<T>()` reads it.
use prost::Message as _;
use std::{
    any::Any,
    collections::{BTreeMap, BTreeSet},
    fmt,
    marker::PhantomData,
    time::Duration,
};
use temperd::frame::{self, ResponseBody, ResponseKind};
use temperd::requests::{self, Counts, Effect, Requests};
use temperd::{
    AcceptedBy, ActorRef, Builder, CallError, Delivery, MAX_ADDRESS_BYTES, Message, NeverRan,
    Registered, StartError, Timestamp,
};
use temperd_dst::exec::{ExecTuning, Op};
use temperd_dst::messaging::{End, Ending, MessagingTuning};
use temperd_dst::{Cluster, Step, Tuning};
use temperd_execution::RefuseReason;
use temperd_execution::actor::Shared;
use temperd_messaging::SendError;
use temperd_ownership::Process;

pub mod bank;
pub mod model;
pub mod schedule;
mod sim;
pub mod storm;
mod turn;

use sim::Names;
pub use sim::Sim;
use turn::Turn;

/// How many times a handler is polled before the cluster stops waking it and says so. A fake that gives way a few times needs
/// far fewer, and nothing outside the simulator can finish a real wait reliably.
const MOST_POLLS: u64 = 1_000;
/// The most steps one `settle` takes, which only a cluster that keeps finding work reaches.
const MOST_SETTLE_STEPS: usize = 400_000;
/// How much simulated time passes between looks at a call that has not ended.
const TICK: Duration = Duration::from_secs(1);
/// How much simulated time a call gets before it counts as stuck: far past every budget a default cluster has.
const MOST_CALL_TICKS: u32 = 600;
/// How long a planned restart gives a node to hand off before its process ends.
const RESTART: Duration = Duration::from_secs(5);
/// The names this crate gives messages that start outside a handler, clear of the ones a handler's messages get.
const CALLS: u64 = 1 << 40;

/// Why a cluster did not start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TestError {
    /// A check `System`'s builder makes.
    Start(StartError),
    /// This thread already holds a cluster, and a second would wait for it forever.
    TwoOnOneThread,
    /// The other clusters in this process took too long to finish.
    WaitedTooLong,
    /// The simulator refused a step.
    Harness(String),
}

impl fmt::Display for TestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Start(error) => write!(f, "{error}"),
            Self::TwoOnOneThread => write!(
                f,
                "this thread already holds a TestCluster. Clusters in one process take turns, so a second one here would wait \
                 for itself: drop the first, or run the two on different threads"
            ),
            Self::WaitedTooLong => write!(
                f,
                "the other TestClusters in this process did not finish in time"
            ),
            Self::Harness(error) => write!(f, "the simulator refused a step: {error}"),
        }
    }
}

impl std::error::Error for TestError {}

/// Sets up a test cluster.
#[derive(Debug)]
pub struct TestClusterBuilder {
    nodes: Vec<u64>,
    seed: u64,
    builder: Builder,
    execution: ExecTuning,
    messaging: MessagingTuning,
    tuning: Option<Tuning>,
    releases: Vec<(u64, Builder)>,
}

impl TestClusterBuilder {
    /// How many nodes boot, numbered from 1. Two if this is never called.
    #[must_use]
    pub fn nodes(mut self, count: u64) -> Self {
        self.nodes = (1..=count).collect();
        self
    }
    /// Which orders this run tries. One seed gives one run.
    #[must_use]
    pub const fn seed(mut self, seed: u64) -> Self {
        self.seed = seed;
        self
    }
    /// Add an actor type every node runs.
    #[must_use]
    pub fn register<A: Registered>(mut self) -> Self {
        self.builder = self.builder.register::<A>();
        self
    }
    /// Provide a value handlers reach through `ctx.dep::<T>()`, as on `System`'s builder. This is where a fake client goes.
    #[must_use]
    pub fn provide<T: Any + Send + Sync>(mut self, value: T) -> Self {
        self.builder = self.builder.provide(value);
        self
    }
    /// Execution's limits. The default is production's, with the scanner on.
    #[must_use]
    pub const fn execution(mut self, tuning: ExecTuning) -> Self {
        self.execution = tuning;
        self
    }
    /// Messaging's limits. The default is production's.
    #[must_use]
    pub const fn messaging(mut self, tuning: MessagingTuning) -> Self {
        self.messaging = tuning;
        self
    }
    /// Storage's and ownership's settings. The default is production's timing.
    #[must_use]
    pub const fn storage(mut self, tuning: Tuning) -> Self {
        self.tuning = Some(tuning);
        self
    }
    /// Another build a node can run, under this number, with its own table of actor types and provided values. Every node
    /// starts on the build this builder describes, which is release 0, and [`TestCluster::use_release`] moves one.
    #[must_use]
    pub fn release(mut self, release: u64, build: Builder) -> Self {
        self.releases.push((release, build));
        self
    }
    /// Wait for this process's other clusters to finish, boot the nodes, and let each take its lease.
    ///
    /// # Errors
    /// A check `System`'s builder makes failed, or another cluster stands in the way.
    pub fn start(self) -> Result<TestCluster, TestError> {
        let turn = Turn::take()?;
        let names = Names::default();
        let registered = self.builder.state_versions().into_keys().collect();
        let shared = shared_of(self.builder, &names, self.messaging.max_message_bytes)?;
        let mut sim = Cluster::with_shared(shared.clone());
        let mut releases = BTreeMap::new();
        sim.add_release(0, shared.clone());
        for (release, build) in self.releases {
            let types = build.state_versions().into_keys().collect();
            let values = shared_of(build, &names, self.messaging.max_message_bytes)?;
            sim.add_release(release, values.clone());
            releases.insert(release, (types, values));
        }
        let mut c = TestCluster {
            c: sim,
            releases,
            names,
            next_call: 0,
            rng: temperd_dst::Schedule::stream(self.seed, "pick"),
            nodes: self.nodes.clone(),
            seed: self.seed,
            registered,
            requests: BTreeMap::new(),
            responses: BTreeMap::new(),
            answers: BTreeMap::new(),
            shared,
            ended: BTreeMap::new(),
            requests_ended: vec![],
            stuck: BTreeSet::new(),
            answer_to: None,
            park_responses: false,
            parked: vec![],
            max_message_bytes: self.messaging.max_message_bytes,
            budget_ms: self.messaging.handler_budget_ms,
            _turn: turn,
        };
        let configure = |c: &mut TestCluster| -> Result<(), String> {
            if let Some(tuning) = self.tuning {
                c.step(Step::Configure(tuning))?;
            }
            c.step(Step::UseEngine(self.execution))?;
            c.step(Step::UseRouter(Some(self.messaging)))?;
            for node in &self.nodes {
                c.step(Step::Boot(*node))?;
            }
            // Each node has its lease before a test's first call, which on `System` is the first `.retrying()`.
            c.try_settle(|_, _| false)
        };
        configure(&mut c).map_err(TestError::Harness)?;
        Ok(c)
    }
}

/// A call that has left, which [`TestCluster::ended`] reads. Its reply has the type its message declares.
#[derive(Debug)]
pub struct Pending<M: Message> {
    id: u64,
    reply: PhantomData<fn() -> M::Reply>,
}

impl<M: Message> Pending<M> {
    /// The simulator's name for this message.
    #[must_use]
    pub const fn id(&self) -> u64 {
        self.id
    }
}

/// How a call waits, as `.retrying()` and `.timeout(d)` say on `System`'s calls.
#[derive(Clone, Copy, Debug, Default)]
pub struct Waits {
    /// Keep trying through never-ran reasons that can clear up.
    pub retrying: bool,
    /// Stop waiting after this long.
    pub timeout: Option<Duration>,
}

/// A request that ended, as `Requests` was told and what it made of that.
#[derive(Clone, Debug)]
pub struct RequestEnded {
    /// The node that made it.
    pub process: Process,
    /// The actor that made it.
    pub from: String,
    /// The simulator's name for it.
    pub id: u64,
    /// What its `Response` says.
    pub kind: ResponseKind,
    /// The label its `Response` carries.
    pub label: String,
    /// Whether its handler had started when it ended.
    pub started: bool,
}

/// A `Response` a node sent.
#[derive(Clone, Debug)]
pub struct ResponseSent {
    /// The node that sent it, which made the request.
    pub process: Process,
    /// `Requests`' name for it.
    pub call: u64,
    /// The actor it goes to.
    pub to: String,
    /// What it says.
    pub kind: ResponseKind,
    /// How it ended, once it has.
    pub result: Option<Result<(), SendError>>,
}

/// A `Response` waiting to leave. See [`TestCluster::park_responses`].
#[derive(Clone, Debug)]
pub struct Parked {
    /// The simulator's name for it.
    pub id: u64,
    /// The process that heard its request end.
    pub process: Process,
    /// What it says.
    pub kind: ResponseKind,
    /// The label it carries.
    pub label: String,
    step: Step,
}

/// Several nodes in one process, on the simulator.
#[derive(Debug)]
pub struct TestCluster {
    /// In this order: the run ends before the turn does.
    c: Cluster<Sim>,
    /// The other builds a node can run: the actor types each registers, and what its contexts reach.
    releases: BTreeMap<u64, (BTreeSet<&'static str>, Shared)>,
    names: Names,
    next_call: u64,
    rng: temperd_dst::Schedule,
    nodes: Vec<u64>,
    seed: u64,
    registered: BTreeSet<&'static str>,
    /// One core for each process. It holds only memory, so a new process on a node starts a new one, and the old one stays
    /// here only so its counts can be read.
    requests: BTreeMap<Process, Requests>,
    /// Every `Response` sent, by the simulator's name for it.
    responses: BTreeMap<u64, ResponseSent>,
    /// The actor behind each `Response`, as its request said when it left.
    answers: BTreeMap<u64, String>,
    /// What every context reaches.
    shared: Shared,
    /// How each call ended.
    ended: BTreeMap<u64, Result<Vec<u8>, SendError>>,
    /// Every request that ended, in order.
    requests_ended: Vec<RequestEnded>,
    /// Handlers this cluster stopped waking, as (node, work).
    stuck: BTreeSet<(u64, u64)>,
    /// Who made the request whose `Response` is about to leave.
    answer_to: Option<String>,
    /// While true, a `Response` waits in `parked` for a test to let it go.
    park_responses: bool,
    /// `Response`s waiting to leave, in the order `Requests` asked for them.
    parked: Vec<Parked>,
    max_message_bytes: usize,
    budget_ms: u64,
    _turn: Turn,
}

impl TestCluster {
    /// Set up a cluster: production's limits, two nodes and seed 0, unless told otherwise.
    #[must_use]
    pub fn builder() -> TestClusterBuilder {
        TestClusterBuilder {
            nodes: vec![1, 2],
            seed: 0,
            builder: Builder::default(),
            execution: ExecTuning {
                scanner: true,
                ..ExecTuning::default()
            },
            messaging: MessagingTuning::default(),
            tuning: None,
            releases: vec![],
        }
    }
    /// The address of an actor, by its key.
    #[must_use]
    pub fn actor<A: Registered>(&self, key: &str) -> ActorRef<A> {
        ActorRef::new(key)
    }
    /// The simulator under this cluster, to look at.
    #[must_use]
    pub const fn sim(&self) -> &Cluster<Sim> {
        &self.c
    }
    /// The seed this cluster started from.
    #[must_use]
    pub const fn seed(&self) -> u64 {
        self.seed
    }
    /// The nodes it booted at the start, or has booted since.
    #[must_use]
    pub fn nodes(&self) -> &[u64] {
        &self.nodes
    }
    /// One step of a schedule, and whatever the nodes' `Requests` do about it.
    ///
    /// # Errors
    /// The simulator refused it, or an audit or a core's rule failed. The trace holds the schedule that got here.
    pub fn step(&mut self, step: Step) -> Result<(), String> {
        if let Step::Boot(node) = step
            && !self.nodes.contains(&node)
        {
            self.nodes.push(node);
        }
        self.c.step(step)?;
        self.carry_out()
    }
    /// What `System` does with what a node reports.
    fn carry_out(&mut self) -> Result<(), String> {
        while !self.c.ends.is_empty() {
            for End { process, what } in std::mem::take(&mut self.c.ends) {
                self.heard(process, what)?;
            }
        }
        for core in self.requests.values() {
            core.validate()?;
        }
        let reached: Vec<&'static str> = self
            .requests
            .values()
            .flat_map(Requests::probes)
            .map(requests::Probe::name)
            .collect();
        self.c.coverage.extend(reached);
        Ok(())
    }
    /// From now on a `Response` waits for [`Self::release_response`], so a test decides the order they reach an actor's mailbox.
    /// On `System` it leaves in the step that reports its request's end.
    pub const fn park_responses(&mut self) {
        self.park_responses = true;
    }
    /// `Response`s waiting to leave, from processes still running. A crash forgets the others, as it forgets a request.
    #[must_use]
    pub fn parked_responses(&self) -> Vec<&Parked> {
        self.parked
            .iter()
            .filter(|p| self.c.process_on(p.process.node) == Some(p.process))
            .collect()
    }
    /// Let a waiting `Response` leave.
    ///
    /// # Errors
    /// Nothing waits under that name, or the simulator refused the send.
    pub fn release_response(&mut self, id: u64) -> Result<(), String> {
        let at = self
            .parked
            .iter()
            .position(|p| p.id == id)
            .ok_or_else(|| format!("no Response {id} is waiting"))?;
        let parked = self.parked.remove(at);
        self.step(parked.step)
    }
    /// A name for a message that starts here, which a trace carries. A handler's messages draw from `Names`, in the order their
    /// handlers run, so a replay of the trace names them the same.
    const fn take_call(&mut self) -> u64 {
        self.next_call += 1;
        CALLS | self.next_call
    }
    fn core(&mut self, process: Process) -> &mut Requests {
        let (limit, budget) = (self.max_message_bytes, self.budget_ms);
        self.requests
            .entry(process)
            .or_insert_with(|| Requests::new(limit, budget))
    }
    fn heard(&mut self, process: Process, what: Ending) -> Result<(), String> {
        let effects = match what {
            Ending::Call { id, result } => {
                let Some(sent) = self.responses.get_mut(&id) else {
                    self.ended.insert(id, result);
                    return Ok(());
                };
                sent.result = Some(result.clone().map(drop));
                let call = sent.call;
                self.noted_response_ended(id, &result);
                self.core(process)
                    .step(requests::Event::ResponseEnded { call, result })
            }
            Ending::Delivery {
                from,
                id,
                kept,
                result,
            } => {
                let is_request = kept.is_some();
                let effects = self.core(process).step(requests::Event::Ended {
                    from: from.clone(),
                    message: id,
                    kept,
                    result,
                });
                if is_request {
                    self.noted_request_ended(process, &from, id, &effects)?;
                    if let Some((made_by, _)) = self.names.request(id) {
                        self.answer_to = Some(made_by);
                    }
                }
                effects
            }
        };
        for effect in effects {
            if let Effect::Respond {
                call,
                to,
                body,
                budget_ms,
            } = effect
            {
                let id = self.take_call();
                let kind = read_response(&body)?.kind();
                if let Some(made_by) = self.answer_to.take() {
                    self.answers.insert(id, made_by);
                }
                self.responses.insert(
                    id,
                    ResponseSent {
                        process,
                        call,
                        to: to.clone(),
                        kind,
                        result: None,
                    },
                );
                let step = Step::Send {
                    node: process.node,
                    actor: to,
                    id,
                    program: vec![Op::Raw(body)],
                    limit_ms: None,
                    wait_ms: None,
                    has_caller: true,
                    retry_ms: Some(budget_ms),
                    live: false,
                };
                if self.park_responses {
                    let label = read_response(body_of(&step))?.label;
                    self.parked.push(Parked {
                        id,
                        process,
                        kind,
                        label,
                        step,
                    });
                } else {
                    self.c.step(step)?;
                }
            }
            // The rest are in the core's counts, as they are under `System`.
        }
        Ok(())
    }
    fn noted_request_ended(
        &mut self,
        process: Process,
        from: &str,
        id: u64,
        effects: &[Effect],
    ) -> Result<(), String> {
        let [Effect::Respond { body, .. }] = effects else {
            return Err(format!(
                "request {id} from {from} ended, and `Requests` said {effects:?} where one Response belongs"
            ));
        };
        let response = read_response(body)?;
        let started = self
            .c
            .audit
            .call(id)
            .is_some_and(temperd_dst::Call::started);
        self.requests_ended.push(RequestEnded {
            process,
            from: from.to_owned(),
            id,
            kind: response.kind(),
            label: response.label,
            started,
        });
        Ok(())
    }
    fn noted_response_ended(&mut self, id: u64, result: &Result<Vec<u8>, SendError>) {
        if result.is_err() {
            return;
        }
        let Some(sent) = self.responses.get(&id) else {
            return;
        };
        let from = sent.process.node;
        let kind = sent.kind;
        let there = self.c.audit.call(id).map(|call| call.node);
        let full = self
            .c
            .sends
            .sent
            .get(&id)
            .is_some_and(|s| s.refusals.contains(&RefuseReason::MailboxFull));
        if there.is_some_and(|node| node != from) {
            self.c.coverage.insert("a Response followed a moved actor");
        }
        if full {
            self.c
                .coverage
                .insert("a Response waited out a full mailbox");
        }
        self.c.coverage.insert(match kind {
            ResponseKind::Reply => "a Response carried a reply",
            ResponseKind::HandlerFailed => "a Response carried a handler's failure",
            ResponseKind::NeverRan => "a Response carried never-ran",
            ResponseKind::Unknown => "a Response carried unknown",
            ResponseKind::Unspecified => "a Response carried a kind nobody wrote",
        });
    }
    /// What can happen now without time moving, leaving out what `hold` keeps back.
    #[must_use]
    pub fn moving_steps(&self, hold: impl Fn(&Cluster<Sim>, &Step) -> bool) -> Vec<Step> {
        let mut steps = self.c.io_steps();
        steps.extend(self.c.net_steps());
        for &node in &self.nodes {
            steps.extend(self.c.executor_steps(node));
            if !self.c.paused(node) && self.c.next_wakeup_ms(node) == Some(0) {
                steps.push(Step::Timer(node));
            }
        }
        steps.retain(|step| !self.polled_out(step) && !hold(&self.c, step));
        steps
    }
    /// A handler that has waited through this many polls is left alone, and only its limit or a fence can end it now.
    fn polled_out(&self, step: &Step) -> bool {
        matches!(step, Step::Wake(node, work) if self.c.task_polls(*node, *work) >= MOST_POLLS)
    }
    fn note_stuck(&mut self) {
        let mut stuck = BTreeSet::new();
        for &node in &self.nodes {
            for work in self.c.outstanding(node).tasks {
                if self.c.task_polls(node, work) >= MOST_POLLS {
                    stuck.insert((node, work));
                }
            }
        }
        self.stuck = stuck;
    }
    /// Run a saved schedule, as a bare simulator would, with nothing here deciding anything: a `Response` is an ordinary step in
    /// it. Start this cluster with no nodes and the same actor types, and its steps from `sim().trace` follow its settings.
    ///
    /// # Errors
    /// The simulator refused a step, or an audit or a core's rule failed.
    pub fn replay(&mut self, steps: &[Step]) -> Result<(), String> {
        let skip = self.c.trace.len();
        self.c.replay(&steps[skip..])?;
        self.c.ends.clear();
        Ok(())
    }
    /// Run everything that can run without time moving, in the seed's order.
    ///
    /// # Panics
    /// An audit or a core's rule failed.
    pub fn settle(&mut self) {
        self.settle_holding(|_, _| false);
    }
    /// As `settle`, leaving out what `hold` keeps back, so a schedule can stop a run at the moment it wants.
    ///
    /// # Panics
    /// An audit or a core's rule failed.
    pub fn settle_holding(&mut self, hold: impl Fn(&Cluster<Sim>, &Step) -> bool) {
        let seed = self.seed;
        self.try_settle(hold)
            .unwrap_or_else(|e| panic!("seed {seed}: {e}"));
    }
    /// As `settle_holding`, with the failure handed back.
    ///
    /// # Errors
    /// An audit or a core's rule failed, or the cluster kept finding work.
    pub fn try_settle(
        &mut self,
        hold: impl Fn(&Cluster<Sim>, &Step) -> bool,
    ) -> Result<(), String> {
        for _ in 0..MOST_SETTLE_STEPS {
            let steps = self.moving_steps(&hold);
            if steps.is_empty() {
                self.note_stuck();
                return Ok(());
            }
            let step = steps[self.rng.choose(steps.len())].clone();
            self.step(step)?;
        }
        Err(format!(
            "the cluster did not settle in {MOST_SETTLE_STEPS} steps"
        ))
    }
    /// Time passes in steps of a second, with every node's timers run and everything settled after each.
    ///
    /// # Panics
    /// An audit or a core's rule failed.
    pub fn pass(&mut self, time: Duration) {
        self.pass_holding(time, |_, _| false);
    }
    /// As `pass`, leaving out what `hold` keeps back.
    ///
    /// # Panics
    /// An audit or a core's rule failed.
    pub fn pass_holding(
        &mut self,
        time: Duration,
        hold: impl Fn(&Cluster<Sim>, &Step) -> bool + Copy,
    ) {
        let seed = self.seed;
        self.try_pass(time, hold)
            .unwrap_or_else(|e| panic!("seed {seed}: {e}"));
    }
    /// As `pass_holding`, with the failure handed back.
    ///
    /// # Errors
    /// An audit or a core's rule failed.
    pub fn try_pass(
        &mut self,
        time: Duration,
        hold: impl Fn(&Cluster<Sim>, &Step) -> bool + Copy,
    ) -> Result<(), String> {
        let mut left = u64::try_from(time.as_millis()).unwrap_or(u64::MAX);
        while left > 0 {
            let by = left.min(1_000);
            left -= by;
            self.step(Step::Advance(by))?;
            for node in self.nodes.clone() {
                if self.c.booted(node) && !self.c.paused(node) {
                    self.step(Step::Timer(node))?;
                }
            }
            self.try_settle(hold)?;
        }
        Ok(())
    }
    /// A step of the bare kind a schedule writes.
    ///
    /// # Panics
    /// The simulator refused it, or an audit or a core's rule failed.
    pub fn apply(&mut self, step: Step) {
        let seed = self.seed;
        self.step(step.clone())
            .unwrap_or_else(|e| panic!("seed {seed}, {step:?}: {e}"));
    }
    /// This node's process dies. Its memory goes, its requests and their `Response`s with it, and its disk stays.
    pub fn crash(&mut self, node: u64) {
        self.apply(Step::Crash(node));
    }
    /// A node boots, on what its disk holds. A node this cluster never had joins it.
    pub fn boot(&mut self, node: u64) {
        self.apply(Step::Boot(node));
    }
    /// Start a planned handoff of every actor on this node.
    pub fn shutdown(&mut self, node: u64) {
        self.apply(Step::Shutdown(node));
    }
    /// The step that sends this message, and the name it goes under. A schedule can hold on to the step.
    ///
    /// # Errors
    /// What `System`'s call would return at once, with nothing sent.
    pub fn send_step<A, M>(
        &mut self,
        node: u64,
        to: &ActorRef<A>,
        message: &M,
        waits: Waits,
    ) -> Result<(Step, Pending<M>), CallError>
    where
        A: Registered,
        M: Message + Delivery + AcceptedBy<A>,
    {
        let registered = self
            .c
            .release_of(node)
            .filter(|release| *release != 0)
            .and_then(|release| self.releases.get(&release))
            .map_or(&self.registered, |(types, _)| types);
        if !registered.contains(A::NAME) {
            return Err(CallError::NotRegistered(A::NAME.to_owned()));
        }
        self.unchecked_send_step(node, to, message, waits)
    }
    /// As [`Self::send_step`], from a node that may not have this actor type. `System` refuses that at the call, so this is the
    /// way to reach what a node with no such type does with one: nothing an author writes can get here.
    ///
    /// # Errors
    /// What `System`'s call would return at once, with nothing sent.
    pub fn unchecked_send_step<A, M>(
        &mut self,
        node: u64,
        to: &ActorRef<A>,
        message: &M,
        waits: Waits,
    ) -> Result<(Step, Pending<M>), CallError>
    where
        A: Registered,
        M: Message + Delivery + AcceptedBy<A>,
    {
        if to.address().len() > MAX_ADDRESS_BYTES {
            return Err(CallError::NeverRan(NeverRan::TooLarge));
        }
        let body = frame::encode(&<M as Delivery>::tag(), &message.encode_to_vec())
            .map_err(|_| CallError::NeverRan(NeverRan::TooLarge))?;
        let id = self.take_call();
        let millis = |wait: Duration| u64::try_from(wait.as_millis()).unwrap_or(u64::MAX);
        let step = Step::Send {
            node,
            actor: to.address().to_owned(),
            id,
            program: vec![Op::Raw(body)],
            limit_ms: M::LIMIT.map(millis),
            wait_ms: waits.timeout.map(millis),
            has_caller: true,
            retry_ms: waits.retrying.then_some(self.budget_ms),
            live: false,
        };
        Ok((
            step,
            Pending {
                id,
                reply: PhantomData,
            },
        ))
    }
    /// Send a message and leave it on its way. Nothing moves until a schedule says so.
    ///
    /// # Errors
    /// What `System`'s call would return at once, with nothing sent.
    ///
    /// # Panics
    /// The simulator refused the send.
    pub fn send<A, M>(
        &mut self,
        node: u64,
        to: &ActorRef<A>,
        message: &M,
        waits: Waits,
    ) -> Result<Pending<M>, CallError>
    where
        A: Registered,
        M: Message + Delivery + AcceptedBy<A>,
    {
        let (step, pending) = self.send_step(node, to, message, waits)?;
        self.apply(step);
        Ok(pending)
    }
    /// How a call ended, if it has.
    #[must_use]
    pub fn ended<M: Message>(&self, call: &Pending<M>) -> Option<Result<M::Reply, CallError>> {
        let ended = self.ended.get(&call.id)?.clone();
        Some(explained(temperd::read_ending::<M>(ended)))
    }
    /// Call an actor from outside, through this node, and run the cluster until the call ends.
    ///
    /// # Errors
    /// How the call ended, as `System`'s would.
    ///
    /// # Panics
    /// An audit or a core's rule failed, or a handler this call needs is waiting on something that will never come.
    pub fn call<A, M>(
        &mut self,
        node: u64,
        to: &ActorRef<A>,
        message: M,
    ) -> Result<M::Reply, CallError>
    where
        A: Registered,
        M: Message + Delivery + AcceptedBy<A>,
    {
        self.call_with(node, to, message, Waits::default())
    }
    /// `call`, waiting as this says.
    ///
    /// # Errors
    /// How the call ended, as `System`'s would.
    ///
    /// # Panics
    /// As `call`.
    pub fn call_with<A, M>(
        &mut self,
        node: u64,
        to: &ActorRef<A>,
        message: M,
        waits: Waits,
    ) -> Result<M::Reply, CallError>
    where
        A: Registered,
        M: Message + Delivery + AcceptedBy<A>,
    {
        let call = self.send(node, to, &message, waits)?;
        self.wait_for(&call)
    }
    /// Run the cluster until this call ends.
    ///
    /// # Errors
    /// How the call ended, as `System`'s would.
    ///
    /// # Panics
    /// As `call`.
    pub fn wait_for<M: Message>(&mut self, call: &Pending<M>) -> Result<M::Reply, CallError> {
        for _ in 0..MOST_CALL_TICKS {
            self.settle();
            if let Some(ended) = self.ended(call) {
                return ended;
            }
            if let Some(what) = self.stuck_handlers().first() {
                panic!("{what}");
            }
            self.pass(TICK);
        }
        panic!(
            "message {} did not end in {MOST_CALL_TICKS} simulated seconds",
            call.id
        );
    }
    /// What this cluster stopped waking, in words.
    #[must_use]
    pub fn stuck_handlers(&self) -> Vec<String> {
        self.stuck
            .iter()
            .map(|(node, work)| {
                format!(
                    "a handler of {} on node {node} has been polled {MOST_POLLS} times and still waits. Nothing outside the \
                     simulator runs under it and nothing wakes a future here, so a real client cannot finish: give the handler \
                     a fake through `provide`",
                    self.c.task_actor_name(*node, *work).unwrap_or_default()
                )
            })
            .collect()
    }
    /// What a restore of this actor would find under this key: what its bucket holds, whatever any node believes.
    ///
    /// # Panics
    /// The stored image does not read, or the value does not decode as `T`.
    #[must_use]
    pub fn saved<T: prost::Message + Default>(&self, address: &str, key: &str) -> Option<T> {
        let bytes = self
            .c
            .restorable_value(address, key.as_bytes())
            .unwrap_or_else(|e| panic!("{address}: {e}"))?;
        Some(T::decode(bytes.as_slice()).unwrap_or_else(|e| panic!("{address}/{key}: {e}")))
    }
    /// How many times a restore's view of any actor has changed.
    #[must_use]
    pub const fn saved_changes(&self) -> u64 {
        self.c.restorable_changes()
    }
    /// What this cluster's `Requests` have counted, across every process that has run.
    #[must_use]
    pub fn request_counts(&self) -> Counts {
        let mut all = Counts::default();
        for core in self.requests.values() {
            let c = core.counts();
            all.responses_sent += c.responses_sent;
            all.responses_delivered += c.responses_delivered;
            all.responses_lost += c.responses_lost;
            all.replies_too_large += c.replies_too_large;
            all.sends_lost += c.sends_lost;
            all.bad_kept += c.bad_kept;
        }
        all
    }
    /// `Response`s on their way from processes still running: what `Requests` holds and a crash forgets.
    #[must_use]
    pub fn responses_in_flight(&self) -> usize {
        self.requests
            .iter()
            .filter(|(process, _)| self.c.process_on(process.node) == Some(**process))
            .map(|(_, core)| core.in_flight())
            .sum()
    }
    /// The actor a request left and the label it gave, as they were when it left.
    #[must_use]
    pub fn request_made(&self, id: u64) -> Option<(String, String)> {
        self.names.request(id)
    }
    /// Who made the request behind a `Response`.
    #[must_use]
    pub fn response_for(&self, id: u64) -> Option<String> {
        self.answers.get(&id).cloned()
    }
    /// Frames this cluster's nodes had no handler for.
    #[must_use]
    pub fn unknown_names(&self) -> temperd::UnknownNames {
        let mut all = temperd::unknown_names_in(&self.shared);
        for (_, shared) in self.releases.values() {
            let more = temperd::unknown_names_in(shared);
            all.messages += more.messages;
            all.timers += more.timers;
            all.types += more.types;
        }
        all
    }
    /// Note a path this run reached.
    pub fn sim_coverage(&mut self, path: &'static str) {
        self.c.coverage.insert(path);
    }
    /// Every request that has ended, in order. A request a crash forgot is not here.
    #[must_use]
    pub fn requests_ended(&self) -> &[RequestEnded] {
        &self.requests_ended
    }
    /// Every `Response` sent, by the simulator's name for it.
    #[must_use]
    pub const fn responses(&self) -> &BTreeMap<u64, ResponseSent> {
        &self.responses
    }
    /// Simulated time since the run began.
    #[must_use]
    pub const fn now(&self) -> Timestamp {
        Timestamp(self.c.wall_now())
    }
    /// This node boots on this release from now on: 0 for the build the builder described, or a number given to
    /// [`TestClusterBuilder::release`].
    pub fn use_release(&mut self, node: u64, release: u64) {
        self.apply(Step::UseRelease { node, release });
    }
    /// This node's process dies and comes back on this release. Its lease is live at once, and any record naming it still does.
    pub fn crash_onto(&mut self, node: u64, release: u64) {
        self.crash(node);
        self.use_release(node, release);
        self.boot(node);
        self.settle();
    }
    /// A planned restart onto this release: this node hands off what it holds, stops, and comes back.
    pub fn restart_onto(&mut self, node: u64, release: u64) {
        self.shutdown(node);
        self.settle();
        self.pass(RESTART);
        // A node that shut down has finished, so its process ends and it comes back.
        self.crash(node);
        self.use_release(node, release);
        self.boot(node);
        self.settle();
    }
    /// Stop every node, and run a different build against the same bucket: the same bucket and disks, with this table of actor
    /// types and these provided values. Boot its nodes afterwards.
    ///
    /// # Errors
    /// A check `System`'s builder makes failed.
    ///
    /// # Panics
    /// A node could not stop.
    pub fn new_release(&mut self, build: TestClusterBuilder) -> Result<(), TestError> {
        for node in self.nodes.clone() {
            if self.c.booted(node) {
                self.crash(node);
            }
        }
        self.registered = build.builder.state_versions().into_keys().collect();
        let shared = shared_of(build.builder, &self.names, self.max_message_bytes)?;
        self.c.add_release(0, shared.clone());
        self.c.set_shared(shared.clone());
        self.shared = shared;
        Ok(())
    }
}

/// What every context on every node reaches. A simulated body holds 8 bytes more than a real one, so a handler's limit stops
/// that much sooner, and a message that a handler is told fits does fit.
fn shared_of(builder: Builder, names: &Names, limit: usize) -> Result<Shared, TestError> {
    builder
        .provide(names.clone())
        .message_limit(limit.saturating_sub(sim::NAME_BYTES))
        .into_shared()
        .map_err(TestError::Start)
}

fn body_of(step: &Step) -> &[u8] {
    match step {
        Step::Send { program, .. } => match program.as_slice() {
            [Op::Raw(body)] => body,
            _ => &[],
        },
        _ => &[],
    }
}

fn read_response(body: &[u8]) -> Result<ResponseBody, String> {
    let (_, value) = frame::decode(body)?;
    ResponseBody::decode(value).map_err(|e| e.to_string())
}

/// A real client panics at its first await under the simulator, and this says why.
fn explained<T>(ended: Result<T, CallError>) -> Result<T, CallError> {
    ended.map_err(|error| match error {
        CallError::Handler(text) if text.contains("no reactor running") => CallError::Handler(format!(
            "{text} (under the simulator no async runtime runs, so a real client cannot work here: give the handler a fake \
             through `provide`)"
        )),
        other => other,
    })
}
