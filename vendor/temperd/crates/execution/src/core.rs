//! The core: when each actor loads, which message runs next, when each reply leaves and
//! when each actor unloads. Events go in and effects come out. It does no I/O and reads
//! no clock, so a simulator can run any order of events and a model can check it.
//!
//! One slot per actor, with one `run` field, so one handler per actor on this node.
use crate::{
    Config, FirePace, Firing, LibraryRun, Message, MessageId, Outcome, Outgoing, RefuseReason,
    RunResult, TimerChange, TimerReport,
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use temperd_ownership::{Activation, Now, OwnerRead};
use temperd_probe::Reached;

mod probe;
pub use probe::Probe;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Receive(Message),
    /// Deadlines, the idle timer, the wait for room, hook limits, close retries.
    Timer,
    Shutdown,
    // From Node.
    LeaseReady,
    Route {
        actor: String,
        node: u64,
        address: String,
    },
    ClaimWon(Activation),
    Installed(Activation),
    Release {
        activation: Activation,
        tickets: Vec<u64>,
    },
    Unload {
        actor: String,
        reason: String,
    },
    /// This activation's storage failed, so its `Unload` comes next, with no other node's claim behind it.
    StorageFailed(Activation),
    /// Its database was restored at this commit, before it builds.
    Restored {
        /// The activation it was restored for.
        activation: Activation,
        /// The newest commit it holds.
        seq: u64,
    },
    Stopped(String),
    CloseRefused(Activation),
    FinalStored(Activation),
    /// Evicted or handed off.
    Gone(Activation),
    /// The start hook is done, and this activation may build and serve.
    HookDone(Activation),
    /// The start hook could not do what it had to, so this activation does not serve.
    HookFailed(Activation),
    /// Keep this actor loaded, however long it is idle, until it is let go.
    Pin(String),
    /// Stop keeping this actor loaded: its idle time starts now.
    Unpin(String),
    /// Let this actor go as soon as it has nothing to do, whatever its idle time.
    LetGo(String),
    // From the executor. Each names its work.
    /// How this activation's overdue timers are kept to a pace, said just before it is built.
    Paced {
        activation: Activation,
        pace: Option<FirePace>,
    },
    Built {
        work: u64,
        activation: Activation,
        change: TimerChange,
    },
    BuildFailed {
        work: u64,
        activation: Activation,
        error: String,
    },
    Returned {
        work: u64,
        result: RunResult,
        sends: Vec<Outgoing>,
        /// What the handler noted, told with its commit once confirmed.
        notes: Vec<Vec<u8>>,
        timers: TimerReport,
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
    /// The future is gone, or disk work the engine started has ended.
    Ended {
        work: u64,
    },
    /// A checkpoint and a fresh read leave nothing holding the log, so the next commit
    /// starts it over.
    LogResettable(Activation),
    // From the Timers core.
    /// The earliest deadline has passed. The transaction chooses the row.
    TimerDue(Activation),
    ReconcileWanted(Activation),
    CleanupWanted {
        activation: Activation,
        entry: String,
    },
    /// A wake asks for this actor to be loaded. It takes no mailbox place.
    WakeLoad(String),
    /// A read of this actor asks for it to be loaded, as a wake does. If this load is what activates it, it goes as soon
    /// as it is idle, until anything other than a read reaches it (`Slot::for_a_read`).
    LoadToRead(String),
    /// What this finished run does about its entry.
    Planned {
        work: u64,
        current: Option<Option<String>>,
        retire: Vec<String>,
        wait: bool,
    },
    EntryStored {
        work: u64,
    },
    EntryFailed {
        work: u64,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    // To Node.
    /// `known` is a read of the owner record the claim may start from; `None` reads it first.
    Claim {
        actor: String,
        known: Option<OwnerRead>,
    },
    Close(Activation),
    Evict(Activation),
    Handoff(Activation),
    Hold {
        activation: Activation,
        ticket: u64,
        /// None for a run with no caller.
        message: Option<MessageId>,
        seq: u64,
        /// Entries to delete once this ticket passes its check.
        retire: Vec<String>,
    },
    /// Run the start hook, before this activation builds.
    StartHook(Activation),
    /// For observers: this activation is ready to run, and its wake went so.
    Woke {
        activation: Activation,
        times: WakeTimes,
    },
    /// A ticket standing on this commit passed its ownership check.
    Confirmed {
        activation: Activation,
        seq: u64,
        /// What the run behind it noted.
        notes: Vec<Vec<u8>>,
        /// When its run started, returned, asked to commit, committed and was confirmed, on the node's wall clock.
        times: CommitTimes,
    },
    // To the executor.
    Build {
        work: u64,
        activation: Activation,
    },
    Start {
        work: u64,
        activation: Activation,
        message: Message,
    },
    /// Fire the next due timer, chosen inside this run's transaction.
    StartTimer {
        work: u64,
        activation: Activation,
        now_ms: u64,
    },
    StartLibrary {
        work: u64,
        activation: Activation,
        run: LibraryRun,
        now_ms: u64,
    },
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
    /// Forget any instance this actor has here.
    DropInstance(String),
    // To the caller.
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
    /// For observers: a run failed at its database's size cap, so this actor runs nothing for this long. A wait
    /// that follows anything else that went through isn't told.
    AtItsCap {
        activation: Activation,
        wait_ms: u64,
    },
    // To the Timers core.
    Loaded {
        activation: Activation,
        change: TimerChange,
    },
    Unloaded(Activation),
    PlanEntry {
        work: u64,
        activation: Activation,
        change: TimerChange,
        moving: bool,
    },
    TimersCommitted {
        activation: Activation,
        change: TimerChange,
    },
    Observed {
        activation: Activation,
        change: TimerChange,
        moving: bool,
    },
    Abandoned {
        activation: Activation,
        work: u64,
    },
    Retire(Vec<String>),
    WakeRefused(String),
    /// This node has claimed the actor a wake came for. If the load fails from here on, the wake is
    /// dropped and a later scan sends it again.
    WakeClaimed(String),
    /// Ownership says this node owns the actor, so a wake belongs there.
    WakeMoved {
        actor: String,
        node: u64,
        address: String,
    },
}

/// What kind of work runs on the handler slot.
#[derive(Clone, Debug, PartialEq, Eq)]
enum RunKind {
    Message,
    Timer,
    Library(LibraryRun),
}

/// Which kind of work ran last, for the turns between messages and due timers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Turn {
    /// Nothing has had a turn.
    #[default]
    None,
    /// A message's.
    Message,
    /// A timer's. At the size cap, everything the actor owes itself.
    Timer,
}

/// What got the handler slot of an actor at its size cap, and what the core knew as it chose. All but `chosen` is
/// read before the choice, so a wrong choice can't change it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CapChoice {
    /// What started.
    pub chosen: Chosen,
    /// Whose turn went through last since the mark.
    pub last: Turn,
    /// How many messages waited.
    pub waiting: usize,
    /// One of them was accepted while the actor was rebuilding.
    pub accepted_rebuilding: bool,
    /// A retry run waited.
    pub retry: bool,
    /// A reconcile run waited.
    pub reconcile: bool,
    /// A cleanup run waited.
    pub cleanup: bool,
    /// A timer may have been due.
    pub timer_due: bool,
}

/// The kind of run that got the handler slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chosen {
    /// A message's handler.
    Message,
    /// A due timer's.
    Timer,
    /// A failed firing's retry run.
    Retry,
    /// A reconcile run.
    Reconcile,
    /// A cleanup run.
    Cleanup,
}

/// Whose turn a run is at its actor's size cap. Every run with no message is the actor's own.
const fn cap_turn(message: bool) -> Turn {
    if message { Turn::Message } else { Turn::Timer }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    /// No activation. It may have mail, leftover work, or both.
    Waiting,
    Claiming,
    Restoring,
    /// The start hook runs, with the database ready and the instance not built.
    Starting,
    Building,
    Ready,
    Rebuilding,
    Closing,
}

/// The line a waiting load is in. A message's load goes before a load with none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Line {
    /// A message waits for this load.
    Asked,
    /// No message waits: a wake's load, or a read's.
    Wake,
}

/// Which of a work's two parts is still out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    /// A future, or disk work the engine started.
    Task,
    /// A commit or a rollback.
    Disk,
}

/// When an actor's wake asked to claim it, won the claim, had it restored (its first snapshot stored and its ownership
/// rechecked, when the node starts after the snapshot) and had it ready to run, in wall-clock ms. Telemetry reads it to
/// show where a cold actor's first ask went; nothing decides by it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WakeTimes {
    pub claim_ms: u64,
    pub claimed_ms: u64,
    pub restored_ms: u64,
    pub ready_ms: u64,
}

/// When a commit's run started, its handler returned, it asked to commit (after a timer entry the bucket had to hold,
/// if any), it committed, and it passed its ownership check with its files in the bucket, in wall-clock ms. Telemetry
/// reads it to show where a move's time went; nothing decides by it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CommitTimes {
    pub started_ms: u64,
    pub returned_ms: u64,
    pub asked_ms: u64,
    pub committed_ms: u64,
    pub confirmed_ms: u64,
}

/// What a handler returned OK with: its state, its sends, and what it noted.
type Returned = (Vec<u8>, Vec<Outgoing>, Vec<Vec<u8>>);

#[derive(Debug)]
struct Running {
    work: u64,
    kind: RunKind,
    /// What ran last before this. A timer run that finds nothing due takes no turn.
    turn_before: Turn,
    /// None for a run with no caller.
    message: Option<MessageId>,
    /// The group whose overdue run this is.
    paced: Option<String>,
    /// A message that went ahead of a due timer, because the timer's pace turned it away.
    let_by_pace: bool,
    /// Its actor was at its size cap, and this is how the core chose it.
    cap_choice: Option<CapChoice>,
    deadline_ms: Option<u64>,
    /// The handler has returned, and the commit waits for the bucket to confirm its entry.
    holding_entry: bool,
    /// The timer this run fired.
    firing: Option<Firing>,
    /// What the open transaction holds.
    change: Option<TimerChange>,
    /// The name the commit writes, and the entries its ticket retires.
    current: Option<Option<String>>,
    retire: Vec<String>,
    /// It found nothing to do, so it leaves no ticket.
    nothing: bool,
    cancelled: bool,
    /// The handler returned OK, and its commit has not reported.
    returned: Option<Returned>,
    /// The handler failed, or its commit did, and its rollback has not reported.
    failed: Option<String>,
    /// When it started, returned and asked to commit, so far.
    times: CommitTimes,
}

#[derive(Debug)]
struct Ticket {
    message: Option<MessageId>,
    /// The group whose overdue run this stands on, which counts it until the ticket goes.
    paced: Option<String>,
    outcome: Outcome,
    sends: Vec<Outgoing>,
    /// What its handler noted, told when it passes its check.
    notes: Vec<Vec<u8>>,
    retire: Vec<String>,
    /// The commit this ticket stands on.
    seq: u64,
    /// Its run's times up to its commit.
    times: CommitTimes,
}

#[derive(Debug)]
struct Slot {
    stage: Stage,
    activation: Option<Activation>,
    mailbox: VecDeque<Message>,
    run: Option<Running>,
    /// The activation hook running now, and when it passes its limit.
    building: Option<(u64, u64)>,
    tickets: BTreeMap<u64, Ticket>,
    /// Work not yet reported, including leftover work from a fence.
    in_flight: BTreeSet<(u64, Part)>,
    idle_since_ms: u64,
    last_started_ms: u64,
    /// A hook failed, so this activation closes once its tickets have left.
    hook_failed: bool,
    /// The line this load waits in, if it waits.
    queued: Option<Line>,
    /// When this actor began waiting for room.
    room_since_ms: Option<u64>,
    /// A refused close may be tried again from this time.
    close_retry_at_ms: Option<u64>,
    close_sent: bool,
    log_frames: u64,
    log_resettable: bool,
    /// A wake wants this actor loaded, with no message to do it.
    woken: bool,
    /// A timer may be due. The transaction chooses the row, so this is only a hint.
    timer_due: bool,
    /// The soonest deadline in its table, as of its last load or commit.
    earliest_ms: Option<u64>,
    /// How its overdue timers are kept to a pace.
    pace: Option<FirePace>,
    /// A failed firing's retry run comes before anything else.
    retry: Option<Firing>,
    reconcile: bool,
    cleanups: VecDeque<String>,
    last_turn: Turn,
    /// It waits at its database's size cap, so what it owes itself doesn't run until then. No message is here until its
    /// wait has ended, and one may take the turn kept for it after that.
    cap_wait_until_ms: Option<u64>,
    /// Its storage failed, so the `Unload` that follows is no sign of another node.
    storage_failed: bool,
    /// The last message accepted while it was rebuilding.
    accepted_rebuilding: Option<MessageId>,
    /// It stays loaded, however long it is idle.
    pinned: bool,
    /// It goes as soon as it is idle, however long that has been.
    let_go: bool,
    /// A read's load activated it (`Event::LoadToRead`), and nothing other than a read has reached it since: no commit that
    /// moved its log, no timer, no pin, no entry held, no other load. It goes as soon as it is idle, unless pinned.
    for_a_read: bool,
    /// When this activation's wake went through each stage so far, on the node's wall clock.
    woke: WakeTimes,
}

impl Slot {
    const fn new(now_ms: u64) -> Self {
        Self {
            stage: Stage::Waiting,
            activation: None,
            mailbox: VecDeque::new(),
            run: None,
            building: None,
            tickets: BTreeMap::new(),
            in_flight: BTreeSet::new(),
            idle_since_ms: now_ms,
            last_started_ms: now_ms,
            hook_failed: false,
            queued: None,
            room_since_ms: None,
            close_retry_at_ms: None,
            close_sent: false,
            log_frames: 0,
            log_resettable: false,
            woken: false,
            timer_due: false,
            earliest_ms: None,
            pace: None,
            retry: None,
            reconcile: false,
            cleanups: VecDeque::new(),
            last_turn: Turn::None,
            cap_wait_until_ms: None,
            storage_failed: false,
            accepted_rebuilding: None,
            pinned: false,
            let_go: false,
            for_a_read: false,
            woke: WakeTimes {
                claim_ms: 0,
                claimed_ms: 0,
                restored_ms: 0,
                ready_ms: 0,
            },
        }
    }
    /// Nothing about timers carries over to another activation.
    fn forget_timers(&mut self) {
        self.timer_due = false;
        self.earliest_ms = None;
        self.pace = None;
        self.retry = None;
        self.reconcile = false;
        self.cleanups.clear();
        self.last_turn = Turn::None;
        self.cap_wait_until_ms = None;
        self.storage_failed = false;
    }
    fn wants_load(&self) -> bool {
        !self.mailbox.is_empty() || self.woken
    }
    fn holds(&self, a: &Activation) -> bool {
        self.activation.as_ref() == Some(a)
    }
    /// Nothing to do, so this actor could unload. What waits out its size cap doesn't keep it: its next load finds its
    /// timers again.
    fn idle(&self) -> bool {
        self.stage == Stage::Ready
            && self.run.is_none()
            && self.mailbox.is_empty()
            && self.tickets.is_empty()
            && (self.cap_wait_until_ms.is_some()
                || (!self.timer_due
                    && self.retry.is_none()
                    && !self.reconcile
                    && self.cleanups.is_empty()))
    }
    const fn loaded(&self) -> bool {
        !matches!(self.stage, Stage::Waiting)
    }
    /// Whether the actor holds one of the node's load places. Its activation hook (`Building`)
    /// holds none, as a rebuild holds none: a hook may wait on another actor's load, such as its
    /// app's control actor's on the same node, and a hook holding a place would hold that load up
    /// behind itself until the hook limit cut it off.
    const fn loading(&self) -> bool {
        matches!(
            self.stage,
            Stage::Claiming | Stage::Restoring | Stage::Starting
        )
    }
    const fn log_full(&self, config: &Config) -> bool {
        self.log_frames >= config.log_limit_frames && !self.log_resettable
    }
}

/// What the model calls one actor's state, for comparing the two.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct View {
    pub stage: Stage,
    pub activation: Option<Activation>,
    pub mailbox: Vec<MessageId>,
    pub running: Option<MessageId>,
    pub cancelled: bool,
    pub tickets: Vec<MessageId>,
    /// Every outcome waiting behind its ownership check, a run's with no caller among them.
    pub held: usize,
    pub in_flight: usize,
    pub log_frames: u64,
    pub log_resettable: bool,
    /// This actor's load waits for room, or for its leftover work to end.
    pub waiting_for_room: bool,
    /// Its close was refused, and it waits to try again.
    pub close_retry: bool,
    /// Its log is at the limit, so no handler starts here.
    pub log_full: bool,
    /// A timer may be due here.
    pub timer_due: bool,
    /// A failed firing waits for its retry run.
    pub retry_pending: bool,
    /// The running commit waits for the bucket to confirm its entry.
    pub holding_entry: bool,
    /// What runs now, when no message does.
    pub running_timer: bool,
    /// A wake asks for this actor to be loaded.
    pub woken: bool,
    /// Some run holds the handler slot, whatever kind it is.
    pub run_open: bool,
    /// The message running now went ahead of a due timer, because the timer's pace turned it away.
    pub let_by_pace: bool,
}

impl View {
    /// Its hook has finished, and this activation serves.
    #[must_use]
    pub const fn serving(&self) -> bool {
        matches!(self.stage, Stage::Ready)
    }
    /// Its hook is running.
    #[must_use]
    pub const fn in_its_hook(&self) -> bool {
        matches!(self.stage, Stage::Building | Stage::Rebuilding)
    }
    /// The epoch its activation holds it under, if it has one.
    #[must_use]
    pub fn epoch(&self) -> Option<u64> {
        self.activation.as_ref().map(|activation| activation.epoch)
    }
}

impl Execution {
    /// An activation's hook waits for its first snapshot in the bucket.
    #[must_use]
    pub const fn start_after_snapshot(&self) -> bool {
        self.config.start_after_snapshot
    }
    /// What the actor machine's seam asks of a node is on.
    #[must_use]
    pub const fn seam(&self) -> bool {
        self.config.seam
    }
    /// This activation has won its claim and has not begun its start hook.
    #[must_use]
    pub fn restoring(&self, a: &Activation) -> bool {
        self.actors
            .get(&a.actor)
            .is_some_and(|s| s.stage == Stage::Restoring && s.holds(a))
    }
}

#[derive(Debug)]
pub struct Execution {
    config: Config,
    admitting: bool,
    /// With the seam on, or a node's own configuration, a node that has not had its lease yet holds what comes in until
    /// it has.
    booting: bool,
    shutting_down: bool,
    actors: BTreeMap<String, Slot>,
    /// Where each group stands with its overdue runs.
    paces: pace::Paces,
    /// Which actors' runs failed at their databases' size cap.
    caps: cap::Caps,
    /// Actors a message waits for, waiting to load, oldest first.
    asked: VecDeque<String>,
    /// Actors waiting to load with no message (a wake's or a read's), oldest first. They load after `asked`.
    wakes: VecDeque<String>,
    /// How many of them are waiting for room.
    room_waiting: usize,
    /// Which actor each piece of outstanding work belongs to.
    owners: BTreeMap<u64, String>,
    next_work: u64,
    next_ticket: u64,
    /// The wall clock at this step, which timer deadlines are in.
    wall_ms: u64,
    out: Vec<Effect>,
    reached: Reached<Probe>,
}

impl Execution {
    #[must_use]
    pub const fn new(config: Config) -> Self {
        Self {
            config,
            admitting: false,
            booting: config.seam || config.waits_for_its_lease,
            shutting_down: false,
            actors: BTreeMap::new(),
            paces: pace::Paces::new(),
            caps: cap::Caps::new(),
            asked: VecDeque::new(),
            wakes: VecDeque::new(),
            room_waiting: 0,
            owners: BTreeMap::new(),
            next_work: 1,
            next_ticket: 1,
            wall_ms: 0,
            out: vec![],
            reached: Reached::new(),
        }
    }
    /// The probes this core has taken.
    pub fn probes(&self) -> impl Iterator<Item = Probe> + '_ {
        self.reached.iter()
    }
    /// The probes taken, one bit each.
    #[must_use]
    pub const fn probe_bits(&self) -> u64 {
        self.reached.bits()
    }

    // ---- What others may look at ----

    #[must_use]
    pub const fn admitting(&self) -> bool {
        self.admitting
    }
    #[must_use]
    pub fn loaded_count(&self) -> usize {
        self.actors.values().filter(|s| s.loaded()).count()
    }
    #[must_use]
    pub fn loading_count(&self) -> usize {
        self.actors.values().filter(|s| s.loading()).count()
    }
    /// Execution has a slot for this actor: queued, loading, loaded, closing, or leftover work.
    #[must_use]
    pub fn holds(&self, actor: &str) -> bool {
        self.actors.contains_key(actor)
    }
    /// Why this node takes no new work, if it takes none. `receive` tells a message this, and a wake's
    /// sender has to hear it from whoever hands the wake over, because a wake's load answers nobody.
    #[must_use]
    pub fn refusal(&self) -> Option<RefuseReason> {
        if self.admitting || self.booting {
            None
        } else if self.shutting_down {
            Some(RefuseReason::ShuttingDown)
        } else {
            Some(RefuseReason::Fenced)
        }
    }
    /// A message for one more actor would load with no wait for room, at the cost of unloading an
    /// idle actor if it has to. A node that admits nothing says so too, because `receive` refuses
    /// with the reason that is true, and that reason is not lack of room. Queued wakes take no room from it, since a
    /// message's load goes before theirs.
    #[must_use]
    pub fn has_room(&self) -> bool {
        !self.admitting
            || self.loaded_count() + self.asked.len() < self.config.loaded_limit
            || self
                .actors
                .values()
                .any(|s| s.idle() && !s.pinned && s.close_retry_at_ms.is_none())
    }
    /// Every actor with a slot here.
    pub fn actors(&self) -> impl Iterator<Item = &str> {
        self.actors.keys().map(String::as_str)
    }
    /// Every actor with a slot here and the ids its mailbox holds, in order: `view`'s `mailbox`, read in one walk
    /// with no view built, for an observer that reads every actor on each step.
    pub fn mailboxes(
        &self,
    ) -> impl Iterator<Item = (&str, impl ExactSizeIterator<Item = u64> + '_)> {
        self.actors
            .iter()
            .map(|(actor, s)| (actor.as_str(), s.mailbox.iter().map(|m| m.id)))
    }
    /// This actor's stage, if Execution has a slot for it: what [`Self::view`] says of it, without copying the rest, for
    /// a node that follows each actor's take-up after every step (v2's own patch, decision 188).
    #[must_use]
    pub fn stage(&self, actor: &str) -> Option<Stage> {
        self.actors.get(actor).map(|s| s.stage)
    }
    /// The actors waiting to load, in their two lines: those a message waits for, then those with none, each oldest
    /// first, for the same node (v2's own patch, decision 188).
    pub fn queued(&self) -> [impl DoubleEndedIterator<Item = &str> + ExactSizeIterator + Clone; 2] {
        [
            self.asked.iter().map(String::as_str),
            self.wakes.iter().map(String::as_str),
        ]
    }
    #[must_use]
    pub fn view(&self, actor: &str) -> Option<View> {
        let s = self.actors.get(actor)?;
        Some(View {
            stage: s.stage,
            activation: s.activation.clone(),
            mailbox: s.mailbox.iter().map(|m| m.id).collect(),
            running: s.run.as_ref().and_then(|r| r.message),
            cancelled: s.run.as_ref().is_some_and(|r| r.cancelled),
            tickets: s.tickets.values().filter_map(|t| t.message).collect(),
            held: s.tickets.len(),
            in_flight: s.in_flight.len(),
            log_frames: s.log_frames,
            log_resettable: s.log_resettable,
            waiting_for_room: s.room_since_ms.is_some(),
            close_retry: s.close_retry_at_ms.is_some(),
            log_full: s.log_full(&self.config),
            timer_due: s.timer_due,
            retry_pending: s.retry.is_some(),
            holding_entry: s.run.as_ref().is_some_and(|r| r.holding_entry),
            running_timer: s.run.as_ref().is_some_and(|r| r.kind == RunKind::Timer),
            woken: s.woken,
            run_open: s.run.is_some(),
            let_by_pace: s.run.as_ref().is_some_and(|r| r.let_by_pace),
        })
    }
    /// The run open now on this actor started at the size cap, and this is how the core chose it. Its own reader, not
    /// a field of [`View`], so the views other crates build by hand are unchanged.
    #[must_use]
    pub fn cap_choice(&self, actor: &str) -> Option<CapChoice> {
        self.actors.get(actor)?.run.as_ref()?.cap_choice.clone()
    }
    /// This actor is held back by its log, with no handler running to hold the log open.
    #[must_use]
    pub fn wants_log_reset(&self, actor: &str) -> Option<&Activation> {
        let s = self.actors.get(actor)?;
        (s.stage == Stage::Ready && s.run.is_none() && s.log_full(&self.config))
            .then_some(s.activation.as_ref())
            .flatten()
    }
    /// Which actor a piece of outstanding work belongs to.
    #[must_use]
    pub fn work_owner(&self, work: u64) -> Option<&str> {
        self.owners.get(&work).map(String::as_str)
    }
    /// The pace made room for an overdue timer it turned away, after the last look at the timers, so one is owed now.
    #[must_use]
    pub fn owes_a_look(&self, now: Now) -> bool {
        self.paces
            .next_look_ms()
            .is_some_and(|at| at <= now.mono_ms)
    }
    /// The delay until the next timer.
    #[must_use]
    pub fn next_wakeup_ms(&self, now: Now) -> Option<u64> {
        let mut soonest: Option<u64> = None;
        let mut due = |at: u64| {
            soonest = Some(soonest.map_or(at, |s| s.min(at)));
        };
        for s in self.actors.values() {
            // These two conditions match what the timer acts on. A wakeup the timer ignores
            // comes straight back, and stays due until the work ends.
            if let Some(d) = s
                .run
                .as_ref()
                .filter(|r| {
                    !r.cancelled
                        && (r.holding_entry || (r.returned.is_none() && r.failed.is_none()))
                })
                .and_then(|r| r.deadline_ms)
            {
                due(d);
            }
            if let Some((_, d)) = s.building {
                due(d);
            }
            if let Some(at) = s.room_since_ms {
                due(at + self.config.room_wait_ms);
            }
            if let Some(at) = s.close_retry_at_ms {
                due(at);
            }
            if let Some(at) = s.cap_wait_until_ms {
                due(at);
            }
            if s.idle() && s.close_retry_at_ms.is_none() {
                if s.let_go || (s.for_a_read && !s.pinned) {
                    due(now.mono_ms);
                } else if !s.pinned {
                    due(s.idle_since_ms + self.config.idle_ms);
                }
            }
        }
        if let Some(at) = self.paces.next_look_ms() {
            due(at);
        }
        soonest.map(|at| at.saturating_sub(now.mono_ms))
    }
    /// A piece of work for the engine to track, so a reload waits for it.
    pub fn track(&mut self, actor: &str) -> u64 {
        let work = self.new_work(actor);
        self.actors
            .entry(actor.to_owned())
            .or_insert_with(|| Slot::new(0))
            .in_flight
            .insert((work, Part::Task));
        work
    }

    pub fn step(&mut self, now: Now, event: Event) -> Vec<Effect> {
        let now_ms = now.mono_ms;
        self.wall_ms = now.wall_ms;
        match event {
            Event::Receive(m) => self.receive(now_ms, m),
            Event::Timer => self.timer(now_ms),
            Event::Shutdown => self.shutdown(now_ms),
            Event::LeaseReady => {
                self.booting = false;
                self.admitting = !self.shutting_down;
            }
            Event::Route {
                actor,
                node,
                address,
            } => self.route(&actor, node, address),
            Event::ClaimWon(a) => {
                if let Some(s) = self.actors.get_mut(&a.actor)
                    && s.stage == Stage::Claiming
                {
                    s.stage = Stage::Restoring;
                    s.woke.claimed_ms = self.wall_ms;
                    s.activation = Some(a.clone());
                    self.caps.claimed(&a);
                    if std::mem::take(&mut s.woken) {
                        self.out.push(Effect::WakeClaimed(a.actor));
                    }
                }
            }
            Event::Installed(a) => {
                if let Some(s) = self.actors.get_mut(&a.actor)
                    && s.stage == Stage::Restoring
                    && s.holds(&a)
                {
                    s.woke.restored_ms = self.wall_ms;
                    if self.config.seam {
                        s.stage = Stage::Starting;
                        self.out.push(Effect::StartHook(a));
                    } else {
                        s.stage = Stage::Building;
                        self.build(now_ms, &a);
                    }
                }
            }
            Event::HookDone(a) => {
                if let Some(s) = self.actors.get_mut(&a.actor)
                    && s.stage == Stage::Starting
                    && s.holds(&a)
                {
                    s.stage = Stage::Building;
                    self.build(now_ms, &a);
                }
            }
            Event::HookFailed(a) => {
                if self
                    .actors
                    .get(&a.actor)
                    .is_some_and(|s| s.stage == Stage::Starting && s.holds(&a))
                {
                    self.hook_failed(now_ms, &a.actor);
                }
            }
            Event::Pin(actor) => {
                if let Some(s) = self.actors.get_mut(&actor) {
                    s.pinned = true;
                    s.for_a_read = false;
                }
            }
            Event::Unpin(actor) => {
                if let Some(s) = self.actors.get_mut(&actor).filter(|s| s.pinned) {
                    s.pinned = false;
                    s.idle_since_ms = now_ms;
                    self.timer_for(now_ms, &actor);
                }
            }
            Event::LetGo(actor) => {
                if let Some(s) = self.actors.get_mut(&actor) {
                    s.pinned = false;
                    s.let_go = true;
                    self.timer_for(now_ms, &actor);
                }
            }
            Event::Release {
                activation,
                tickets,
            } => self.release(now_ms, &activation, tickets),
            Event::StorageFailed(a) => {
                if let Some(s) = self.actors.get_mut(&a.actor)
                    && s.holds(&a)
                {
                    s.storage_failed = true;
                }
            }
            Event::Restored { activation, seq } => {
                if self.caps.restored(&activation.actor, seq)
                    && let Some(s) = self.actors.get_mut(&activation.actor)
                {
                    s.cap_wait_until_ms = None;
                }
            }
            Event::Unload { actor, .. } => {
                self.fence(&actor, &RefuseReason::Fenced);
                // If its mark is still here, its storage or its claim failed.
                self.wait_again(now_ms, &actor);
                self.settle(now_ms, &actor);
            }
            Event::Stopped(_) => {
                self.booting = false;
                self.admitting = false;
                let all: Vec<String> = self.actors.keys().cloned().collect();
                for actor in all {
                    self.fence(&actor, &RefuseReason::Fenced);
                    self.settle(now_ms, &actor);
                }
                self.caps.lost_all();
            }
            Event::CloseRefused(a) => self.close_refused(now_ms, &a),
            Event::FinalStored(a) => {
                if self
                    .actors
                    .get(&a.actor)
                    .is_some_and(|s| s.stage == Stage::Closing && s.holds(&a))
                {
                    if self.shutting_down {
                        self.reached.hit(Probe::HandedOffAtShutdown);
                    }
                    self.out.push(if self.shutting_down {
                        Effect::Handoff(a)
                    } else {
                        Effect::Evict(a)
                    });
                }
            }
            Event::Gone(a) => self.gone(now_ms, &a),
            Event::Paced { activation, pace } => {
                if let Some(s) = self.actors.get_mut(&activation.actor)
                    && s.holds(&activation)
                {
                    s.pace = pace;
                }
            }
            Event::Built {
                work,
                activation,
                change,
            } => self.built(now_ms, work, &activation, change),
            Event::BuildFailed {
                work, activation, ..
            } => self.build_failed(now_ms, work, &activation),
            Event::Returned {
                work,
                result,
                sends,
                notes,
                timers,
            } => self.returned(work, result, (sends, notes), timers),
            Event::Committed {
                work,
                seq,
                log_frames,
            } => self.committed(now_ms, work, seq, log_frames),
            Event::CommitFailed { work, error } => self.commit_failed(now_ms, work, error),
            Event::RolledBack {
                work,
                seq,
                at_its_cap,
            } => self.rolled_back(now_ms, work, seq, at_its_cap),
            // The engine fences the actor, which reports the outcome.
            Event::RollbackFailed { work, .. } => self.finish_part(now_ms, work, Part::Disk),
            Event::Ended { work } => self.finish_part(now_ms, work, Part::Task),
            Event::LogResettable(a) => {
                if let Some(s) = self.actors.get_mut(&a.actor)
                    && s.holds(&a)
                {
                    self.reached.hit(Probe::LogReset);
                    s.log_resettable = true;
                    self.try_start(now_ms, &a.actor);
                }
            }
            Event::TimerDue(a) => {
                if let Some(s) = self.actors.get_mut(&a.actor)
                    && s.holds(&a)
                {
                    s.timer_due = true;
                    s.for_a_read = false;
                    self.try_start(now_ms, &a.actor);
                }
            }
            Event::ReconcileWanted(a) => {
                if let Some(s) = self.actors.get_mut(&a.actor)
                    && s.holds(&a)
                {
                    s.reconcile = true;
                    s.for_a_read = false;
                    self.try_start(now_ms, &a.actor);
                }
            }
            Event::CleanupWanted { activation, entry } => {
                if let Some(s) = self.actors.get_mut(&activation.actor)
                    && s.holds(&activation)
                {
                    if !s.cleanups.contains(&entry) {
                        s.cleanups.push_back(entry);
                    }
                    s.for_a_read = false;
                    self.try_start(now_ms, &activation.actor);
                }
            }
            Event::WakeLoad(actor) => self.wake_load(now_ms, actor, false),
            Event::LoadToRead(actor) => self.wake_load(now_ms, actor, true),
            Event::Planned {
                work,
                current,
                retire,
                wait,
            } => self.planned(work, current, retire, wait),
            Event::EntryStored { work } => self.entry_stored(work),
            Event::EntryFailed { work } => {
                self.fail_entry(work, "the bucket did not take this run's wake entry");
            }
        }
        self.pump_loads(now_ms);
        std::mem::take(&mut self.out)
    }

    // ---- Receiving ----

    fn receive(&mut self, now_ms: u64, m: Message) {
        if let Some(reason) = self.refusal() {
            self.reached.hit(Probe::RefusedNotAdmitting);
            self.refuse(m.id, reason);
            return;
        }
        let slot = self.actors.get(&m.actor);
        // Once its wait ends, one message goes through. Unless that commits a write, the next wait begins.
        if self.caps.waits_until(&m.actor).is_some_and(|until| {
            now_ms < until || slot.is_some_and(|s| s.run.is_some() || !s.mailbox.is_empty())
        }) {
            self.caps.refused(&m.actor);
            if let Some(s) = self.actors.get_mut(&m.actor)
                && s.cap_wait_until_ms.is_some()
            {
                s.cap_wait_until_ms = self.caps.own_from(&m.actor);
            }
            self.refuse(m.id, RefuseReason::AtItsCap);
            return;
        }
        if slot.is_some_and(|s| s.mailbox.len() >= self.config.mailbox_limit) {
            self.reached.hit(Probe::RefusedMailboxFull);
            self.refuse(m.id, RefuseReason::MailboxFull);
            return;
        }
        // Past this many waiters, a message that needs a new actor fails at once.
        let needs_room = slot.is_none_or(|s| s.stage == Stage::Waiting && s.queued.is_none());
        if needs_room
            && self.loaded_count() >= self.config.loaded_limit
            && self.room_waiting >= self.config.room_waiters
        {
            self.reached.hit(Probe::RefusedAtCapacity);
            self.refuse(m.id, RefuseReason::AtCapacity);
            return;
        }
        // A message that may not wait is refused at once, so its sender can try another node.
        if needs_room && !m.may_wait_for_room && !self.has_room() {
            self.refuse(m.id, RefuseReason::AtCapacity);
            return;
        }
        let actor = m.actor.clone();
        let s = self
            .actors
            .entry(actor.clone())
            .or_insert_with(|| Slot::new(now_ms));
        if s.stage == Stage::Rebuilding {
            s.accepted_rebuilding = Some(m.id);
        }
        s.mailbox.push_back(m);
        s.idle_since_ms = now_ms;
        s.cap_wait_until_ms = None;
        self.caps.took(now_ms, &actor, Turn::Message);
        match s.stage {
            Stage::Waiting => self.enqueue(now_ms, &actor),
            Stage::Ready => self.try_start(now_ms, &actor),
            // During closing the message waits, and `Gone` starts the next load.
            _ => {}
        }
    }
    /// Loading for a wake is a load like any other, except that it goes after the loads messages
    /// asked for and leaves them the last places (`pump_loads`). Past the limit on waiters, or while the actor
    /// waits at its size cap or keeps the next turn there for a message, it is refused, the entry
    /// stays, and a later scan tries again.
    /// A load of this actor with no message: a wake's, or a read's (`for_a_read`), which marks the actor to go once idle
    /// only if this load is what activates it, and an ordinary load clears that mark.
    fn wake_load(&mut self, now_ms: u64, actor: String, for_a_read: bool) {
        let slot = self.actors.get(&actor);
        let needs_room = slot.is_none_or(|s| s.stage == Stage::Waiting && s.queued.is_none());
        if !self.admitting
            || self.caps.own_from(&actor).is_some_and(|from| now_ms < from)
            || (needs_room
                && self.loaded_count() >= self.config.loaded_limit
                && self.room_waiting >= self.config.room_waiters)
        {
            self.out.push(Effect::WakeRefused(actor));
            return;
        }
        let s = self
            .actors
            .entry(actor.clone())
            .or_insert_with(|| Slot::new(now_ms));
        s.woken = true;
        if !for_a_read {
            s.for_a_read = false;
        }
        if s.stage == Stage::Waiting {
            if for_a_read && s.queued.is_none() && s.mailbox.is_empty() && !s.pinned {
                s.for_a_read = true;
            }
            if s.mailbox.is_empty() {
                self.caps.took(now_ms, &actor, Turn::Timer);
            }
            self.enqueue(now_ms, &actor);
        }
    }
    /// A wake's load has ended without an activation.
    fn refuse_wake(&mut self, actor: &str) {
        if let Some(s) = self.actors.get_mut(actor)
            && s.woken
        {
            s.woken = false;
            self.out.push(Effect::WakeRefused(actor.to_owned()));
        }
    }
    fn refuse(&mut self, message: MessageId, reason: RefuseReason) {
        self.out.push(Effect::Refuse { message, reason });
    }
    fn refuse_mailbox(&mut self, actor: &str, reason: &RefuseReason) {
        let Some(s) = self.actors.get_mut(actor) else {
            return;
        };
        let box_ids: Vec<MessageId> = s.mailbox.drain(..).map(|m| m.id).collect();
        for id in box_ids {
            self.refuse(id, reason.clone());
        }
    }

    fn answer_mailbox_unknown(&mut self, actor: &str) {
        let Some(s) = self.actors.get_mut(actor) else {
            return;
        };
        for message in s.mailbox.drain(..) {
            self.out.push(Effect::Reply {
                message: message.id,
                outcome: Outcome::Unknown("this node lost the actor before it served".into()),
            });
        }
    }

    // ---- Loading ----

    fn enqueue(&mut self, now_ms: u64, actor: &str) {
        let Some(s) = self.actors.get_mut(actor) else {
            return;
        };
        let line = if s.mailbox.is_empty() {
            Line::Wake
        } else {
            Line::Asked
        };
        match s.queued {
            // A message now waits for a wake's load, so the load moves to the line of loads a message asked for.
            Some(Line::Wake) if line == Line::Asked => {
                s.queued = Some(Line::Asked);
                self.wakes.retain(|a| a != actor);
                self.asked.push_back(actor.to_owned());
                return;
            }
            Some(_) => return,
            None => {}
        }
        s.queued = Some(line);
        // Leftover work holds this load back, and the wait for room applies to it.
        if !s.in_flight.is_empty() {
            self.reached.hit(Probe::LoadBehindLeftoverWork);
            s.room_since_ms = Some(now_ms);
            self.room_waiting += 1;
        }
        self.line(line).push_back(actor.to_owned());
    }
    const fn line(&mut self, line: Line) -> &mut VecDeque<String> {
        match line {
            Line::Asked => &mut self.asked,
            Line::Wake => &mut self.wakes,
        }
    }
    /// Start each load that can start now: first the loads a message asked for, oldest first, then the loads with no
    /// message (a wake's or a read's), oldest first. A load with no message may not take the node's last
    /// `loading_limit` places (all but one, on a node with no more places than that), so a message's load finds a
    /// place once the loads before it end, however many wakes wait. Its cost: while messages' loads keep every load
    /// place busy, a wake waits.
    fn pump_loads(&mut self, now_ms: u64) {
        if (self.asked.is_empty() && self.wakes.is_empty()) || self.booting {
            return;
        }
        let limit = self.config.loaded_limit;
        let wake_places = limit
            .saturating_sub(self.config.loading_limit)
            .max(1)
            .min(limit);
        if self.pump_line(now_ms, Line::Asked, limit) {
            self.pump_line(now_ms, Line::Wake, wake_places);
        }
    }
    /// Start the loads of one line, oldest first, while fewer than `limit` actors are loaded. False when the loading
    /// limit or `limit` stopped it.
    fn pump_line(&mut self, now_ms: u64, line: Line, limit: usize) -> bool {
        let mut i = 0;
        let mut loading = self.loading_count();
        let mut loaded = None;
        while let Some(actor) = self.line(line).get(i).cloned() {
            let Some(s) = self.actors.get_mut(&actor) else {
                self.line(line).remove(i);
                continue;
            };
            if !s.wants_load() || s.stage != Stage::Waiting {
                Self::unqueue(s, &mut self.room_waiting);
                self.line(line).remove(i);
                self.remove_if_done(&actor);
                continue;
            }
            // Every message for it was refused while it waited, and a wake still wants it: it waits on as a wake's
            // load, at the back of that line.
            if line == Line::Asked && s.mailbox.is_empty() {
                s.queued = Some(Line::Wake);
                self.asked.remove(i);
                self.wakes.push_back(actor);
                continue;
            }
            if !s.in_flight.is_empty() {
                i += 1;
                continue;
            }
            if loading >= self.config.loading_limit {
                self.reached.hit(Probe::LoadingLimitReached);
                return false;
            }
            let count = *loaded.get_or_insert_with(|| self.loaded_count());
            let Some(s) = self.actors.get_mut(&actor) else {
                return false;
            };
            if count >= self.config.loaded_limit {
                self.reached.hit(Probe::NodeFull);
                self.start_room_waits(now_ms);
                self.make_room();
                return false;
            }
            // Only a wake's line stops below the node's limit. The node is not full, so the wake waits in its line
            // with no wait for room, and an idle actor is closed for it only when that frees a place a wake may take.
            if count >= limit {
                self.reached.hit(Probe::WakeLeftRoom);
                if count == limit {
                    self.make_room();
                }
                return false;
            }
            Self::unqueue(s, &mut self.room_waiting);
            s.stage = Stage::Claiming;
            s.woke = WakeTimes {
                claim_ms: self.wall_ms,
                ..WakeTimes::default()
            };
            // The newest message's lookup is the freshest read of the record this node has.
            let known = s.mailbox.back().and_then(|m| m.known_owner);
            self.line(line).remove(i);
            self.out.push(Effect::Claim { actor, known });
            loading += 1;
            loaded = Some(count + 1);
        }
        true
    }
    /// The node is full, so every actor waiting to load waits for room, and each one's limit runs
    /// from now. Counting only the first would leave the limit on waiters unreached, and give
    /// each actor behind it a wait of its own at the front.
    fn start_room_waits(&mut self, now_ms: u64) {
        if self.room_waiting >= self.asked.len() + self.wakes.len() {
            return;
        }
        for actor in self.asked.iter().chain(&self.wakes) {
            if let Some(s) = self.actors.get_mut(actor)
                && s.room_since_ms.is_none()
            {
                s.room_since_ms = Some(now_ms);
                self.room_waiting += 1;
            }
        }
    }
    const fn unqueue(s: &mut Slot, room_waiting: &mut usize) {
        s.queued = None;
        if s.room_since_ms.take().is_some() {
            *room_waiting -= 1;
        }
    }
    /// Unload the idle actor used least recently, if the actors already closing will not
    /// make room for everyone waiting.
    fn make_room(&mut self) {
        let closing = self
            .actors
            .values()
            .filter(|s| s.stage == Stage::Closing)
            .count();
        if closing >= self.room_waiting.max(1) {
            return;
        }
        let oldest = self
            .actors
            .iter()
            .filter(|(_, s)| s.idle() && !s.pinned && s.close_retry_at_ms.is_none())
            .min_by_key(|(name, s)| (s.last_started_ms, name.as_str()))
            .map(|(name, _)| name.clone());
        if let Some(actor) = oldest {
            self.reached.hit(Probe::ClosedToMakeRoom);
            self.send_close(&actor);
        }
    }
    fn route(&mut self, actor: &str, node: u64, address: String) {
        if self
            .actors
            .get(actor)
            .is_some_and(|s| s.stage == Stage::Claiming)
        {
            self.reached.hit(Probe::Routed);
            self.caps.lost(actor);
            if self.actors.get(actor).is_some_and(|s| s.woken) {
                self.out.push(Effect::WakeMoved {
                    actor: actor.to_owned(),
                    node,
                    address: address.clone(),
                });
            }
            self.refuse_mailbox(actor, &RefuseReason::Moved { node, address });
            self.refuse_wake(actor);
            if let Some(s) = self.actors.get_mut(actor) {
                s.stage = Stage::Waiting;
            }
            self.remove_if_done(actor);
        }
    }
    fn build(&mut self, now_ms: u64, a: &Activation) {
        let work = self.new_work(&a.actor);
        let limit = self.config.hook_limit_ms;
        if let Some(s) = self.actors.get_mut(&a.actor) {
            s.in_flight.insert((work, Part::Task));
            s.building = Some((work, now_ms + limit));
        }
        self.out.push(Effect::Build {
            work,
            activation: a.clone(),
        });
    }
    fn built(&mut self, now_ms: u64, work: u64, a: &Activation, change: TimerChange) {
        let current = self
            .actors
            .get(&a.actor)
            .is_some_and(|s| s.holds(a) && s.building.is_some_and(|(w, _)| w == work));
        if !current {
            self.reached.hit(Probe::HookFinishedTooLate);
            // The hook was too slow, or the actor was fenced. Its instance has no place here.
            self.out.push(Effect::DropInstance(a.actor.clone()));
            self.finish_part(now_ms, work, Part::Task);
            return;
        }
        let load = self.stage(&a.actor) == Some(Stage::Building);
        if let Some(s) = self.actors.get_mut(&a.actor) {
            // A wake is told once. Only a build that ends a wake (Building) is one: a rebuild after a run rolled back or a
            // timer failed (Rebuilding) keeps the activation, its claim and its restore, so it is the same wake again.
            let woke = s.stage == Stage::Building;
            s.building = None;
            s.stage = Stage::Ready;
            s.idle_since_ms = now_ms;
            s.earliest_ms = change.earliest_ms;
            s.timer_due |= change.earliest_ms.is_some_and(|e| e <= self.wall_ms);
            s.for_a_read &= !s.timer_due;
            if woke {
                s.woke.ready_ms = self.wall_ms;
                self.out.push(Effect::Woke {
                    activation: a.clone(),
                    times: s.woke,
                });
            }
        }
        self.out.push(Effect::Loaded {
            activation: a.clone(),
            change,
        });
        self.finish_part(now_ms, work, Part::Task);
        self.try_start(now_ms, &a.actor);
        // A wake's load with nothing to run is all that went through.
        if load && self.actors.get(&a.actor).is_some_and(Slot::idle) {
            self.wait_again(now_ms, &a.actor);
        }
        self.settle(now_ms, &a.actor);
    }
    fn build_failed(&mut self, now_ms: u64, work: u64, a: &Activation) {
        let current = self
            .actors
            .get(&a.actor)
            .is_some_and(|s| s.holds(a) && s.building.is_some_and(|(w, _)| w == work));
        if current {
            self.reached.hit(Probe::HookFailed);
            self.hook_failed(now_ms, &a.actor);
        }
        self.finish_part(now_ms, work, Part::Task);
    }
    /// No handler ran for the waiting messages, so a refusal is true. Messages that arrive
    /// from now on wait, and start the next load once this activation has closed.
    fn hook_failed(&mut self, now_ms: u64, actor: &str) {
        self.refuse_mailbox(actor, &RefuseReason::LoadFailed);
        self.wait_again(now_ms, actor);
        if let Some(s) = self.actors.get_mut(actor) {
            s.building = None;
            s.hook_failed = true;
            s.stage = Stage::Closing;
            s.close_sent = false;
        }
        self.settle(now_ms, actor);
    }

    // ---- One handler ----

    fn try_start(&mut self, now_ms: u64, actor: &str) {
        let config = self.config;
        let Some(s) = self.actors.get_mut(actor) else {
            return;
        };
        if s.cap_wait_until_ms.is_some_and(|until| now_ms < until) {
            return;
        }
        s.cap_wait_until_ms = None;
        if s.stage != Stage::Ready || s.run.is_some() || s.log_full(&config) {
            if s.stage == Stage::Ready
                && s.run.is_none()
                && s.log_full(&config)
                && !s.mailbox.is_empty()
            {
                self.reached.hit(Probe::LogFull);
            }
            return;
        }
        let Some(activation) = s.activation.clone() else {
            return;
        };
        // A retry goes ahead of everything. A reconcile or a cleanup goes next and takes no turn.
        // After that a waiting message and a due timer take turns. At the size cap, a waiting message takes turns
        // with all of these, and who went through last says whose turn it is.
        let at_cap = self.caps.last(actor);
        let last_turn = at_cap.unwrap_or(s.last_turn);
        // What waits, taken before anything is chosen, for the report of the choice.
        let knew = at_cap.map(|last| CapChoice {
            chosen: Chosen::Message,
            last,
            waiting: s.mailbox.len(),
            accepted_rebuilding: s
                .mailbox
                .iter()
                .any(|m| s.accepted_rebuilding == Some(m.id)),
            retry: s.retry.is_some(),
            reconcile: s.reconcile,
            cleanup: !s.cleanups.is_empty(),
            timer_due: s.timer_due,
        });
        let library = if at_cap == Some(Turn::Timer) && !s.mailbox.is_empty() {
            None
        } else if let Some(firing) = s.retry.take() {
            Some(LibraryRun::Retry(firing))
        } else if s.reconcile {
            s.reconcile = false;
            Some(LibraryRun::Reconcile)
        } else {
            s.cleanups
                .pop_front()
                .map(|entry| LibraryRun::Cleanup { entry })
        };
        let kind = match library {
            Some(run) => RunKind::Library(run),
            None => match (s.mailbox.is_empty(), s.timer_due) {
                (true, false) => return,
                (false, false) => RunKind::Message,
                (true, true) => RunKind::Timer,
                (false, true) if last_turn == Turn::Timer => RunKind::Message,
                (false, true) => RunKind::Timer,
            },
        };
        // An overdue timer takes its turn at its group's pace, and whatever else waits goes on. It is not
        // due again until the next look at the timers, so it can unload as an idle actor does.
        let mut kind = kind;
        let mut paced = None;
        let mut let_by_pace = false;
        if kind == RunKind::Timer
            && let Some(pace) = &s.pace
        {
            let late_ms = s
                .earliest_ms
                .map_or(0, |at| self.wall_ms.saturating_sub(at));
            match self.paces.turn(pace, late_ms, now_ms) {
                pace::Turn::OnTime => {}
                pace::Turn::Go => paced = Some(pace.group.clone()),
                pace::Turn::Wait if s.mailbox.is_empty() => {
                    s.timer_due = false;
                    return;
                }
                pace::Turn::Wait => {
                    s.timer_due = false;
                    kind = RunKind::Message;
                    let_by_pace = true;
                }
            }
        }
        let message = if kind == RunKind::Message {
            s.mailbox.pop_front()
        } else {
            None
        };
        if kind == RunKind::Timer {
            s.timer_due = false;
        }
        let chosen = match &kind {
            RunKind::Message => Chosen::Message,
            RunKind::Timer => Chosen::Timer,
            RunKind::Library(LibraryRun::Retry(_)) => Chosen::Retry,
            RunKind::Library(LibraryRun::Reconcile) => Chosen::Reconcile,
            RunKind::Library(LibraryRun::Cleanup { .. }) => Chosen::Cleanup,
        };
        let cap_choice = knew.map(|knew| CapChoice { chosen, ..knew });
        let turn_before = s.last_turn;
        match kind {
            RunKind::Message => s.last_turn = Turn::Message,
            RunKind::Timer => s.last_turn = Turn::Timer,
            RunKind::Library(_) => {}
        }
        self.caps.took(now_ms, actor, cap_turn(message.is_some()));
        let work = self.next_work;
        self.next_work += 1;
        self.owners.insert(work, actor.to_owned());
        s.in_flight.insert((work, Part::Task));
        s.last_started_ms = now_ms;
        s.close_retry_at_ms = None;
        s.run = Some(Running {
            work,
            kind: kind.clone(),
            turn_before,
            message: message.as_ref().map(|m| m.id),
            paced,
            let_by_pace,
            cap_choice,
            deadline_ms: message
                .as_ref()
                .and_then(|m| m.limit_ms)
                .map(|limit| now_ms + limit),
            holding_entry: false,
            firing: None,
            change: None,
            current: None,
            retire: vec![],
            nothing: false,
            cancelled: false,
            returned: None,
            failed: None,
            times: CommitTimes {
                started_ms: self.wall_ms,
                ..CommitTimes::default()
            },
        });
        let now_wall = self.wall_ms;
        self.out.push(match (kind, message) {
            (RunKind::Library(run), _) => Effect::StartLibrary {
                work,
                activation,
                run,
                now_ms: now_wall,
            },
            (RunKind::Message, Some(message)) => Effect::Start {
                work,
                activation,
                message,
            },
            _ => Effect::StartTimer {
                work,
                activation,
                now_ms: now_wall,
            },
        });
    }
    fn new_work(&mut self, actor: &str) -> u64 {
        let work = self.next_work;
        self.next_work += 1;
        self.owners.insert(work, actor.to_owned());
        work
    }
    /// The actor whose running handler is still `work`.
    fn running(&self, work: u64) -> Option<String> {
        let actor = self.owners.get(&work)?;
        self.actors
            .get(actor)?
            .run
            .as_ref()
            .is_some_and(|r| r.work == work)
            .then(|| actor.clone())
    }
    fn returned(
        &mut self,
        work: u64,
        result: RunResult,
        (sends, notes): (Vec<Outgoing>, Vec<Vec<u8>>),
        timers: TimerReport,
    ) {
        let Some(actor) = self.running(work) else {
            self.reached.hit(Probe::ReturnedAfterFence);
            // A fence ended this handler. Whatever it returned has no place here.
            if let Some(actor) = self.owners.get(&work).cloned() {
                self.out.push(Effect::DropInstance(actor));
            }
            return;
        };
        let Some(s) = self.actors.get_mut(&actor) else {
            return;
        };
        let Some(activation) = s.activation.clone() else {
            return;
        };
        let Some(run) = s.run.as_mut() else { return };
        s.in_flight.insert((work, Part::Disk));
        run.times.returned_ms = self.wall_ms;
        run.times.asked_ms = self.wall_ms;
        run.firing = timers.firing;
        run.change = timers.change;
        match result {
            // A handler that returned OK past its limit still failed.
            RunResult::Ok(_) if run.cancelled => {
                self.reached.hit(Probe::OkPastLimit);
                run.failed = Some("the handler ran past its limit".into());
                self.out.push(Effect::Rollback { work, actor });
            }
            RunResult::Ok(reply) => {
                run.returned = Some((reply, sends, notes));
                let cleanup = matches!(run.kind, RunKind::Library(LibraryRun::Cleanup { .. }));
                let moving = matches!(run.kind, RunKind::Library(LibraryRun::Reconcile));
                // A cleanup writes nothing. Any other run asks what it does about its entry.
                match run.change.clone().filter(|_| !cleanup) {
                    Some(change) => self.out.push(Effect::PlanEntry {
                        work,
                        activation,
                        change,
                        moving,
                    }),
                    None => self.out.push(Effect::Commit {
                        work,
                        actor,
                        current: None,
                    }),
                }
            }
            RunResult::NothingDue => {
                run.returned = Some((vec![], vec![], vec![]));
                run.nothing = true;
                self.out.push(Effect::Commit {
                    work,
                    actor,
                    current: None,
                });
            }
            RunResult::Err(error) | RunResult::Panicked(error) => {
                run.failed = Some(error);
                self.out.push(Effect::Rollback { work, actor });
            }
            RunResult::Cancelled => {
                self.reached.hit(Probe::HandlerCancelled);
                run.failed = Some("the handler ran past its limit".into());
                self.out.push(Effect::Rollback { work, actor });
            }
        }
    }
    fn committed(&mut self, now_ms: u64, work: u64, seq: u64, log_frames: u64) {
        let Some(actor) = self.running(work) else {
            self.reached.hit(Probe::CommitAfterFence);
            // It landed after a fence, and this activation has nothing left to tell anyone.
            if let Some(actor) = self.owners.get(&work).cloned() {
                self.out.push(Effect::DropInstance(actor));
            }
            self.finish_part(now_ms, work, Part::Disk);
            return;
        };
        let Some(s) = self.actors.get_mut(&actor) else {
            return;
        };
        let Some(run) = s.run.take() else { return };
        let Some(activation) = s.activation.clone() else {
            return;
        };
        self.caps.committed(&self.config, now_ms, &actor, seq);
        let (reply, sends, notes) = run.returned.unwrap_or_default();
        let message = run.message;
        if log_frames != s.log_frames {
            s.log_resettable = false;
            s.for_a_read = false;
        }
        s.log_frames = log_frames;
        s.idle_since_ms = now_ms;
        let moving = matches!(run.kind, RunKind::Library(LibraryRun::Reconcile));
        let mut retire = run.retire;
        if let RunKind::Library(LibraryRun::Cleanup { entry }) = run.kind {
            retire.push(entry);
        }
        let change = run.change.map(|mut change| {
            if let Some(current) = run.current {
                change.current = current;
            }
            change
        });
        if run.nothing {
            s.last_turn = run.turn_before;
            if let Some(group) = &run.paced {
                self.paces.ended(group);
            }
            if let Some(change) = change {
                s.earliest_ms = change.earliest_ms;
                self.out.push(Effect::Observed {
                    activation,
                    change,
                    moving,
                });
            }
            self.finish_part(now_ms, work, Part::Disk);
            self.wait_again(now_ms, &actor);
            self.try_start(now_ms, &actor);
            return;
        }
        if let Some(change) = change {
            // The next run starts in this step, so the turn rule has to see this deadline now.
            s.earliest_ms = change.earliest_ms;
            s.timer_due |= change.earliest_ms.is_some_and(|e| e <= self.wall_ms);
            s.for_a_read &= !s.timer_due;
            self.out.push(Effect::TimersCommitted {
                activation: activation.clone(),
                change,
            });
        }
        let ticket = self.next_ticket;
        self.next_ticket += 1;
        s.tickets.insert(
            ticket,
            Ticket {
                message,
                paced: run.paced,
                outcome: Outcome::Ok(reply),
                sends,
                notes,
                retire: retire.clone(),
                seq,
                times: CommitTimes {
                    committed_ms: self.wall_ms,
                    ..run.times
                },
            },
        );
        self.out.push(Effect::Hold {
            activation,
            ticket,
            message,
            seq,
            retire,
        });
        self.finish_part(now_ms, work, Part::Disk);
        self.wait_again(now_ms, &actor);
        self.try_start(now_ms, &actor);
    }
    fn commit_failed(&mut self, now_ms: u64, work: u64, error: String) {
        let Some(actor) = self.running(work) else {
            self.finish_part(now_ms, work, Part::Disk);
            return;
        };
        let Some(s) = self.actors.get_mut(&actor) else {
            return;
        };
        if let Some(run) = s.run.as_mut() {
            run.returned = None;
            run.failed = Some(error);
        }
        self.reached.hit(Probe::CommitFailed);
        // SQLite rolled back already. This reports the sequence number the error waits for.
        self.out.push(Effect::Rollback { work, actor });
    }
    fn planned(
        &mut self,
        work: u64,
        current: Option<Option<String>>,
        retire: Vec<String>,
        wait: bool,
    ) {
        let Some(actor) = self.running(work) else {
            return;
        };
        let Some(run) = self.actors.get_mut(&actor).and_then(|s| s.run.as_mut()) else {
            return;
        };
        run.current = current.clone();
        run.retire = retire;
        if wait {
            run.holding_entry = true;
            if let Some(s) = self.actors.get_mut(&actor) {
                s.for_a_read = false;
            }
        } else {
            self.out.push(Effect::Commit {
                work,
                actor,
                current,
            });
        }
    }
    /// The bucket holds the entry, so a crash from here on leaves a saved timer with its entry.
    fn entry_stored(&mut self, work: u64) {
        let Some(actor) = self.running(work) else {
            return;
        };
        let Some(run) = self.actors.get_mut(&actor).and_then(|s| s.run.as_mut()) else {
            return;
        };
        if run.holding_entry {
            run.holding_entry = false;
            run.times.asked_ms = self.wall_ms;
            let current = run.current.clone();
            self.out.push(Effect::Commit {
                work,
                actor,
                current,
            });
        }
    }
    /// The entry never came back, so the run rolls back and takes the handler error path.
    fn fail_entry(&mut self, work: u64, error: &str) {
        let Some(actor) = self.running(work) else {
            return;
        };
        let Some(run) = self.actors.get_mut(&actor).and_then(|s| s.run.as_mut()) else {
            return;
        };
        if run.failed.is_none() {
            run.holding_entry = false;
            run.returned = None;
            run.failed = Some(error.to_owned());
            self.out.push(Effect::Rollback { work, actor });
        }
    }
    fn rolled_back(&mut self, now_ms: u64, work: u64, seq: u64, at_its_cap: bool) {
        let Some(actor) = self.running(work) else {
            self.finish_part(now_ms, work, Part::Disk);
            return;
        };
        let Some(s) = self.actors.get_mut(&actor) else {
            return;
        };
        let Some(run) = s.run.take() else { return };
        if let Some(group) = &run.paced {
            self.paces.ended(group);
        }
        let Some(activation) = s.activation.clone() else {
            return;
        };
        self.reached.hit(Probe::HandlerRolledBack);
        s.idle_since_ms = now_ms;
        // A name this run took has no saved state behind it, so it can go at once.
        self.out.push(Effect::Abandoned {
            activation: activation.clone(),
            work,
        });
        if at_its_cap {
            let by = cap_turn(run.message.is_some());
            self.wait_out_cap(now_ms, &activation, seq, by);
        } else {
            self.wait_again(now_ms, &actor);
        }
        let Some(s) = self.actors.get_mut(&actor) else {
            return;
        };
        match run.kind {
            RunKind::Message => {
                s.stage = Stage::Rebuilding;
                let ticket = self.next_ticket;
                self.next_ticket += 1;
                s.tickets.insert(
                    ticket,
                    Ticket {
                        message: run.message,
                        paced: None,
                        outcome: Outcome::HandlerError(run.failed.unwrap_or_default()),
                        sends: vec![],
                        notes: vec![],
                        retire: vec![],
                        seq,
                        times: run.times,
                    },
                );
                self.out.push(Effect::Hold {
                    activation: activation.clone(),
                    ticket,
                    message: run.message,
                    seq,
                    retire: vec![],
                });
                self.finish_part(now_ms, work, Part::Disk);
                self.build(now_ms, &activation);
            }
            // Nobody waits on a timer's error. The retry run goes next, after the rebuild.
            RunKind::Timer => {
                s.stage = Stage::Rebuilding;
                s.retry = run.firing;
                self.finish_part(now_ms, work, Part::Disk);
                self.build(now_ms, &activation);
            }
            // A library run holds no instance, so nothing needs rebuilding.
            RunKind::Library(_) => {
                self.finish_part(now_ms, work, Part::Disk);
                self.try_start(now_ms, &actor);
            }
        }
    }

    /// What went through after a wait at the size cap has ended. Unless a commit wrote, this
    /// actor waits twice as long. An actor with no mark goes on as it was.
    fn wait_again(&mut self, now_ms: u64, actor: &str) {
        if self.caps.again(&self.config, now_ms, actor) {
            self.wait_at_cap(actor);
        }
    }
    /// This actor runs nothing until its wait ends. No handler ran for the waiting messages, so a
    /// refusal is true.
    fn wait_at_cap(&mut self, actor: &str) {
        if let Some(s) = self.actors.get_mut(actor) {
            if !s.mailbox.is_empty() {
                self.caps.refused(actor);
            }
            if s.activation.is_some() {
                s.cap_wait_until_ms = self.caps.own_from(actor);
            }
        }
        self.refuse_mailbox(actor, &RefuseReason::AtItsCap);
        self.refuse_wake(actor);
    }
    /// A run failed at the size cap, so this actor waits before its next.
    fn wait_out_cap(&mut self, now_ms: u64, a: &Activation, seq: u64, by: Turn) {
        let wait_ms = self.caps.failed(&self.config, now_ms, a, seq, by);
        self.wait_at_cap(&a.actor);
        self.out.push(Effect::AtItsCap {
            activation: a.clone(),
            wait_ms,
        });
    }

    // ---- Leaving ----

    fn release(&mut self, now_ms: u64, a: &Activation, tickets: Vec<u64>) {
        let Some(s) = self.actors.get_mut(&a.actor).filter(|s| s.holds(a)) else {
            return;
        };
        let mut out = vec![];
        let mut retire = vec![];
        for id in tickets {
            if let Some(t) = s.tickets.remove(&id) {
                if let Some(group) = &t.paced {
                    self.paces.ended(group);
                }
                if self.config.seam || self.config.tell_commits {
                    out.push(Effect::Confirmed {
                        activation: a.clone(),
                        seq: t.seq,
                        notes: t.notes,
                        times: CommitTimes {
                            confirmed_ms: self.wall_ms,
                            ..t.times
                        },
                    });
                }
                // A caller that has the reply can rely on the sends having left.
                for message in t.sends {
                    out.push(Effect::Deliver {
                        from: a.actor.clone(),
                        message,
                    });
                }
                if let Some(message) = t.message {
                    out.push(Effect::Reply {
                        message,
                        outcome: t.outcome,
                    });
                }
                retire.extend(t.retire);
            }
        }
        s.idle_since_ms = now_ms;
        self.out.append(&mut out);
        if !retire.is_empty() {
            self.out.push(Effect::Retire(retire));
        }
        self.settle(now_ms, &a.actor);
    }
    /// A fence: this node lost the actor. Held and running messages may have taken effect,
    /// so their outcome is unknown. Waiting messages reached no handler, so they are
    /// refused. Leftover work stays in `in_flight`, and holds any reload back.
    fn fence(&mut self, actor: &str, reason: &RefuseReason) {
        let Some(s) = self.actors.get_mut(actor) else {
            return;
        };
        let was_loaded = s.loaded();
        // A holder found replaced before it served. Nothing ran here, and whoever waits for it hears
        // at once that the actor is in another's hands: the kind of answer a stale holder gives.
        let before_serving = s.stage == Stage::Starting;
        let tickets = std::mem::take(&mut s.tickets);
        let run = s.run.take();
        let building = s.building.take();
        let activation = s.activation.take();
        let storage_failed = s.storage_failed;
        s.forget_timers();
        s.stage = Stage::Waiting;
        s.hook_failed = false;
        s.close_sent = false;
        s.close_retry_at_ms = None;
        s.log_frames = 0;
        s.log_resettable = false;
        s.pinned = false;
        s.let_go = false;
        s.for_a_read = false;
        if !tickets.is_empty() {
            self.reached.hit(Probe::FenceDroppedTickets);
        }
        if run.is_some() {
            self.reached.hit(Probe::FenceCancelledHandler);
        }
        if building.is_some() {
            self.reached.hit(Probe::FenceCancelledHook);
        }
        for t in tickets.into_values() {
            if let Some(group) = &t.paced {
                self.paces.ended(group);
            }
            if let Some(message) = t.message {
                self.out.push(Effect::Reply {
                    message,
                    outcome: Outcome::Unknown("this node lost the actor".into()),
                });
            }
        }
        if let Some(run) = run {
            if let Some(group) = &run.paced {
                self.paces.ended(group);
            }
            if let Some(message) = run.message {
                self.out.push(Effect::Reply {
                    message,
                    outcome: Outcome::Unknown("this node lost the actor".into()),
                });
            }
            if run.returned.is_none() && run.failed.is_none() {
                self.out.push(Effect::Cancel { work: run.work });
            }
            // Its transaction is open and no commit is coming. The work stays in `in_flight`,
            // so a reload waits for the transaction to close.
            if run.holding_entry {
                self.out.push(Effect::Rollback {
                    work: run.work,
                    actor: actor.to_owned(),
                });
                if let Some(a) = &activation {
                    self.out.push(Effect::Abandoned {
                        activation: a.clone(),
                        work: run.work,
                    });
                }
            }
        }
        if let Some(a) = activation {
            if !storage_failed {
                self.caps.lost(actor);
            }
            self.out.push(Effect::Unloaded(a));
        }
        self.refuse_wake(actor);
        if let Some((work, _)) = building {
            self.out.push(Effect::Cancel { work });
        }
        if before_serving {
            self.answer_mailbox_unknown(actor);
        }
        self.refuse_mailbox(actor, reason);
        if was_loaded {
            self.out.push(Effect::DropInstance(actor.to_owned()));
        }
    }
    fn close_refused(&mut self, now_ms: u64, a: &Activation) {
        let retry = self.config.close_retry_ms;
        let Some(s) = self.actors.get_mut(&a.actor).filter(|s| s.holds(a)) else {
            return;
        };
        if s.stage != Stage::Closing {
            return;
        }
        self.reached.hit(Probe::CloseRefused);
        s.close_sent = false;
        s.close_retry_at_ms = Some(now_ms + retry);
        if !s.hook_failed {
            s.stage = Stage::Ready;
            self.try_start(now_ms, &a.actor);
        }
    }
    fn gone(&mut self, now_ms: u64, a: &Activation) {
        let Some(s) = self.actors.get_mut(&a.actor).filter(|s| s.holds(a)) else {
            return;
        };
        s.forget_timers();
        self.out.push(Effect::Unloaded(a.clone()));
        s.stage = Stage::Waiting;
        s.activation = None;
        s.hook_failed = false;
        s.close_sent = false;
        s.close_retry_at_ms = None;
        s.log_frames = 0;
        s.log_resettable = false;
        s.pinned = false;
        s.let_go = false;
        s.for_a_read = false;
        self.out.push(Effect::DropInstance(a.actor.clone()));
        self.settle(now_ms, &a.actor);
    }
    fn send_close(&mut self, actor: &str) {
        let Some(s) = self.actors.get_mut(actor) else {
            return;
        };
        let Some(activation) = s.activation.clone() else {
            return;
        };
        s.stage = Stage::Closing;
        s.close_sent = true;
        s.close_retry_at_ms = None;
        self.out.push(Effect::Close(activation));
    }
    fn shutdown(&mut self, now_ms: u64) {
        self.booting = false;
        self.admitting = false;
        self.shutting_down = true;
        let all: Vec<String> = self.actors.keys().cloned().collect();
        for actor in all {
            self.refuse_mailbox(&actor, &RefuseReason::ShuttingDown);
            self.refuse_wake(&actor);
            self.settle(now_ms, &actor);
        }
    }
    /// Whatever this actor's state now calls for: a close, a load, or removal.
    fn settle(&mut self, now_ms: u64, actor: &str) {
        let shutting_down = self.shutting_down;
        let Some(s) = self.actors.get_mut(actor) else {
            return;
        };
        if s.stage == Stage::Closing
            && s.hook_failed
            && !s.close_sent
            && s.close_retry_at_ms.is_none()
            && s.tickets.is_empty()
        {
            self.send_close(actor);
            return;
        }
        if shutting_down && s.idle() && s.close_retry_at_ms.is_none() {
            self.send_close(actor);
            return;
        }
        if s.stage == Stage::Waiting {
            if !s.wants_load() {
                self.remove_if_done(actor);
            } else {
                self.enqueue(now_ms, actor);
            }
        }
    }
    fn remove_if_done(&mut self, actor: &str) {
        let done = self.actors.get(actor).is_some_and(|s| {
            s.stage == Stage::Waiting
                && !s.wants_load()
                && s.in_flight.is_empty()
                && s.queued.is_none()
        });
        if done {
            self.actors.remove(actor);
        }
    }
    fn finish_part(&mut self, now_ms: u64, work: u64, part: Part) {
        let Some(actor) = self.owners.get(&work).cloned() else {
            return;
        };
        let Some(s) = self.actors.get_mut(&actor) else {
            self.owners.remove(&work);
            return;
        };
        s.in_flight.remove(&(work, part));
        let still = s.in_flight.contains(&(work, Part::Task))
            || s.in_flight.contains(&(work, Part::Disk))
            || s.run.as_ref().is_some_and(|r| r.work == work)
            || s.building.is_some_and(|(w, _)| w == work);
        if !still {
            self.owners.remove(&work);
        }
        self.settle(now_ms, &actor);
    }

    // ---- Timers ----

    fn timer(&mut self, now_ms: u64) {
        self.paces.looked(now_ms);
        let names: Vec<String> = self.actors.keys().cloned().collect();
        for actor in names {
            self.timer_for(now_ms, &actor);
        }
    }
    fn timer_for(&mut self, now_ms: u64, actor: &str) {
        let config = self.config;
        let Some(s) = self.actors.get_mut(actor) else {
            return;
        };
        // What waited out the size cap may run now.
        if s.cap_wait_until_ms.is_some_and(|until| now_ms >= until) {
            self.try_start(now_ms, actor);
        }
        let Some(s) = self.actors.get_mut(actor) else {
            return;
        };
        // A limit also ends the wait for a wake entry, which ends in a rollback.
        if let Some(run) = s.run.as_ref()
            && run.holding_entry
            && !run.cancelled
            && run.deadline_ms.is_some_and(|d| now_ms >= d)
        {
            let work = run.work;
            self.fail_entry(work, "the handler ran past its limit");
        }
        let Some(s) = self.actors.get_mut(actor) else {
            return;
        };
        // A deadline after the return does nothing.
        if let Some(run) = s.run.as_mut()
            && !run.cancelled
            && run.returned.is_none()
            && run.failed.is_none()
            && run.deadline_ms.is_some_and(|d| now_ms >= d)
        {
            run.cancelled = true;
            self.reached.hit(Probe::DeadlinePassed);
            let work = run.work;
            self.out.push(Effect::Cancel { work });
        }
        let Some(s) = self.actors.get_mut(actor) else {
            return;
        };
        if let Some((work, limit)) = s.building
            && now_ms >= limit
        {
            // It stays in `in_flight` as leftover work, and frees its load place.
            self.reached.hit(Probe::HookTimedOut);
            self.out.push(Effect::Cancel { work });
            self.hook_failed(now_ms, actor);
        }
        let Some(s) = self.actors.get_mut(actor) else {
            return;
        };
        if s.room_since_ms
            .is_some_and(|since| now_ms >= since + config.room_wait_ms)
        {
            self.reached.hit(Probe::RoomWaitExpired);
            if s.room_since_ms.take().is_some() {
                self.room_waiting -= 1;
            }
            if let Some(line) = s.queued.take() {
                self.line(line).retain(|a| a != actor);
            }
            self.refuse_mailbox(actor, &RefuseReason::AtCapacity);
            self.refuse_wake(actor);
            self.remove_if_done(actor);
            return;
        }
        let retry_due = s.close_retry_at_ms.is_some_and(|at| now_ms >= at);
        if retry_due {
            self.reached.hit(Probe::CloseRetried);
            s.close_retry_at_ms = None;
            if s.stage == Stage::Closing && s.hook_failed {
                self.settle(now_ms, actor);
                return;
            }
            if s.idle() {
                self.send_close(actor);
                return;
            }
        }
        let idle_long_enough = !s.pinned && now_ms >= s.idle_since_ms + config.idle_ms;
        let read_done = s.for_a_read && !s.pinned;
        if s.idle() && s.close_retry_at_ms.is_none() && (s.let_go || read_done || idle_long_enough)
        {
            self.reached.hit(Probe::IdleClose);
            self.send_close(actor);
        }
    }
}

mod cap;
mod pace;
mod validate;

#[cfg(test)]
mod tests;
