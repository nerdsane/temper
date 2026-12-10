//! One `Execution` and one `Node`, working as one. Both the simulator and production call
//! only this.
//!
//! The two sides never call each other. Each one's output becomes the other's input here,
//! as `Node` does for its two cores, and everything that touches the outside world leaves
//! as an [`Output`]. `step` is a pure function of the engine's state and its input, so a
//! recorded list of inputs replays to the same outputs.
use crate::{
    Config, FirePace, LibraryRun, Message, MessageId, Outcome, Outgoing, RefuseReason, RunResult,
    TimerChange, TimerReport,
    core::{Effect, Event, Execution},
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use temperd_ownership::{
    Activation, Effect as OwnerEffect, Event as OwnerEvent, GiveUpResult, Now, Process,
    store::{Operation, Response},
};
use temperd_storage::{
    core::Built,
    failure::Failure,
    names::Plan,
    node::{Input as NodeInput, IoId, Node, Notice, Output as NodeOutput},
};
use temperd_timers::{Effect as TimerEffect, Event as TimerEvent, Timers};

#[derive(Clone, Debug)]
pub enum Input {
    /// Start the node: ownership begins taking its lease. `nonce` is drawn at random for this start alone.
    Boot {
        nonce: u128,
    },
    Receive(Message),
    /// Write this record to name no owner, if Execution has no slot for the actor.
    GiveUp {
        actor: String,
        etag: String,
        epoch: u64,
    },
    /// Deadlines, the idle timer, the wait for room, and every timer in `Node`.
    Timer,
    /// Start a planned handoff of every actor.
    Shutdown,
    /// The bucket answered.
    Completed(IoId, Response),
    /// The executor finished something.
    Done(Done),
    /// A wake for an actor this node may hold. See [`Output::Wake`].
    Wake {
        actor: String,
        entry: String,
    },
    /// A wake this node's scan found never left this node. See [`Output::Wake`].
    WakeNotSent {
        entry: String,
    },
    /// Load this actor with no message and no entry to do it.
    Load {
        actor: String,
    },
    /// Load this actor to read it, as `Load` does. If this load is what activates it, it goes as soon as it is idle, until
    /// a commit that moves its log, a timer, a pin, an entry held or another load reaches it.
    LoadToRead {
        actor: String,
    },
    /// Run one scan now, regardless of time. Model-based tests place a scan with this.
    Scan,
    /// Tell ownership something the seam's node part decided: a change adopted, a lease taken away.
    Owner(OwnerEvent),
    /// Keep this actor loaded, however long it is idle, until it is let go.
    Pin {
        actor: String,
    },
    /// Stop keeping this actor loaded: its idle time starts now.
    Unpin {
        actor: String,
    },
    /// Let this actor go as soon as it has nothing to do, whatever its idle time.
    LetGo {
        actor: String,
    },
    /// What a start hook read of the app's pointer from its control actor's holder. An error means
    /// it could not tell, so the activation does not serve.
    PointerRead {
        activation: Activation,
        pointer: Result<Option<Vec<u8>>, String>,
    },
}

/// Something the executor does and reports back with a [`Done`], in any order it likes.
/// `DropInstance`, `CloseDb` and `CloseAll` have no report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Work {
    Install {
        work: u64,
        activation: Activation,
        plan: Option<Plan>,
        objects: Vec<Vec<u8>>,
    },
    Reuse {
        work: u64,
        activation: Activation,
    },
    /// Run the activation hook.
    Build {
        work: u64,
        activation: Activation,
    },
    /// Run a handler.
    Start {
        work: u64,
        activation: Activation,
        message: Message,
    },
    /// Fire the next due timer, choosing its row inside the run's transaction.
    StartTimer {
        work: u64,
        activation: Activation,
        now_ms: u64,
    },
    /// A run with no author code.
    StartLibrary {
        work: u64,
        activation: Activation,
        run: LibraryRun,
        now_ms: u64,
    },
    /// Stop a handler or a hook at its next await.
    Cancel {
        work: u64,
    },
    Commit {
        work: u64,
        actor: String,
        /// Name this entry as current in the commit, if it changes.
        current: Option<Option<String>>,
    },
    Rollback {
        work: u64,
        actor: String,
    },
    /// One pass of the capturer.
    Capture {
        work: u64,
        activation: Activation,
        txid: u64,
        snapshot: bool,
    },
    Checkpoint {
        work: u64,
        activation: Activation,
    },
    /// Clear the way for the next commit to start the log over.
    Compact {
        work: u64,
        activation: Activation,
    },
    /// Forget any instance this actor has here.
    DropInstance(String),
    /// Let one actor's database go. Work that holds it keeps its files open.
    CloseDb(String),
    CloseAll,
}

/// A result from the executor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Done {
    Installed {
        work: u64,
        activation: Activation,
        reused: bool,
        plan: Option<Plan>,
        file: Built,
    },
    InstallFailed {
        work: u64,
        activation: Activation,
        reason: Failure,
    },
    Built {
        work: u64,
        activation: Activation,
        change: TimerChange,
        /// What the instance says of how its start went.
        said: Vec<u8>,
        /// How its overdue timers are kept to a pace.
        pace: Option<FirePace>,
    },
    BuildFailed {
        work: u64,
        activation: Activation,
        error: Failure,
    },
    Returned {
        work: u64,
        result: RunResult,
        sends: Vec<Outgoing>,
        /// What the handler noted (`Actor::told`), told with its commit once confirmed.
        notes: Vec<Vec<u8>>,
        timers: TimerReport,
    },
    /// The future is gone.
    Ended {
        work: u64,
    },
    Committed {
        work: u64,
        seq: u64,
        log_frames: u64,
    },
    CommitFailed {
        work: u64,
        error: String,
    },
    RolledBack {
        work: u64,
        seq: u64,
        /// Storage had rolled it back at the database's size cap.
        at_its_cap: bool,
    },
    RollbackFailed {
        work: u64,
        error: String,
    },
    CaptureBuilt {
        work: u64,
        activation: Activation,
        file: Built,
    },
    /// The pass found nothing new.
    NoFile {
        work: u64,
        activation: Activation,
    },
    CaptureFailed {
        work: u64,
        activation: Activation,
        reason: Failure,
    },
    Checkpointed {
        work: u64,
        activation: Activation,
        ran: bool,
    },
    CheckpointFailed {
        work: u64,
        activation: Activation,
        reason: Failure,
    },
    Compacted {
        work: u64,
        activation: Activation,
        ok: bool,
    },
    CompactFailed {
        work: u64,
        activation: Activation,
        reason: Failure,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Output {
    /// To the bucket.
    Send(IoId, Operation),
    /// To the executor.
    Work(Work),
    Reply {
        message: MessageId,
        outcome: Outcome,
    },
    Deliver {
        from: String,
        message: Outgoing,
    },
    Refuse {
        message: MessageId,
        reason: RefuseReason,
    },
    GaveUp {
        actor: String,
        result: GiveUpResult,
    },
    /// For observers: what ownership decided.
    Owner(OwnerEffect),
    /// For observers: what storage did.
    Notice(Notice),
    /// For observers: this message's outcome now waits in the gate under this ticket, which
    /// is the reply number `Node` knows it by. A run with no caller has no message.
    Held {
        activation: Activation,
        ticket: u64,
        message: Option<MessageId>,
        retire: Vec<String>,
    },
    /// A scan found this entry due, for an actor not loaded here. Under `Router` this becomes a send
    /// of kind wake, which chooses the node. Whoever gets this hands it to one engine as
    /// [`Input::Wake`], and losing it does no harm: the entry stays and a later scan sends it again.
    Wake {
        actor: String,
        entry: String,
    },
    /// For observers: a wake's load was refused. The entry stays, and a later scan tries again.
    WakeRefused {
        actor: String,
    },
    /// Ownership names this node for an actor a wake could not load. Messaging uses this as it
    /// uses a route for a message.
    WakeMoved {
        actor: String,
        node: u64,
        address: String,
    },
    /// A wake has reached this actor on this node, loaded or claimed, and it ends here.
    WakeTaken {
        actor: String,
    },
    /// For observers: this run took this entry's name, and its commit waits for the bucket.
    EntryTaken {
        work: u64,
        key: String,
    },
    /// For observers: an activation's hook ended, with what its instance says of how its start
    /// went, or why there is no instance.
    StartEnded {
        activation: Activation,
        ended: Result<Vec<u8>, Failure>,
    },
    /// A start hook wants the app's pointer from its control actor's holder. Messaging asks, and
    /// [`Input::PointerRead`] brings the answer.
    PointerWanted {
        activation: Activation,
        control: String,
    },
    /// The start hook ran for this holder. It stored the first snapshot, in that the first file of
    /// the epoch is first in line for the bucket and no reply can leave before it lands, or did not.
    /// It found this holder still the owner, or did not. `pointer` is what it read of the app's pointer.
    StartHook {
        activation: Activation,
        snapshot_stored: bool,
        still_owner: bool,
        pointer: Option<Vec<u8>>,
    },
    /// A commit of this activation passed its ownership check, with its files in the bucket.
    Confirmed {
        activation: Activation,
        seq: u64,
        /// What the run behind it noted.
        notes: Vec<Vec<u8>>,
        /// Where its time went, for telemetry.
        times: crate::core::CommitTimes,
    },
    /// For observers: this activation is ready to run, and its wake went so, for telemetry.
    Woke {
        activation: Activation,
        times: crate::core::WakeTimes,
    },
    /// For observers: a run failed at its database's size cap, so this actor runs nothing for this long, and each
    /// message for it is refused.
    AtItsCap {
        activation: Activation,
        wait_ms: u64,
    },
}

#[derive(Debug)]
enum Todo {
    Core(Event),
    Node(NodeInput),
    Timers(TimerEvent),
}

/// What the engine knows of one actor's log, which it hears of at each commit.
#[derive(Clone, Copy, Debug, Default)]
struct Log {
    frames: u64,
    /// Frames, and the time, at the last checkpoint this engine asked for.
    tried_frames: u64,
    tried_ms: u64,
}

#[derive(Debug)]
pub struct Engine {
    core: Execution,
    node: Node,
    timers: Timers,
    checkpoint_pages: u64,
    checkpoint_ms: u64,
    compact_retry_ms: u64,
    /// The one piece of work on each actor's capturer.
    capturer: BTreeMap<String, u64>,
    /// A close waiting for its actor's capturer.
    closes: BTreeMap<String, Activation>,
    /// Actors that may have commits no file holds yet.
    uncaptured: BTreeSet<String>,
    logs: BTreeMap<String, Log>,
    /// Actors whose logs may have reached the limit.
    full: BTreeSet<String>,
    /// When a compaction that could not finish may be tried again.
    compact_retry_at: BTreeMap<String, u64>,
    /// The newest commit told as confirmed, or the one each actor was restored at.
    confirmed: BTreeMap<String, u64>,
    todo: VecDeque<Todo>,
    out: Vec<Output>,
}

impl Engine {
    pub fn new(
        process: Process,
        address: impl Into<String>,
        config: Config,
        storage: temperd_storage::Config,
    ) -> Self {
        let node = Node::new(process, address, storage);
        Self {
            core: Execution::new(config),
            node: if config.seam { node.with_seam() } else { node },
            timers: Timers::new(config.timers, process),
            checkpoint_pages: storage.checkpoint_pages as u64,
            checkpoint_ms: storage.checkpoint_ms,
            compact_retry_ms: config.compact_retry_ms,
            capturer: BTreeMap::new(),
            closes: BTreeMap::new(),
            uncaptured: BTreeSet::new(),
            logs: BTreeMap::new(),
            full: BTreeSet::new(),
            compact_retry_at: BTreeMap::new(),
            confirmed: BTreeMap::new(),
            todo: VecDeque::new(),
            out: vec![],
        }
    }
    /// The actor types this node's leases list from now on.
    pub fn set_actor_types(&mut self, types: Vec<String>) {
        self.node.set_actor_types(types);
    }
    #[must_use]
    pub const fn node(&self) -> &Node {
        &self.node
    }
    #[must_use]
    pub const fn execution(&self) -> &Execution {
        &self.core
    }
    #[must_use]
    pub const fn timers(&self) -> &Timers {
        &self.timers
    }
    /// This actor's close waits for its capturer.
    #[must_use]
    pub fn close_waits(&self, actor: &str) -> bool {
        self.closes.contains_key(actor)
    }
    /// The delay until the next timer anywhere in here.
    #[must_use]
    pub fn next_wakeup_ms(&self, now: Now) -> Option<u64> {
        let mut soonest = None;
        let mut due = |delay: Option<u64>| {
            if let Some(delay) = delay {
                soonest = Some(soonest.map_or(delay, |s: u64| s.min(delay)));
            }
        };
        due(self.core.next_wakeup_ms(now));
        due(self.node.next_wakeup_ms(now));
        due(self.timers.next_wakeup_ms(now));
        // A busy actor's log asks for no timer: the step that ends its work looks at it.
        for (_, log) in self
            .logs
            .iter()
            .filter(|(actor, log)| log.frames != log.tried_frames && !self.busy(actor))
        {
            due(Some(
                (log.tried_ms + self.checkpoint_ms).saturating_sub(now.mono_ms),
            ));
        }
        // A reset that cannot run yet asks for none either: the step that frees it looks again.
        for (_, at) in self
            .compact_retry_at
            .iter()
            .filter(|(actor, _)| self.may_reset_log(actor))
        {
            due(Some(at.saturating_sub(now.mono_ms)));
        }
        soonest
    }

    pub fn step(&mut self, now: Now, input: Input) -> Vec<Output> {
        let a_look = matches!(input, Input::Timer);
        match input {
            Input::Boot { nonce } => self.tell_node(NodeInput::Owner(OwnerEvent::Start { nonce })),
            Input::Receive(m) => self.tell_core(Event::Receive(m)),
            Input::GiveUp { actor, etag, epoch } => {
                if self.core.holds(&actor) {
                    self.out.push(Output::GaveUp {
                        actor,
                        result: GiveUpResult::Changed,
                    });
                } else {
                    self.tell_node(NodeInput::Owner(OwnerEvent::GiveUp { actor, etag, epoch }));
                }
            }
            Input::Timer => {
                // Ownership looks first, and what it decides (a stop, an actor lost) reaches the core and the timers
                // before their own looks, so neither starts or sends anything for a node or actor it has just lost.
                for output in self.node.step(now, NodeInput::Timer) {
                    self.node_output(output);
                }
                self.tell_core(Event::Timer);
                self.tell_timers(TimerEvent::Timer);
            }
            Input::Shutdown => self.tell_core(Event::Shutdown),
            Input::Completed(IoId::Timers(id), response) => {
                self.tell_timers(TimerEvent::Completed { id, response });
            }
            Input::Completed(id, response) => self.tell_node(NodeInput::Completed(id, response)),
            Input::Done(done) => self.done(done),
            Input::Wake { actor, entry } => {
                self.tell_timers(TimerEvent::WakeArrived { actor, entry })
            }
            Input::WakeNotSent { entry } => self.tell_timers(TimerEvent::WakeNotSent { entry }),
            Input::Load { actor } => self.tell_core(Event::WakeLoad(actor)),
            Input::LoadToRead { actor } => self.tell_core(Event::LoadToRead(actor)),
            Input::Scan => self.tell_timers(TimerEvent::ScanNow),
            Input::Owner(event) => self.tell_node(NodeInput::Owner(event)),
            Input::Pin { actor } => self.tell_core(Event::Pin(actor)),
            Input::Unpin { actor } => self.tell_core(Event::Unpin(actor)),
            Input::LetGo { actor } => self.tell_core(Event::LetGo(actor)),
            Input::PointerRead {
                activation,
                pointer,
            } => {
                if self.current(&activation) {
                    match pointer {
                        Ok(pointer) => self.hook_ran(activation, true, pointer),
                        // It read nothing, so it says nothing of the pointer, and the load fails.
                        Err(_) => self.tell_core(Event::HookFailed(activation)),
                    }
                }
            }
        }
        loop {
            self.run(now);
            self.schedule(now);
            // A run or ticket that ended in this look at the timers can make room for an overdue timer its pace turned
            // away, which only a look asks again. The core took this look before that, so the one it owes now is taken
            // here, and the step leaves nothing due at once. Each owed look follows an end of a run this group counted,
            // and a run started here ends in a later step, so this asks again only finitely often.
            if a_look && self.todo.is_empty() && self.core.owes_a_look(now) {
                self.tell_core(Event::Timer);
                self.tell_timers(TimerEvent::Timer);
            }
            if self.todo.is_empty() {
                break;
            }
        }
        std::mem::take(&mut self.out)
    }

    fn tell_core(&mut self, event: Event) {
        self.todo.push_back(Todo::Core(event));
    }
    fn tell_node(&mut self, input: NodeInput) {
        self.todo.push_back(Todo::Node(input));
    }
    fn tell_timers(&mut self, event: TimerEvent) {
        self.todo.push_back(Todo::Timers(event));
    }
    fn work(&mut self, work: Work) {
        self.out.push(Output::Work(work));
    }
    fn storage_failed(&mut self, activation: Activation) {
        self.tell_core(Event::StorageFailed(activation.clone()));
        self.tell_node(NodeInput::Owner(OwnerEvent::StorageFailed(activation)));
    }
    fn current(&self, a: &Activation) -> bool {
        self.node.activation(&a.actor) == Some(a)
    }

    fn run(&mut self, now: Now) {
        while let Some(todo) = self.todo.pop_front() {
            match todo {
                Todo::Core(event) => {
                    for effect in self.core.step(now, event) {
                        self.effect(now, effect);
                    }
                }
                Todo::Node(input) => {
                    for output in self.node.step(now, input) {
                        self.node_output(output);
                    }
                }
                Todo::Timers(event) => {
                    for effect in self.timers.step(now, event) {
                        self.timer_effect(effect);
                    }
                }
            }
        }
    }

    // ---- Execution's effects ----

    fn effect(&mut self, now: Now, effect: Effect) {
        match effect {
            Effect::Claim { actor, known } => {
                self.tell_node(NodeInput::Owner(OwnerEvent::Claim { actor, known }));
            }
            Effect::Close(a) => {
                if self.capturer.contains_key(&a.actor) {
                    self.closes.insert(a.actor.clone(), a);
                } else {
                    self.close(now, a);
                }
            }
            Effect::Evict(a) => {
                let result = self.node.evict(now, &a);
                self.finish_closing(a, result);
            }
            Effect::Handoff(a) => {
                let result = self.node.hand_off(now, &a);
                self.finish_closing(a, result);
            }
            Effect::Hold {
                activation,
                ticket,
                message,
                seq,
                retire,
            } => {
                self.uncaptured.insert(activation.actor.clone());
                self.out.push(Output::Held {
                    activation: activation.clone(),
                    ticket,
                    message,
                    retire,
                });
                self.tell_node(NodeInput::Handled {
                    activation,
                    reply: ticket,
                    seq,
                });
            }
            Effect::StartHook(activation) => {
                self.tell_node(NodeInput::Owner(OwnerEvent::Recheck(activation)));
            }
            Effect::Confirmed {
                activation,
                seq,
                notes,
                times,
            } => {
                let last = self.confirmed.entry(activation.actor.clone()).or_default();
                if seq > *last {
                    *last = seq;
                    self.out.push(Output::Confirmed {
                        activation,
                        seq,
                        notes,
                        times,
                    });
                }
            }
            Effect::Build { work, activation } => self.work(Work::Build { work, activation }),
            Effect::Start {
                work,
                activation,
                message,
            } => self.work(Work::Start {
                work,
                activation,
                message,
            }),
            Effect::StartTimer {
                work,
                activation,
                now_ms,
            } => self.work(Work::StartTimer {
                work,
                activation,
                now_ms,
            }),
            Effect::StartLibrary {
                work,
                activation,
                run,
                now_ms,
            } => self.work(Work::StartLibrary {
                work,
                activation,
                run,
                now_ms,
            }),
            Effect::Cancel { work } => self.work(Work::Cancel { work }),
            Effect::Commit {
                work,
                actor,
                current,
            } => self.work(Work::Commit {
                work,
                actor,
                current,
            }),
            Effect::Rollback { work, actor } => self.work(Work::Rollback { work, actor }),
            Effect::DropInstance(actor) => self.work(Work::DropInstance(actor)),
            Effect::Reply { message, outcome } => self.out.push(Output::Reply { message, outcome }),
            Effect::Deliver { from, message } => self.out.push(Output::Deliver { from, message }),
            Effect::Refuse { message, reason } => self.out.push(Output::Refuse { message, reason }),
            Effect::Woke { activation, times } => self.out.push(Output::Woke { activation, times }),
            Effect::AtItsCap {
                activation,
                wait_ms,
            } => self.out.push(Output::AtItsCap {
                activation,
                wait_ms,
            }),
            Effect::Loaded { activation, change } => {
                self.tell_timers(TimerEvent::Loaded { activation, change });
            }
            Effect::Unloaded(activation) => self.tell_timers(TimerEvent::Unloaded(activation)),
            Effect::PlanEntry {
                work,
                activation,
                change,
                moving,
            } => self.tell_timers(TimerEvent::Plan {
                work,
                activation,
                change,
                moving,
            }),
            Effect::TimersCommitted { activation, change } => {
                self.tell_timers(TimerEvent::Committed { activation, change });
            }
            Effect::Observed {
                activation,
                change,
                moving,
            } => self.tell_timers(TimerEvent::Observed {
                activation,
                change,
                moving,
            }),
            Effect::Abandoned { activation, work } => {
                self.tell_timers(TimerEvent::Abandoned { activation, work });
            }
            Effect::Retire(entries) => self.tell_timers(TimerEvent::Retire(entries)),
            Effect::WakeMoved {
                actor,
                node,
                address,
            } => {
                self.out.push(Output::WakeMoved {
                    actor,
                    node,
                    address,
                });
            }
            Effect::WakeClaimed(actor) => self.out.push(Output::WakeTaken { actor }),
            Effect::WakeRefused(actor) => {
                self.out.push(Output::WakeRefused {
                    actor: actor.clone(),
                });
                self.tell_timers(TimerEvent::LoadRefused(actor));
            }
        }
    }

    // ---- The Timers core's effects ----

    fn timer_effect(&mut self, effect: TimerEffect) {
        match effect {
            TimerEffect::Send(id, operation) => {
                self.out.push(Output::Send(IoId::Timers(id), operation));
            }
            TimerEffect::Due(a) => self.tell_core(Event::TimerDue(a)),
            TimerEffect::Reconcile(a) => self.tell_core(Event::ReconcileWanted(a)),
            TimerEffect::Planned {
                work,
                current,
                retire,
                wait,
            } => {
                if let (true, Some(Some(key))) = (wait, &current) {
                    self.out.push(Output::EntryTaken {
                        work,
                        key: key.clone(),
                    });
                }
                self.tell_core(Event::Planned {
                    work,
                    current,
                    retire,
                    wait,
                });
            }
            TimerEffect::EntryStored { work } => self.tell_core(Event::EntryStored { work }),
            TimerEffect::EntryFailed { work } => self.tell_core(Event::EntryFailed { work }),
            // An actor loaded here needs no routing.
            TimerEffect::Wake { actor, entry } => {
                let here = self
                    .core
                    .view(&actor)
                    .is_some_and(|v| v.stage != crate::core::Stage::Waiting);
                if here {
                    self.tell_timers(TimerEvent::WakeArrived { actor, entry });
                } else {
                    self.out.push(Output::Wake { actor, entry });
                }
            }
            TimerEffect::Load(actor) => self.tell_core(Event::WakeLoad(actor)),
            TimerEffect::WakeTaken(actor) => self.out.push(Output::WakeTaken { actor }),
            TimerEffect::WakeDropped(actor) => self.out.push(Output::WakeRefused { actor }),
            TimerEffect::Cleanup { activation, entry } => {
                self.tell_core(Event::CleanupWanted { activation, entry });
            }
        }
    }
    fn close(&mut self, now: Now, a: Activation) {
        match self.node.close(now, &a) {
            Ok(outputs) => {
                for output in outputs {
                    self.node_output(output);
                }
            }
            Err(_) => self.tell_core(Event::CloseRefused(a)),
        }
    }
    fn finish_closing(&mut self, a: Activation, result: Result<Vec<NodeOutput>, String>) {
        match result {
            Ok(outputs) => {
                for output in outputs {
                    self.node_output(output);
                }
            }
            Err(_) => self.storage_failed(a),
        }
    }

    // ---- Node's outputs ----

    fn node_output(&mut self, output: NodeOutput) {
        match output {
            NodeOutput::Send(id, operation) => self.out.push(Output::Send(id, operation)),
            NodeOutput::Owner(effect) => self.owner_effect(effect),
            NodeOutput::Storage(notice) => {
                match &notice {
                    Notice::Installed { activation, .. } => {
                        let restored_at = self.node.status(&activation.actor).committed_seq;
                        self.confirmed.insert(activation.actor.clone(), restored_at);
                        self.tell_core(Event::Restored {
                            activation: activation.clone(),
                            seq: restored_at,
                        });
                        if !self.core.start_after_snapshot() {
                            self.tell_core(Event::Installed(activation.clone()));
                        }
                    }
                    // Its first file is in the bucket, which is what its start was waiting for. Without the seam
                    // nothing else rechecks the owner, so the hook waits for that here.
                    Notice::Durable { activation, .. }
                        if self.core.start_after_snapshot() && self.core.restoring(activation) =>
                    {
                        if self.core.seam() {
                            self.tell_core(Event::Installed(activation.clone()));
                        } else {
                            self.tell_node(NodeInput::Owner(OwnerEvent::Recheck(
                                activation.clone(),
                            )));
                        }
                    }
                    Notice::FinalStored(activation) => {
                        self.tell_core(Event::FinalStored(activation.clone()));
                    }
                    Notice::Failed { activation, .. } => {
                        self.tell_core(Event::StorageFailed(activation.clone()));
                    }
                    _ => {}
                }
                self.out.push(Output::Notice(notice));
            }
            NodeOutput::Install {
                activation,
                plan,
                objects,
            } => {
                let work = self.core.track(&activation.actor);
                self.work(Work::Install {
                    work,
                    activation,
                    plan,
                    objects,
                });
            }
            NodeOutput::Reuse(activation) => {
                let work = self.core.track(&activation.actor);
                self.work(Work::Reuse { work, activation });
            }
            NodeOutput::Capture {
                activation,
                txid,
                snapshot,
            } => self.capture(activation, txid, snapshot),
            NodeOutput::CloseDb(actor) => {
                self.forget(&actor);
                self.work(Work::CloseDb(actor));
            }
            NodeOutput::CloseAll => {
                self.uncaptured.clear();
                self.logs.clear();
                self.full.clear();
                self.compact_retry_at.clear();
                self.closes.clear();
                self.confirmed.clear();
                self.work(Work::CloseAll);
            }
        }
    }
    fn forget(&mut self, actor: &str) {
        self.uncaptured.remove(actor);
        self.logs.remove(actor);
        self.full.remove(actor);
        self.compact_retry_at.remove(actor);
        self.closes.remove(actor);
        self.confirmed.remove(actor);
    }
    fn owner_effect(&mut self, effect: OwnerEffect) {
        let event = match &effect {
            OwnerEffect::LeaseReady => Some(Event::LeaseReady),
            OwnerEffect::Restore(a) => Some(Event::ClaimWon(a.clone())),
            OwnerEffect::Route {
                actor,
                node,
                address,
            } => Some(Event::Route {
                actor: actor.clone(),
                node: *node,
                address: address.clone(),
            }),
            OwnerEffect::Release {
                activation,
                replies,
                ..
            } => Some(Event::Release {
                activation: activation.clone(),
                tickets: replies.clone(),
            }),
            OwnerEffect::Unload { actor, reason } => Some(Event::Unload {
                actor: actor.clone(),
                reason: reason.clone(),
            }),
            OwnerEffect::Evicted(a) | OwnerEffect::HandedOff(a) => Some(Event::Gone(a.clone())),
            OwnerEffect::Send(_)
            | OwnerEffect::GaveUp { .. }
            | OwnerEffect::Rechecked { .. }
            | OwnerEffect::CheckAskedAgain { .. }
            | OwnerEffect::Lost(_)
            | OwnerEffect::Stopped(_) => None,
        };
        match &effect {
            OwnerEffect::LeaseReady => self.tell_timers(TimerEvent::LeaseReady),
            // A stop takes the whole node at once, as `leaseStop` does in models/execution.qnt, so it goes ahead of
            // the work this step has already queued. That work then meets a stopped core and stopped timers, as work
            // from a later step would, and starts nothing.
            OwnerEffect::Stopped(reason) => {
                self.todo
                    .push_front(Todo::Core(Event::Stopped(reason.clone())));
                self.todo.push_front(Todo::Timers(TimerEvent::Stopped));
            }
            _ => {}
        }
        // Observers hear of a decision before anything that follows from it.
        let gave_up = match &effect {
            OwnerEffect::GaveUp { actor, result } => Some(Output::GaveUp {
                actor: actor.clone(),
                result: *result,
            }),
            _ => None,
        };
        let rechecked = match &effect {
            OwnerEffect::Rechecked {
                activation,
                still_owner,
                control,
            } => Some((activation.clone(), *still_owner, control.clone())),
            _ => None,
        };
        self.out.push(Output::Owner(effect));
        self.out.extend(gave_up);
        if let Some(event) = event {
            self.tell_core(event);
        }
        match rechecked {
            // With no seam there is no pointer to read: its first snapshot is stored and it is still the owner.
            Some((activation, still_owner, _)) if !self.core.seam() => {
                if still_owner {
                    self.tell_core(Event::Installed(activation));
                }
            }
            Some((activation, true, Some(control))) => {
                self.out.push(Output::PointerWanted {
                    activation,
                    control,
                });
            }
            Some((activation, still_owner, _)) => {
                self.hook_ran(activation, still_owner, None);
            }
            None => {}
        }
    }
    /// The start hook has done what it can.
    fn hook_ran(&mut self, activation: Activation, still_owner: bool, pointer: Option<Vec<u8>>) {
        let snapshot_stored = self.node.status(&activation.actor).built_txid >= 1;
        self.out.push(Output::StartHook {
            activation: activation.clone(),
            snapshot_stored,
            still_owner,
            pointer,
        });
        if still_owner {
            self.tell_core(Event::HookDone(activation));
        }
    }

    // ---- The executor's results ----

    fn done(&mut self, done: Done) {
        match done {
            Done::Installed {
                work,
                activation,
                reused,
                plan,
                file,
            } => {
                if self.current(&activation) {
                    self.tell_node(NodeInput::Installed {
                        activation,
                        reused,
                        plan,
                        file,
                    });
                } else {
                    // A fence came first, and this database has no place here.
                    self.work(Work::CloseDb(activation.actor));
                }
                self.tell_core(Event::Ended { work });
            }
            Done::InstallFailed {
                work,
                activation,
                reason,
            } => {
                if self.current(&activation) {
                    self.tell_node(NodeInput::InstallFailed { activation, reason });
                }
                self.tell_core(Event::Ended { work });
            }
            Done::Built {
                work,
                activation,
                change,
                said,
                pace,
            } => {
                self.out.push(Output::StartEnded {
                    activation: activation.clone(),
                    ended: Ok(said),
                });
                self.tell_core(Event::Paced {
                    activation: activation.clone(),
                    pace,
                });
                self.tell_core(Event::Built {
                    work,
                    activation,
                    change,
                });
            }
            Done::BuildFailed {
                work,
                activation,
                error,
            } => {
                self.out.push(Output::StartEnded {
                    activation: activation.clone(),
                    ended: Err(error.clone()),
                });
                self.tell_core(Event::BuildFailed {
                    work,
                    activation,
                    error: error.said,
                });
            }
            Done::Returned {
                work,
                result,
                sends,
                notes,
                timers,
            } => self.tell_core(Event::Returned {
                work,
                result,
                sends,
                notes,
                timers,
            }),
            Done::Ended { work } => self.tell_core(Event::Ended { work }),
            Done::Committed {
                work,
                seq,
                log_frames,
            } => {
                if let Some(actor) = self.core.work_owner(work).map(ToOwned::to_owned) {
                    let log = self.logs.entry(actor.clone()).or_default();
                    log.frames = log_frames;
                    log.tried_frames = log.tried_frames.min(log_frames);
                    self.full.insert(actor);
                }
                self.tell_core(Event::Committed {
                    work,
                    seq,
                    log_frames,
                });
            }
            Done::CommitFailed { work, error } => {
                self.tell_core(Event::CommitFailed { work, error })
            }
            Done::RolledBack {
                work,
                seq,
                at_its_cap,
            } => self.tell_core(Event::RolledBack {
                work,
                seq,
                at_its_cap,
            }),
            Done::RollbackFailed { work, error } => {
                // The transaction may still be open, so this actor can do nothing more here.
                if let Some(a) = self
                    .core
                    .work_owner(work)
                    .and_then(|actor| self.node.activation(actor))
                    .cloned()
                {
                    self.storage_failed(a);
                }
                self.tell_core(Event::RollbackFailed { work, error });
            }
            Done::CaptureBuilt {
                work,
                activation,
                file,
            } => {
                self.capturer.remove(&activation.actor);
                // The node's notice would describe a file no one will upload.
                if self.current(&activation) {
                    self.tell_node(NodeInput::Built { activation, file });
                }
                self.tell_core(Event::Ended { work });
            }
            Done::NoFile { work, activation } => {
                self.capturer.remove(&activation.actor);
                self.tell_core(Event::Ended { work });
            }
            Done::CaptureFailed {
                work,
                activation,
                reason,
            }
            | Done::CheckpointFailed {
                work,
                activation,
                reason,
            }
            | Done::CompactFailed {
                work,
                activation,
                reason,
            } => {
                self.capturer.remove(&activation.actor);
                if self.current(&activation) {
                    self.tell_node(NodeInput::InstallFailed { activation, reason });
                }
                self.tell_core(Event::Ended { work });
            }
            Done::Checkpointed {
                work, activation, ..
            } => {
                self.capturer.remove(&activation.actor);
                self.tell_core(Event::Ended { work });
            }
            Done::Compacted {
                work,
                activation,
                ok,
            } => {
                self.capturer.remove(&activation.actor);
                if ok {
                    self.tell_core(Event::LogResettable(activation));
                } else {
                    self.full.insert(activation.actor);
                }
                self.tell_core(Event::Ended { work });
            }
        }
    }

    // ---- The engine's own rules ----

    /// What the capturer should do next on each actor this step could have changed. One
    /// piece of work per actor: `next_file` returns the last built TXID plus 1, so two
    /// captures in flight would claim the same TXID.
    fn schedule(&mut self, now: Now) {
        self.pending_closes(now);
        self.captures();
        self.compactions(now);
        self.checkpoints(now);
    }
    fn pending_closes(&mut self, now: Now) {
        let ready: Vec<String> = self
            .closes
            .keys()
            .filter(|actor| !self.capturer.contains_key(*actor))
            .cloned()
            .collect();
        for actor in ready {
            if let Some(a) = self.closes.remove(&actor) {
                self.close(now, a);
            }
        }
    }
    fn captures(&mut self) {
        let actors: Vec<String> = self.uncaptured.iter().cloned().collect();
        for actor in actors {
            let status = self.node.status(&actor);
            if !status.active || status.committed_seq <= status.built_seq {
                // A held reply with nothing new, or a commit that a file already holds.
                self.uncaptured.remove(&actor);
                continue;
            }
            if self.capturer.contains_key(&actor)
                || self.closes.contains_key(&actor)
                || !self.node.wants_capture(&actor)
            {
                continue;
            }
            let Some(a) = self.node.activation(&actor).cloned() else {
                continue;
            };
            if let Some((txid, snapshot)) = self.node.next_file(&a, false) {
                self.capture(a, txid, snapshot);
            }
        }
    }
    fn capture(&mut self, activation: Activation, txid: u64, snapshot: bool) {
        let work = self.core.track(&activation.actor);
        self.capturer.insert(activation.actor.clone(), work);
        self.work(Work::Capture {
            work,
            activation,
            txid,
            snapshot,
        });
    }
    /// A log at its limit holds the actor's handlers back. The reset needs no capture in
    /// flight and every commit in a file, or it would lose what the capturer has not seen.
    fn compactions(&mut self, now: Now) {
        let actors: Vec<String> = self.full.iter().cloned().collect();
        for actor in actors {
            let Some(a) = self.core.wants_log_reset(&actor).cloned() else {
                self.full.remove(&actor);
                self.compact_retry_at.remove(&actor);
                continue;
            };
            let waiting = self
                .compact_retry_at
                .get(&actor)
                .is_some_and(|at| now.mono_ms < *at);
            if waiting || !self.may_reset_log(&actor) {
                continue;
            }
            self.compact_retry_at
                .insert(actor.clone(), now.mono_ms + self.compact_retry_ms);
            let work = self.core.track(&actor);
            self.capturer.insert(actor, work);
            self.work(Work::Compact {
                work,
                activation: a,
            });
        }
    }
    fn may_reset_log(&self, actor: &str) -> bool {
        let status = self.node.status(actor);
        status.active && status.committed_seq == status.built_seq && !self.busy(actor)
    }
    fn busy(&self, actor: &str) -> bool {
        self.capturer.contains_key(actor) || self.closes.contains_key(actor)
    }
    /// A checkpoint is due after enough new frames, or after enough time for an actor that
    /// has gone quiet. A checkpoint may refuse, and then this waits as long again.
    fn checkpoints(&mut self, now: Now) {
        let due: Vec<String> = self
            .logs
            .iter()
            .filter(|(actor, log)| {
                log.frames != log.tried_frames
                    && (log.frames - log.tried_frames >= self.checkpoint_pages
                        || now.mono_ms >= log.tried_ms + self.checkpoint_ms)
                    && !self.busy(actor)
            })
            .map(|(actor, _)| actor.clone())
            .collect();
        for actor in due {
            let Some(a) = self.node.activation(&actor).cloned() else {
                self.logs.remove(&actor);
                continue;
            };
            if let Some(log) = self.logs.get_mut(&actor) {
                log.tried_frames = log.frames;
                log.tried_ms = now.mono_ms;
            }
            let work = self.core.track(&actor);
            self.capturer.insert(actor, work);
            self.work(Work::Checkpoint {
                work,
                activation: a,
            });
        }
    }
}
