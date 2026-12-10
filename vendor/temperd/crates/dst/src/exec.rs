//! The simulator's executor: it carries out what an `Engine` asks for, one step at a time,
//! so that a schedule can put any event between any two pieces of work.
//!
//! Handler futures are real, and they run real SQL on the simulated disk. They are polled
//! with a waker that does nothing, because the schedule decides when each one runs.
use super::{Cluster, Step, replay};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll, Waker};
use temper_sdk::determinism::scope;
use temperd_execution::actor::{Actor, Ctx, Release, Shared, Timer};
use temperd_execution::core::{Chosen, Stage};
use temperd_execution::engine::{Done, Engine, Input as EngineInput, Output, Work};
use temperd_execution::run::{self, Finished, Panicked};
use temperd_execution::{
    Config as ExecConfig, Firing, LibraryRun, Message, Outcome, Outgoing, RefuseReason, RunResult,
    TimerReport,
};
use temperd_ownership::{Activation, Effect};
use temperd_storage::local::Slot;
use temperd_storage::names::Plan;
use temperd_storage::node::{Notice, Output as NodeOutput};

mod trace_facts;

/// What a handler of the test actor does, in order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Op {
    /// Add this message's ID to the log, with a large row beside it, and mirror it in memory.
    Write,
    /// The large row alone. `WriteLog` finishes the write, so a handler can wait in between.
    WriteBlob,
    WriteLog,
    /// Read the log, and report if the instance's memory says otherwise.
    Read,
    /// Wait on an outside call, which `Step::Wake` completes.
    Await,
    /// Send a message to another actor.
    Send {
        to: String,
        id: u64,
    },
    /// Return an error, having changed memory first.
    Error,
    /// Panic, having changed memory first.
    Panic,
    /// Panic inside a database call, which poisons the lock.
    PanicInCall,
    /// Wait forever, so that only a deadline or a fence ends it.
    Hang,
    /// Write enough that SQLite spills uncommitted pages to the log.
    Spill,
    /// Choose what the activation hook does from now on. Saved like any other write.
    SetHook(HookMode),
    /// Set a timer. `setting` names this setting everywhere the audit looks.
    SetTimer {
        name: String,
        deadline_ms: u64,
        retries: u32,
        setting: u64,
        /// The firings that fail before one succeeds.
        fail: u32,
        /// What the firing does, once it gets past its failures.
        then: Vec<Op>,
    },
    CancelTimer {
        name: String,
    },
    /// What a type that writes no programs takes in place of one: the bytes of its message. See
    /// [`SimActor::WRITES_PROGRAMS`].
    Raw(Vec<u8>),
}

/// What a timer of the test actor carries.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TimerPayload {
    pub setting: u64,
    pub retries: u32,
    pub fail: u32,
    pub then: Vec<Op>,
}

/// What the test actor's activation hook does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HookMode {
    Normal,
    Fail,
    Panic,
    Hang,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Body {
    id: u64,
    ops: Vec<Op>,
}

/// What a handler's reply tells the audit.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ReplyBody {
    /// The log as this handler saw it.
    pub view: Vec<u64>,
    /// The instance's memory differed from what the database held.
    pub mismatch: bool,
}

const HOOK_KEY: &[u8] = b"hook/mode";
const HOOK_WROTE: &[u8] = b"hook/wrote";
const SMALL_BLOB: usize = 16;

async fn outside_call() {
    let mut waited = false;
    poll_fn(move |_| {
        if waited {
            Poll::Ready(())
        } else {
            waited = true;
            Poll::Pending
        }
    })
    .await;
}

/// What the simulator needs of an actor type beyond running it. A schedule speaks in programs and
/// the audit in logs, so each type says what those are in its own bytes. Everything else about a
/// run, from a future's polls to what the audit reads in the bucket, is the same for every type.
pub trait SimActor: Actor + std::fmt::Debug {
    /// Its handlers and timers do what a schedule's program says, so the audit can hold them to
    /// it: a timer's payload is a `TimerPayload`, and a program names each message its handler
    /// sends. A type whose handlers decide for themselves says no. A schedule then gives it its
    /// message as one `Op::Raw`, the audit takes [`Self::sent_by`]'s word for who sent what, and
    /// the cluster keeps [`Cluster::ends`] for whoever runs its nodes.
    const WRITES_PROGRAMS: bool = true;
    /// The audit holds this type to what holds for any actor, and to nothing it would have to read
    /// from a message or a reply. A type that writes no programs but says who sent what is not this.
    const OPAQUE: bool = false;
    /// For a type that writes no programs: which message's handler sent this message. None for a
    /// message a timer's firing sent, which no call stands behind.
    #[must_use]
    fn sent_by(out: u64, shared: &temperd_execution::actor::Shared) -> Option<u64> {
        let _ = (out, shared);
        None
    }
    /// The message that carries a schedule's program.
    fn program_body(id: u64, ops: &[Op]) -> Vec<u8>;
    /// The ID and the program in such a message.
    fn read_program(body: &[u8]) -> Result<(u64, Vec<Op>), String>;
    /// What this type's reply to such a message tells the audit.
    fn read_reply(reply: &[u8]) -> Result<ReplyBody, String>;
    /// The log this instance holds in memory, for the audit to compare with what is saved, if
    /// this type holds one.
    fn memory(&self) -> Option<&[u64]>;
    /// The activation hook managed to write, which it must not be able to do.
    fn hook_wrote(&self) -> bool;
}

/// Any actor, as the simulator runs it with nothing of its own to say. A type made by a crate that
/// can't name this one, because it ships and this harness does not, comes here. The audit reads
/// none of its messages, replies, payloads or memory, and holds it to what holds for any actor.
pub struct Opaque<A>(pub A);

impl<A> std::fmt::Debug for Opaque<A> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Opaque")
    }
}

impl<A: Actor> Actor for Opaque<A> {
    type Given = A::Given;
    async fn activate(given: &Self::Given, ctx: &mut Ctx) -> Result<Self, String> {
        A::activate(given, ctx).await.map(Self)
    }
    fn said_at_start(&self) -> Vec<u8> {
        self.0.said_at_start()
    }
    async fn handle(
        &mut self,
        given: &Self::Given,
        message: Vec<u8>,
        ctx: &mut Ctx,
    ) -> Result<Vec<u8>, String> {
        self.0.handle(given, message, ctx).await
    }
    async fn on_timer(
        &mut self,
        given: &Self::Given,
        ctx: &mut Ctx,
        timer: Timer,
    ) -> Result<(), String> {
        self.0.on_timer(given, ctx, timer).await
    }
    async fn on_give_up(
        &mut self,
        given: &Self::Given,
        ctx: &mut Ctx,
        timer: Timer,
    ) -> Result<(), String> {
        self.0.on_give_up(given, ctx, timer).await
    }
    fn fire_pace(&self) -> Option<temperd_execution::FirePace> {
        self.0.fire_pace()
    }
    fn told(&mut self) -> Vec<Vec<u8>> {
        self.0.told()
    }
    fn release(shared: &Shared) -> Option<Arc<dyn Release>> {
        A::release(shared)
    }
}

impl<A: Actor> SimActor for Opaque<A> {
    const WRITES_PROGRAMS: bool = false;
    const OPAQUE: bool = true;
    fn program_body(id: u64, ops: &[Op]) -> Vec<u8> {
        program_body(id, ops)
    }
    fn read_program(_body: &[u8]) -> Result<(u64, Vec<Op>), String> {
        Err("this actor's messages are its own".into())
    }
    fn read_reply(_reply: &[u8]) -> Result<ReplyBody, String> {
        Err("this actor's replies are its own".into())
    }
    fn memory(&self) -> Option<&[u64]> {
        None
    }
    fn hook_wrote(&self) -> bool {
        false
    }
}

/// The test actor. Its memory mirrors the log it saved, which is what lets the audit see
/// whether a failed handler's changes to memory lasted.
#[derive(Debug)]
pub struct TestActor {
    pub log: Vec<u64>,
    /// The activation hook managed to write, which it must not be able to do.
    pub hook_wrote: bool,
}

impl Actor for TestActor {
    type Given = ();
    async fn activate(_: &(), ctx: &mut Ctx) -> Result<Self, String> {
        let mode = ctx.get(HOOK_KEY)?;
        let mode = match mode {
            Some(bytes) => serde_json::from_slice(&bytes).map_err(|e| e.to_string())?,
            None => HookMode::Normal,
        };
        // A place for a fence, or the hook's limit, to land.
        outside_call().await;
        let log = ctx.with(replay::read_log)?;
        let hook_wrote = ctx.put(HOOK_WROTE, b"1").is_ok();
        match mode {
            HookMode::Normal => {}
            HookMode::Fail => return Err("the activation hook failed".into()),
            HookMode::Panic => panic!("the activation hook panicked"),
            HookMode::Hang => std::future::pending::<()>().await,
        }
        Ok(Self { log, hook_wrote })
    }

    /// A firing leaves a row saying so, in its own transaction, and a failing one leaves a row
    /// that its rollback has to undo.
    async fn on_timer(&mut self, _: &(), ctx: &mut Ctx, timer: Timer) -> Result<(), String> {
        let payload: TimerPayload =
            serde_json::from_slice(&timer.payload).map_err(|e| e.to_string())?;
        if timer.attempt < payload.fail {
            ctx.put(&replay::undone_key(payload.setting), b"1")?;
            return Err(format!("setting {} failed", payload.setting));
        }
        ctx.put(
            &replay::fired_key(payload.setting),
            &timer.attempt.to_be_bytes(),
        )?;
        for op in payload.then {
            match op {
                Op::Await => outside_call().await,
                Op::SetTimer { .. } | Op::CancelTimer { .. } => set_or_cancel(ctx, &op)?,
                Op::Error => return Err(format!("setting {} failed", payload.setting)),
                Op::Panic => panic!("setting {} panicked", payload.setting),
                Op::Hang => std::future::pending::<()>().await,
                other => return Err(format!("a firing cannot run {other:?}")),
            }
        }
        Ok(())
    }

    async fn handle(&mut self, _: &(), message: Vec<u8>, ctx: &mut Ctx) -> Result<Vec<u8>, String> {
        let Body { id, ops } = serde_json::from_slice(&message).map_err(|e| e.to_string())?;
        let mut mismatch = false;
        for op in ops {
            match op {
                Op::Write => {
                    self.log = ctx.with(|txn| replay::run_call(txn, id, true))?;
                }
                Op::WriteBlob => ctx.with(|txn| replay::write_blob(txn, id, SMALL_BLOB))?,
                Op::WriteLog => self.log = ctx.with(|txn| replay::write_log(txn, id))?,
                Op::Read => mismatch |= ctx.with(replay::read_log)? != self.log,
                Op::Await => outside_call().await,
                Op::Send { to, id } => ctx.send(to, id, program_body(id, &[Op::Write]))?,
                Op::Error => {
                    self.log.push(id);
                    return Err(format!("handler {id} failed"));
                }
                Op::Panic => {
                    self.log.push(id);
                    panic!("handler {id} panicked");
                }
                Op::PanicInCall => {
                    self.log.push(id);
                    ctx.with(|_| -> Result<(), temperd_execution::Failure> {
                        panic!("handler {id} panicked inside a call")
                    })?;
                }
                Op::Hang => std::future::pending::<()>().await,
                Op::Spill => ctx.with(|txn| replay::spill(txn, id))?,
                Op::SetHook(mode) => {
                    let bytes = serde_json::to_vec(&mode).map_err(|e| e.to_string())?;
                    ctx.put(HOOK_KEY, &bytes)?;
                }
                Op::SetTimer { .. } | Op::CancelTimer { .. } => set_or_cancel(ctx, &op)?,
                Op::Raw(_) => return Err("the test actor runs programs, not bytes".into()),
            }
        }
        let view = ctx.with(replay::read_log)?;
        serde_json::to_vec(&ReplyBody { view, mismatch }).map_err(|e| e.to_string())
    }
}

impl SimActor for TestActor {
    fn program_body(id: u64, ops: &[Op]) -> Vec<u8> {
        program_body(id, ops)
    }
    fn read_program(body: &[u8]) -> Result<(u64, Vec<Op>), String> {
        let Body { id, ops } = serde_json::from_slice(body).map_err(|e| e.to_string())?;
        Ok((id, ops))
    }
    fn read_reply(reply: &[u8]) -> Result<ReplyBody, String> {
        serde_json::from_slice(reply).map_err(|e| e.to_string())
    }
    fn memory(&self) -> Option<&[u64]> {
        Some(&self.log)
    }
    fn hook_wrote(&self) -> bool {
        self.hook_wrote
    }
}

/// Set or cancel a timer. The row saying a setting ended goes in the same transaction, so the
/// audit can tell an ended setting from a lost one.
fn set_or_cancel(ctx: &mut Ctx, op: &Op) -> Result<(), String> {
    match op {
        Op::SetTimer {
            name,
            deadline_ms,
            retries,
            setting,
            fail,
            then,
        } => {
            note_replaced(ctx, name)?;
            let payload = serde_json::to_vec(&TimerPayload {
                setting: *setting,
                retries: *retries,
                fail: *fail,
                then: then.clone(),
            })
            .map_err(|e| e.to_string())?;
            ctx.set_timer(name, *deadline_ms, &payload, *retries)
        }
        Op::CancelTimer { name } => {
            note_replaced(ctx, name)?;
            ctx.cancel_timer(name)
        }
        other => Err(format!("{other:?} is not a timer change")),
    }
}
fn note_replaced(ctx: &mut Ctx, name: &str) -> Result<(), String> {
    let row = ctx.with(|txn| txn.timer(name))?;
    if let Some(row) = row {
        let old: TimerPayload = serde_json::from_slice(&row.payload).map_err(|e| e.to_string())?;
        ctx.put(&replay::ended_key(old.setting), b"1")?;
    }
    Ok(())
}

/// A message for the test actor.
#[must_use]
pub fn program_body(id: u64, ops: &[Op]) -> Vec<u8> {
    if let [Op::Raw(body)] = ops {
        return body.clone();
    }
    serde_json::to_vec(&Body {
        id,
        ops: ops.to_vec(),
    })
    .expect("a program serializes")
}
pub(super) fn writes(ops: &[Op]) -> bool {
    ops.iter().any(|op| matches!(op, Op::Write | Op::WriteLog))
}

/// The limits a schedule runs under. A step's argument, so a replay uses them too.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecTuning {
    pub mailbox_limit: usize,
    pub loaded_limit: usize,
    pub loading_limit: usize,
    pub room_wait_ms: u64,
    pub room_waiters: usize,
    pub idle_ms: u64,
    pub close_retry_ms: u64,
    pub hook_limit_ms: u64,
    pub log_limit_frames: u64,
    /// This node runs for the elected scanner. Off, a run has no scanner requests at all.
    #[serde(default)]
    pub scanner: bool,
    #[serde(default)]
    pub wake_limit: Option<usize>,
    /// How often the elected scanner lists what is due. By default, what the release runtime has.
    #[serde(default)]
    pub scan_ms: Option<u64>,
    /// An entry PUT unconfirmed after this long fails its run. By default, what the release runtime
    /// has. Left out of a step's text when unset, so a run that never sets it keeps its trace.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry_limit_ms: Option<u64>,
    /// What the actor machine's seam asks of a node is on.
    #[serde(default)]
    pub seam: bool,
    /// An activation's hook waits for its first snapshot in the bucket.
    #[serde(default)]
    pub start_after_snapshot: bool,
    /// A node that has not had its lease yet holds what comes in until it has.
    #[serde(default)]
    pub waits_for_its_lease: bool,
    /// Each confirmed commit told as it happens on a node with no seam, as `temperd_execution::Config::of_a_node`
    /// has it, for what a node's program runs off its handlers. Off, a run with no seam tells none.
    #[serde(default)]
    pub tell_commits: bool,
}
impl Default for ExecTuning {
    fn default() -> Self {
        let c = ExecConfig::default();
        Self {
            mailbox_limit: c.mailbox_limit,
            loaded_limit: c.loaded_limit,
            loading_limit: c.loading_limit,
            room_wait_ms: c.room_wait_ms,
            room_waiters: c.room_waiters,
            idle_ms: c.idle_ms,
            close_retry_ms: c.close_retry_ms,
            hook_limit_ms: c.hook_limit_ms,
            log_limit_frames: c.log_limit_frames,
            scanner: false,
            wake_limit: None,
            scan_ms: None,
            entry_limit_ms: None,
            seam: false,
            start_after_snapshot: false,
            waits_for_its_lease: false,
            tell_commits: c.tell_commits,
        }
    }
}
impl ExecTuning {
    pub(super) fn config(self, timing: temperd_ownership::Timing) -> ExecConfig {
        ExecConfig {
            mailbox_limit: self.mailbox_limit,
            loaded_limit: self.loaded_limit,
            loading_limit: self.loading_limit,
            room_wait_ms: self.room_wait_ms,
            room_waiters: self.room_waiters,
            idle_ms: self.idle_ms,
            close_retry_ms: self.close_retry_ms,
            hook_limit_ms: self.hook_limit_ms,
            log_limit_frames: self.log_limit_frames,
            timers: temperd_timers::Config {
                elect: self.scanner,
                wake_limit: self
                    .wake_limit
                    .unwrap_or(temperd_timers::Config::default().wake_limit),
                scan_ms: self
                    .scan_ms
                    .unwrap_or(temperd_timers::Config::default().scan_ms),
                entry_limit_ms: self
                    .entry_limit_ms
                    .unwrap_or(temperd_timers::Config::default().entry_limit_ms),
                request_ms: timing.request_ms,
                entry_retry_ms: timing.retry_ms,
                ..temperd_timers::Config::default()
            },
            seam: self.seam,
            start_after_snapshot: self.start_after_snapshot,
            waits_for_its_lease: self.waits_for_its_lease,
            tell_commits: self.tell_commits,
            ..ExecConfig::default()
        }
    }
}

type Handler<A> = Pin<Box<dyn Future<Output = Result<Finished<A>, Panicked>> + Send>>;
type Hook<A> = Pin<Box<dyn Future<Output = Result<Result<A, String>, Panicked>> + Send>>;

enum TaskBody<A: SimActor> {
    Handler {
        /// None for a timer's firing.
        message: Option<u64>,
        firing: Option<Firing>,
        future: Handler<A>,
    },
    Hook {
        future: Hook<A>,
    },
}

/// A live future.
struct Task<A: SimActor> {
    actor: String,
    activation: Activation,
    slot: Arc<Slot>,
    body: TaskBody<A>,
    /// Polling it may do something: it has not started, or what it waits on has completed.
    runnable: bool,
    /// The handler holds its thread, so it can be neither polled nor cancelled.
    blocked: bool,
    cancelled: bool,
    polls: u64,
}
impl<A: SimActor> std::fmt::Debug for Task<A> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Task")
            .field("actor", &self.actor)
            .field("runnable", &self.runnable)
            .field("blocked", &self.blocked)
            .field("cancelled", &self.cancelled)
            .finish_non_exhaustive()
    }
}

/// The kinds of disk work, for a schedule that wants to act while one is out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobKind {
    Install,
    Commit,
    Rollback,
    Capture,
    Checkpoint,
    Compact,
    Library,
}

/// Disk work not yet finished.
#[derive(Debug)]
enum Job {
    Install {
        activation: Activation,
        plan: Option<Plan>,
        objects: Vec<Vec<u8>>,
    },
    Reuse {
        activation: Activation,
    },
    Commit {
        activation: Activation,
        message: Option<u64>,
        slot: Arc<Slot>,
        current: Option<Option<String>>,
    },
    Rollback {
        activation: Activation,
        message: Option<u64>,
        slot: Arc<Slot>,
    },
    /// A run with no author code.
    Library {
        activation: Activation,
        run: LibraryRun,
        slot: Option<Arc<Slot>>,
    },
    /// Three parts, so a schedule can commit between them: release, acquire, pass.
    Capture {
        activation: Activation,
        txid: u64,
        snapshot: bool,
        slot: Option<Arc<Slot>>,
        part: u8,
    },
    Checkpoint {
        activation: Activation,
    },
    Compact {
        activation: Activation,
        slot: Option<Arc<Slot>>,
    },
}

impl Job {
    const fn kind(&self) -> JobKind {
        match self {
            Self::Install { .. } | Self::Reuse { .. } => JobKind::Install,
            Self::Commit { .. } => JobKind::Commit,
            Self::Rollback { .. } => JobKind::Rollback,
            Self::Capture { .. } => JobKind::Capture,
            Self::Checkpoint { .. } => JobKind::Checkpoint,
            Self::Compact { .. } => JobKind::Compact,
            Self::Library { .. } => JobKind::Library,
        }
    }
}

/// What a finished handler leaves until its commit or rollback.
#[derive(Debug)]
struct Finishing {
    actor: String,
    activation: Activation,
    message: Option<u64>,
    slot: Arc<Slot>,
}

/// One node's executor state. It dies with the node.
#[derive(Debug)]
pub(super) struct Exec<A: SimActor> {
    tasks: BTreeMap<u64, Task<A>>,
    jobs: BTreeMap<u64, Job>,
    /// Results waiting to reach the engine, in order for each piece of work.
    reports: BTreeMap<u64, VecDeque<Done>>,
    instances: BTreeMap<String, A>,
    /// An instance waiting for its commit or its `Built` to reach the engine.
    parked: BTreeMap<u64, (String, A)>,
    finishing: BTreeMap<u64, Finishing>,
    /// The message behind each ticket, if it has one.
    tickets: BTreeMap<u64, Option<u64>>,
    /// What each handler that returned saw.
    views: BTreeMap<u64, Vec<u64>>,
    /// Actors whose load has waited for room.
    waited_for_room: BTreeSet<String>,
    /// Actors with a message of theirs delivered, under this process.
    sent_from: BTreeSet<String>,
    /// How many times each actor's load has failed here.
    failed_loads: BTreeMap<String, u64>,
    /// With a router, the message each of Execution's names stands for here.
    pub(super) names: BTreeMap<u64, u64>,
    /// The entries each ticket retires when it passes its check.
    retiring: BTreeMap<u64, Vec<String>>,
    /// The entry each run took a name for.
    taken: BTreeMap<u64, String>,
    /// The setting each firing began with. Its handler may set the name again.
    firing_settings: BTreeMap<u64, (u64, u32)>,
    /// The runs that sent each message of an actor the audit cannot read, `None` being a timer's. A
    /// message can run twice, when its frame arrives twice, and then each run sends its own copy.
    sent_by: BTreeMap<u64, Vec<Option<u64>>>,
    /// Timer runs that found nothing due, whose commit changes nothing.
    nothing_due: BTreeSet<u64>,
    /// Library runs out, for what they did at their commit.
    library: BTreeMap<u64, LibraryRun>,
    /// This process's ownership said `Stopped`, so no run starts here again (t-v2-at-cap-start-after-stop) and no
    /// storage request leaves (t-v2-storage-sends-after-stopped). Set where every node's ownership effects arrive.
    pub(super) stopped: bool,
}
impl<A: SimActor> Default for Exec<A> {
    fn default() -> Self {
        Self {
            tasks: BTreeMap::new(),
            jobs: BTreeMap::new(),
            reports: BTreeMap::new(),
            instances: BTreeMap::new(),
            parked: BTreeMap::new(),
            finishing: BTreeMap::new(),
            tickets: BTreeMap::new(),
            views: BTreeMap::new(),
            waited_for_room: BTreeSet::new(),
            sent_from: BTreeSet::new(),
            failed_loads: BTreeMap::new(),
            retiring: BTreeMap::new(),
            taken: BTreeMap::new(),
            firing_settings: BTreeMap::new(),
            sent_by: BTreeMap::new(),
            nothing_due: BTreeSet::new(),
            library: BTreeMap::new(),
            names: BTreeMap::new(),
            stopped: false,
        }
    }
}
impl<A: SimActor> Exec<A> {
    fn report(&mut self, work: u64, done: Done) {
        self.reports.entry(work).or_default().push_back(done);
    }
    pub(super) fn holds_nothing_for(&self, actor: &str) -> bool {
        !self.instances.contains_key(actor)
            // A cancelled future on a blocked thread can only end when its thread returns.
            && !self.tasks.values().any(|t| t.actor == actor && !t.cancelled)
            && !self.parked.values().any(|(a, _)| a == actor)
    }
    /// The disk work not yet finished.
    pub(super) fn job_ids(&self) -> impl Iterator<Item = u64> + '_ {
        self.jobs.keys().copied()
    }
    /// The message behind a ticket, or none for a run with no caller.
    /// Some run here has taken an entry and not committed.
    pub(super) fn any_taken(&self) -> Option<&str> {
        self.taken.values().next_back().map(String::as_str)
    }
    /// The entry this run took, while it has not committed.
    pub(super) fn taken_by(&self, work: u64) -> Option<&str> {
        self.taken.get(&work).map(String::as_str)
    }
    /// This timer run found nothing due.
    pub(super) fn found_nothing(&self, work: u64) -> bool {
        self.nothing_due.contains(&work)
    }
    /// This future is a timer's firing.
    pub(super) fn is_firing(&self, work: u64) -> bool {
        matches!(
            self.tasks.get(&work).map(|t| &t.body),
            Some(TaskBody::Handler {
                firing: Some(_),
                ..
            })
        )
    }
    /// A run here took this name, and its commit has not landed.
    pub(super) fn taken_uncommitted(&self, key: &str) -> bool {
        self.taken.values().any(|k| k == key)
    }
    fn message_of(&self, ticket: u64) -> Result<Option<u64>, String> {
        match self.tickets.get(&ticket) {
            Some(message) => Ok(*message),
            None => Err(format!("ticket {ticket} was never held")),
        }
    }
}

/// What an executor step found. Each is a test's handle on one piece of outstanding work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outstanding {
    pub tasks: Vec<u64>,
    pub jobs: Vec<u64>,
    pub reports: Vec<u64>,
}

impl<A: SimActor> Cluster<A> {
    // ---- What a schedule can look at ----

    /// The work a node's executor has not finished.
    #[must_use]
    pub fn outstanding(&self, node: u64) -> Outstanding {
        let Some(h) = self.nodes.get(&node) else {
            return Outstanding {
                tasks: vec![],
                jobs: vec![],
                reports: vec![],
            };
        };
        Outstanding {
            tasks: h.exec.tasks.keys().copied().collect(),
            jobs: h.exec.jobs.keys().copied().collect(),
            reports: h.exec.reports.keys().copied().collect(),
        }
    }
    /// The engine on this node, if it runs one.
    #[must_use]
    pub fn engine(&self, node: u64) -> Option<&Engine> {
        self.nodes.get(&node)?.node.engine()
    }
    #[must_use]
    pub fn router(&self, node: u64) -> Option<&temperd_messaging::router::Router> {
        self.nodes.get(&node)?.node.router()
    }
    /// The handler or hook future for a piece of work belongs to this message.
    #[must_use]
    pub fn task_message(&self, node: u64, work: u64) -> Option<u64> {
        match &self.nodes.get(&node)?.exec.tasks.get(&work)?.body {
            TaskBody::Handler { message, .. } => *message,
            TaskBody::Hook { .. } => None,
        }
    }
    /// What kind of disk work this is.
    #[must_use]
    pub fn job_kind(&self, node: u64, work: u64) -> Option<JobKind> {
        Some(self.nodes.get(&node)?.exec.jobs.get(&work)?.kind())
    }
    /// This handler holds its thread.
    #[must_use]
    pub fn task_blocked(&self, node: u64, work: u64) -> bool {
        self.nodes
            .get(&node)
            .and_then(|h| h.exec.tasks.get(&work))
            .is_some_and(|t| t.blocked)
    }
    /// How many times this future has been polled.
    #[must_use]
    pub fn task_polls(&self, node: u64, work: u64) -> u64 {
        self.nodes
            .get(&node)
            .and_then(|h| h.exec.tasks.get(&work))
            .map_or(0, |t| t.polls)
    }
    /// Every executor step enabled on `node`.
    #[must_use]
    pub fn executor_steps(&self, node: u64) -> Vec<Step> {
        let Some(h) = self.nodes.get(&node).filter(|h| !h.paused) else {
            return vec![];
        };
        let mut steps = vec![];
        for (&work, task) in &h.exec.tasks {
            if task.blocked {
                steps.push(Step::Unblock(node, work));
            } else if task.runnable || task.cancelled {
                steps.push(Step::Poll(node, work));
            } else {
                steps.push(Step::Wake(node, work));
            }
        }
        steps.extend(h.exec.jobs.keys().map(|&work| Step::Work(node, work)));
        steps.extend(h.exec.reports.keys().map(|&work| Step::Report(node, work)));
        steps
    }

    // ---- Steps ----

    pub(super) fn receive(
        &mut self,
        node: u64,
        actor: String,
        id: u64,
        program: &[Op],
        limit_ms: Option<u64>,
    ) -> Result<(), String> {
        let at = self.trace.len();
        self.audit
            .invoke(node, actor.clone(), id, writes(program), at)?;
        // A message a handler sent reaches its target.
        if let Some(i) = self.outbox.iter().position(|(_, m)| m.id == id) {
            let (from, _) = self.outbox.remove(i);
            self.sender_of.insert(id, from);
        }
        self.observe_arrival(node, &actor, id);
        for op in program {
            if let Op::Send { id: out, .. } = op {
                self.audit.sends(*out, id);
            }
        }
        self.audit.timers.note_program(id, program);
        self.journal_receive(id, program);
        self.engine_step(
            node,
            EngineInput::Receive(Message {
                id,
                actor,
                body: A::program_body(id, program),
                limit_ms,
                may_wait_for_room: true,
                known_owner: None,
            }),
        )
    }
    pub(super) fn engine_step(&mut self, node: u64, input: EngineInput) -> Result<(), String> {
        let h = self.nodes.get_mut(&node).ok_or("node not booted")?;
        if h.paused {
            return Err("node paused".into());
        }
        let now = h.now();
        match &mut h.node {
            super::Runner::Engine(engine) => {
                let out = engine.step(now, input);
                self.process_engine(node, out)
            }
            super::Runner::Router(router) => {
                if matches!(input, EngineInput::Receive(_)) {
                    return Err("on this node a message goes through the router".into());
                }
                let out = router.step(now, temperd_messaging::router::Input::Engine(input));
                self.process_router(node, out)
            }
            super::Runner::Plain(_) => Err("this node runs no engine".into()),
        }
    }
    pub(super) fn wake(&mut self, node: u64, work: u64) -> Result<(), String> {
        let task = self.task_mut(node, work)?;
        if task.runnable {
            return Err("this future waits on nothing".into());
        }
        task.runnable = true;
        Ok(())
    }
    pub(super) fn set_blocked(
        &mut self,
        node: u64,
        work: u64,
        blocked: bool,
    ) -> Result<(), String> {
        let task = self.task_mut(node, work)?;
        if task.blocked == blocked {
            return Err("the handler is already that way".into());
        }
        task.blocked = blocked;
        if blocked {
            self.coverage.insert("a handler blocked its thread");
        }
        Ok(())
    }
    fn task_mut(&mut self, node: u64, work: u64) -> Result<&mut Task<A>, String> {
        let h = self.nodes.get_mut(&node).ok_or("node not booted")?;
        if h.paused {
            return Err("node paused".into());
        }
        h.exec
            .tasks
            .get_mut(&work)
            .ok_or_else(|| "no such future".into())
    }
    /// Poll a future once. A cancelled future is dropped instead, as an abort does at an await.
    pub(super) fn poll(&mut self, node: u64, work: u64) -> Result<(), String> {
        let h = self.nodes.get_mut(&node).ok_or("node not booted")?;
        if h.paused {
            return Err("node paused".into());
        }
        let task = h.exec.tasks.get_mut(&work).ok_or("no such future")?;
        if task.blocked {
            return Err("this handler holds its thread".into());
        }
        if task.cancelled {
            let Some(task) = h.exec.tasks.remove(&work) else {
                return Ok(());
            };
            drop_cancelled(&mut h.exec, work, task);
            self.coverage.insert("a cancel landed at an await");
            return Ok(());
        }
        if !task.runnable {
            return Err("this future waits on an outside call".into());
        }
        let mut cx = Context::from_waker(Waker::noop());
        task.runnable = false;
        task.polls += 1;
        // A handler that reads the clock or draws reads its own node's, and draws on from this life's last draw.
        let finished = scope(h.sources.clone(), || match &mut task.body {
            TaskBody::Handler { future, .. } => match future.as_mut().poll(&mut cx) {
                Poll::Pending => None,
                Poll::Ready(output) => Some(PollOutput::Handler(output)),
            },
            TaskBody::Hook { future } => match future.as_mut().poll(&mut cx) {
                Poll::Pending => None,
                Poll::Ready(output) => Some(PollOutput::Hook(output)),
            },
        });
        let Some(finished) = finished else {
            return Ok(());
        };
        let Some(task) = h.exec.tasks.remove(&work) else {
            return Ok(());
        };
        // A handler's panic is caught at its poll and stays in that handler (`run::CatchPanic`); the run keeps it.
        let panicked = match &finished {
            PollOutput::Handler(Err(Panicked(said))) | PollOutput::Hook(Err(Panicked(said))) => {
                Some(said.clone())
            }
            PollOutput::Handler(Ok(_)) | PollOutput::Hook(Ok(_)) => None,
        };
        if let Some(said) = panicked {
            self.panics.push(crate::HandlerPanic {
                node,
                actor: task.actor.clone(),
                said,
            });
        }
        match finished {
            PollOutput::Handler(output) => {
                let violation = finish_handler(&mut h.exec, work, task, output);
                if let Some(violation) = violation {
                    self.audit.violation(violation)?;
                }
            }
            PollOutput::Hook(output) => {
                let violation = finish_hook(&mut h.exec, work, task, output);
                if let Some(violation) = violation {
                    self.audit.violation(violation)?;
                }
            }
        }
        Ok(())
    }
    // ---- What a journal looks at ----

    /// The actor this future is for.
    #[must_use]
    pub fn task_actor(&self, node: u64, work: u64) -> Option<String> {
        self.task_actor_name(node, work)
    }
    /// The actor a live future belongs to, by upstream's name for it.
    #[must_use]
    pub fn task_actor_name(&self, node: u64, work: u64) -> Option<String> {
        Some(self.nodes.get(&node)?.exec.tasks.get(&work)?.actor.clone())
    }
    /// It runs or is about to, with neither its thread held nor an outside call to wait on.
    pub(super) fn task_runnable(&self, node: u64, work: u64) -> bool {
        self.nodes
            .get(&node)
            .and_then(|h| h.exec.tasks.get(&work))
            .is_some_and(|t| t.runnable && !t.blocked && !t.cancelled)
    }
    pub(super) fn task_cancelled(&self, node: u64, work: u64) -> bool {
        self.nodes
            .get(&node)
            .and_then(|h| h.exec.tasks.get(&work))
            .is_some_and(|t| t.cancelled)
    }
    pub(super) fn work_actor(&self, node: u64, work: u64) -> Option<String> {
        Some(self.engine(node)?.execution().work_owner(work)?.to_owned())
    }
    /// Work that a disk error can end.
    #[must_use]
    pub fn disk_jobs(&self, node: u64) -> Vec<u64> {
        self.nodes.get(&node).map_or_else(Vec::new, |h| {
            h.exec
                .jobs
                .iter()
                .filter(|(_, job)| matches!(job, Job::Capture { .. } | Job::Checkpoint { .. }))
                .map(|(&work, _)| work)
                .collect()
        })
    }
    pub(super) fn capture_part(&self, node: u64, work: u64) -> Option<(u8, &Activation)> {
        match self.nodes.get(&node)?.exec.jobs.get(&work)? {
            Job::Capture {
                part, activation, ..
            } => Some((*part, activation)),
            _ => None,
        }
    }
    pub(super) fn commit_message(&self, node: u64, work: u64) -> Option<u64> {
        match self.nodes.get(&node)?.exec.jobs.get(&work)? {
            Job::Commit { message, .. } => *message,
            _ => None,
        }
    }
    /// This message's handler was given writes.
    pub(super) fn program_writes(&self, message: u64) -> bool {
        self.audit.call(message).is_some_and(|c| c.write)
    }
    pub(super) fn next_report(&self, node: u64, work: u64) -> Option<&Done> {
        self.nodes.get(&node)?.exec.reports.get(&work)?.front()
    }
    pub(super) fn ticket_message(&self, node: u64, ticket: u64) -> Result<Option<u64>, String> {
        self.nodes
            .get(&node)
            .ok_or("node not booted")?
            .exec
            .message_of(ticket)
    }
    pub(super) fn view_of_message(&self, node: u64, message: u64) -> Option<Vec<u64>> {
        self.nodes.get(&node)?.exec.views.get(&message).cloned()
    }

    /// A model decides that this hook fails, with no saved state to make it do so.
    pub(super) fn fail_hook(&mut self, node: u64, work: u64) -> Result<(), String> {
        let h = self.nodes.get_mut(&node).ok_or("node not booted")?;
        let task = h.exec.tasks.remove(&work).ok_or("no such future")?;
        if !matches!(task.body, TaskBody::Hook { .. }) {
            return Err("this future is no hook".into());
        }
        h.exec.report(
            work,
            Done::BuildFailed {
                work,
                activation: task.activation,
                error: "the model failed this hook".into(),
            },
        );
        Ok(())
    }
    /// A capture or a checkpoint gets an error from the disk.
    pub(super) fn fail_disk(&mut self, node: u64, work: u64) -> Result<(), String> {
        let h = self.nodes.get_mut(&node).ok_or("node not booted")?;
        if h.paused {
            return Err("node paused".into());
        }
        let reason = temperd_execution::Failure::from("the disk failed");
        let done = match h.exec.jobs.remove(&work) {
            Some(Job::Capture { activation, .. }) => Done::CaptureFailed {
                work,
                activation,
                reason,
            },
            Some(Job::Checkpoint { activation }) => Done::CheckpointFailed {
                work,
                activation,
                reason,
            },
            Some(job) => {
                h.exec.jobs.insert(work, job);
                return Err("only a capture or a checkpoint fails this way".into());
            }
            None => return Err("no such work".into()),
        };
        self.coverage
            .insert("a disk error failed a capture or a checkpoint");
        self.harmed(node, super::Harm::DiskError);
        self.finish_job(node, work, done)
    }
    /// Run a commit, and keep the most writes one has taken.
    fn counting_writes<T>(
        disk: Option<&temperd_simdisk::SimDisk>,
        largest: &mut u64,
        commit: impl FnOnce() -> T,
    ) -> T {
        let before = disk.map_or(0, temperd_simdisk::SimDisk::writes);
        let done = commit();
        let taken = disk.map_or(0, temperd_simdisk::SimDisk::writes) - before;
        *largest = (*largest).max(taken);
        done
    }
    /// One piece of disk work, or one part of a capture.
    pub(super) fn run_job(&mut self, node: u64, work: u64) -> Result<(), String> {
        let h = self.nodes.get_mut(&node).ok_or("node not booted")?;
        if h.paused {
            return Err("node paused".into());
        }
        let now = h.now();
        let job = h.exec.jobs.remove(&work).ok_or("no such work")?;
        if let Job::Commit { activation, .. } = &job
            && h.exec.jobs.values().any(|other| {
                matches!(other, Job::Capture { activation: a, part: 1.., .. } if a.actor == activation.actor)
            })
        {
            self.coverage.insert("a commit landed between the capturer's parts");
        }
        if let Job::Rollback { activation, .. } = &job {
            let status = h.node.status(&activation.actor);
            if status.durable_seq < status.committed_seq {
                self.coverage.insert("an error waited behind an upload");
            }
        }
        let stamp = h.now().wall_ms;
        let done = match job {
            Job::Install {
                activation,
                plan,
                objects,
            } => match h.local.install(&activation, plan.as_ref(), &objects, stamp) {
                Ok(file) => Done::Installed {
                    work,
                    activation,
                    reused: false,
                    plan,
                    file,
                },
                Err(reason) => Done::InstallFailed {
                    work,
                    activation,
                    reason,
                },
            },
            Job::Reuse { activation } => match h.local.reuse(&activation, stamp) {
                Ok(file) => Done::Installed {
                    work,
                    activation,
                    reused: true,
                    plan: None,
                    file,
                },
                Err(reason) => Done::InstallFailed {
                    work,
                    activation,
                    reason,
                },
            },
            Job::Commit {
                activation,
                message,
                slot,
                current,
            } => match Self::counting_writes(
                self.disks.get(&node),
                &mut self.largest_commit_writes,
                || run::save(&slot, current.as_ref()),
            ) {
                Ok(saved) => {
                    match message {
                        Some(message) => {
                            let view = h.exec.views.get(&message).cloned().unwrap_or_default();
                            self.audit.handled(&activation, message, view, saved.seq)?;
                        }
                        None => self.audit.commit_with_no_call(&activation, saved.seq),
                    }
                    if self.audit.opaque && !slot.is_closed() {
                        // An observer's read, which marks nothing, so what the owner finds is its own reads' alone.
                        let rows = slot.observe(|txn| txn.list(b""))?;
                        let rows = replay::hash_rows(rows.iter());
                        self.audit.owner_rows(&activation, saved.seq, rows);
                    }
                    if slot.is_closed() {
                        self.coverage.insert("a commit landed after a fence");
                    }
                    Done::Committed {
                        work,
                        seq: saved.seq,
                        log_frames: self.next_commit_frames.take().unwrap_or(saved.log_frames),
                    }
                }
                Err(error) => Done::CommitFailed { work, error },
            },
            Job::Rollback {
                activation,
                message,
                slot,
            } => match slot
                .rollback()
                .and_then(|seq| Ok((seq, slot.at_its_cap()?)))
            {
                Ok((seq, at_its_cap)) => {
                    if let Some(message) = message {
                        self.audit.held_error(&activation, message)?;
                    }
                    Done::RolledBack {
                        work,
                        seq,
                        at_its_cap,
                    }
                }
                Err(error) => Done::RollbackFailed {
                    work,
                    error: error.into(),
                },
            },
            Job::Capture {
                activation,
                txid,
                snapshot,
                slot,
                part,
            } => {
                let Some(held) = slot else {
                    return self.finish_job(
                        node,
                        work,
                        Done::CaptureFailed {
                            work,
                            activation,
                            reason: "no database".into(),
                        },
                    );
                };
                let result = match part {
                    0 => held.release().map(|()| None),
                    1 => held.acquire().map(|()| None),
                    _ => held.pass(txid, snapshot, stamp).map(Some),
                };
                match (part, result) {
                    (0 | 1, Ok(_)) => {
                        h.exec.jobs.insert(
                            work,
                            Job::Capture {
                                activation,
                                txid,
                                snapshot,
                                slot: Some(held),
                                part: part + 1,
                            },
                        );
                        return Ok(());
                    }
                    (_, Ok(Some(Some(file)))) => {
                        let ahead = h.exec.reports.iter().any(|(reporter, queue)| {
                            matches!(queue.front(), Some(Done::Committed { .. }))
                                && h.exec
                                    .finishing
                                    .get(reporter)
                                    .is_some_and(|f| f.actor == activation.actor)
                        });
                        if ahead {
                            self.coverage
                                .insert("a file was built before its commit reported");
                        }
                        Done::CaptureBuilt {
                            work,
                            activation,
                            file,
                        }
                    }
                    (_, Ok(_)) => Done::NoFile { work, activation },
                    (_, Err(reason)) => Done::CaptureFailed {
                        work,
                        activation,
                        reason,
                    },
                }
            }
            Job::Checkpoint { activation } => match h.local.checkpoint(now, &activation.actor) {
                Ok(ran) => {
                    if ran {
                        self.coverage.insert("checkpoint ran");
                    }
                    Done::Checkpointed {
                        work,
                        activation,
                        ran,
                    }
                }
                Err(reason) => Done::CheckpointFailed {
                    work,
                    activation,
                    reason,
                },
            },
            Job::Library {
                activation,
                run: library,
                slot,
            } => {
                let outcome = slot
                    .as_ref()
                    .ok_or_else(|| "no database".to_owned())
                    .and_then(|s| run::library(s, &library, now));
                if let Some(slot) = slot {
                    h.exec.finishing.insert(
                        work,
                        Finishing {
                            actor: activation.actor.clone(),
                            activation,
                            message: None,
                            slot,
                        },
                    );
                }
                let (result, change) = match outcome {
                    Ok((result, change)) => (result, Some(change)),
                    Err(error) => (RunResult::Err(error), None),
                };
                h.exec.report(
                    work,
                    Done::Returned {
                        work,
                        result,
                        sends: vec![],
                        notes: vec![],
                        timers: TimerReport {
                            change,
                            firing: None,
                        },
                    },
                );
                Done::Ended { work }
            }
            Job::Compact { activation, slot } => {
                match slot
                    .ok_or_else(|| "no database".into())
                    .and_then(|s| s.compact())
                {
                    Ok(ok) => {
                        self.coverage.insert(if ok {
                            "a compaction cleared the log"
                        } else {
                            "a compaction could not clear the log"
                        });
                        Done::Compacted {
                            work,
                            activation,
                            ok,
                        }
                    }
                    Err(reason) => Done::CompactFailed {
                        work,
                        activation,
                        reason,
                    },
                }
            }
        };
        self.finish_job(node, work, done)
    }
    fn finish_job(&mut self, node: u64, work: u64, done: Done) -> Result<(), String> {
        let h = self.nodes.get_mut(&node).ok_or("node not booted")?;
        h.exec.report(work, done);
        Ok(())
    }
    /// The next result of this piece of work reaches the engine.
    pub(super) fn report(&mut self, node: u64, work: u64) -> Result<(), String> {
        let h = self.nodes.get_mut(&node).ok_or("node not booted")?;
        if h.paused {
            return Err("node paused".into());
        }
        let queue = h.exec.reports.get_mut(&work).ok_or("no result to report")?;
        let done = queue.pop_front().ok_or("no result to report")?;
        if queue.is_empty() {
            h.exec.reports.remove(&work);
        }
        // What a journal says about this result, read before anything forgets it.
        let of_run = h.exec.finishing.get(&work).map(|f| f.message);
        let library = h.exec.library.get(&work).cloned();
        if matches!(
            &done,
            Done::Returned {
                result: RunResult::NothingDue,
                ..
            }
        ) {
            h.exec.nothing_due.insert(work);
        }
        let nothing = h.exec.found_nothing(work);
        match &done {
            Done::Returned { result, .. } => match result {
                RunResult::Err(_) => {
                    self.coverage.insert("a handler returned an error");
                }
                RunResult::Panicked(_) => {
                    self.coverage.insert("a handler panicked");
                }
                RunResult::Ok(_) | RunResult::Cancelled | RunResult::NothingDue => {}
            },
            Done::BuildFailed { activation, .. } => {
                let stage = h
                    .node
                    .engine()
                    .and_then(|e| e.execution().view(&activation.actor))
                    .filter(|v| v.activation.as_ref() == Some(activation))
                    .map(|v| v.stage);
                match stage {
                    Some(Stage::Rebuilding) => {
                        self.coverage.insert("a rebuild failed");
                    }
                    Some(Stage::Building) => {
                        self.coverage.insert("a first load's hook failed");
                        if self.audit.timers.holds_rows(&activation.actor) {
                            self.coverage.insert("a poison actor held a timer");
                        }
                        let tries = h
                            .exec
                            .failed_loads
                            .entry(activation.actor.clone())
                            .or_default();
                        *tries += 1;
                        if *tries > 1 {
                            self.coverage
                                .insert("an actor failed to load more than once");
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        if let Done::Returned {
            work,
            result: RunResult::NothingDue,
            ..
        } = &done
        {
            h.exec.library.remove(work);
        }
        if let Done::Committed { work, .. } = &done {
            // Its name is saved now, so only a passed ticket may delete that entry.
            h.exec.taken.remove(work);
            match h.exec.library.remove(work) {
                Some(LibraryRun::Cleanup { .. }) => {
                    self.coverage
                        .insert("a cleanup ended in a read-only ticket");
                }
                Some(LibraryRun::Reconcile) => {
                    self.coverage.insert("a reconcile moved an entry");
                }
                _ => {}
            }
        }
        // A run its core no longer has open says nothing of turns.
        let turn_ended = match &done {
            Done::Committed { seq, .. } => Some((*seq, false)),
            Done::RolledBack {
                seq, at_its_cap, ..
            } => Some((*seq, *at_its_cap)),
            _ => None,
        }
        .zip(h.exec.finishing.get(&work))
        .filter(|(_, f)| {
            let core = h.node.engine().map(Engine::execution);
            let view = core.and_then(|core| core.view(&f.activation.actor));
            view.is_some_and(|v| v.run_open && v.activation.as_ref() == Some(&f.activation))
        })
        .map(|(ended, f)| (ended, f.activation.clone(), f.message.is_some()));
        match &done {
            // The next handler may start in this very step, so it needs its instance back.
            Done::Committed { .. } | Done::Built { .. } => {
                if let Some((actor, instance)) = h.exec.parked.remove(&work) {
                    h.exec.instances.insert(actor, instance);
                }
                h.exec.finishing.remove(&work);
            }
            Done::CommitFailed { .. } => {
                h.exec.parked.remove(&work);
            }
            Done::RolledBack { .. } | Done::RollbackFailed { .. } => {
                h.exec.finishing.remove(&work);
            }
            _ => {}
        }
        let failed_firing = match &done {
            Done::Returned {
                result: RunResult::Err(_) | RunResult::Panicked(_) | RunResult::Cancelled,
                timers,
                ..
            } => timers.firing.clone().and_then(|firing| {
                let f = h.exec.finishing.get(&work)?;
                let setting = h.exec.firing_settings.get(&work).copied();
                Some((f.activation.clone(), firing.name, setting, h.now().wall_ms))
            }),
            _ => None,
        };
        if let Some(((seq, at_its_cap), activation, message)) = turn_ended {
            self.cap_turn_ended(&activation, message, seq, at_its_cap);
        }
        // What a journal says about this result.
        let opened = matches!(
            &done,
            Done::Returned {
                result: RunResult::Ok(_),
                ..
            }
        );
        let firing = match &done {
            Done::Returned { timers, .. } => timers.firing.as_ref().map(|f| f.name.clone()),
            _ => None,
        };
        let restored = match &done {
            Done::Installed { activation, .. } => Some(activation.actor.clone()),
            _ => None,
        };
        if matches!(&done, Done::CaptureBuilt { activation, .. } if self.current_activation(node, activation))
        {
            self.journal_capture(node);
        }
        if matches!(&done, Done::Committed { .. }) {
            let retry = match &library {
                Some(LibraryRun::Retry(firing)) => Some(firing.name.as_str()),
                _ => None,
            };
            let cleanup = match &library {
                Some(LibraryRun::Cleanup { entry }) => Some(entry.as_str()),
                _ => None,
            };
            self.journal_committed(node, of_run.flatten(), retry, nothing, cleanup);
        }
        if matches!(&done, Done::RolledBack { .. }) {
            self.journal_rolled_back(node, work, of_run.flatten());
        }
        let result = self.engine_step(node, EngineInput::Done(done));
        if opened {
            let program = of_run.flatten().and_then(|id| self.journal_program_of(id));
            let reconcile = matches!(library, Some(LibraryRun::Reconcile));
            self.journal_change_opened(node, work, program, firing.as_deref(), reconcile);
        }
        if let Some(actor) = restored {
            self.cap_restored(node, &actor);
            self.journal_restored(node, &actor)?;
        }
        if let Some((activation, name, setting, now_ms)) = failed_firing
            && self.current_activation(node, &activation)
        {
            self.timer_failed(&activation, &name, setting, now_ms);
        }
        result
    }
    fn current_activation(&self, node: u64, activation: &Activation) -> bool {
        self.nodes
            .get(&node)
            .and_then(|h| h.node.activation(&activation.actor))
            == Some(activation)
    }

    // ---- What the engine asks for ----

    pub(super) fn process_engine(&mut self, node: u64, outputs: Vec<Output>) -> Result<(), String> {
        let mut gone = vec![];
        self.engine_outputs(node, outputs, &mut gone)?;
        self.check_limits(node, &gone)
    }
    /// What the engine said, without the checks that hold only once all of one step is carried out.
    pub(super) fn engine_outputs(
        &mut self,
        node: u64,
        outputs: Vec<Output>,
        gone: &mut Vec<String>,
    ) -> Result<(), String> {
        if let Some(log) = &mut self.engine_log {
            log.extend(outputs.iter().map(|o| (node, o.clone())));
        }
        for output in outputs {
            match output {
                Output::Send(id, op) => {
                    self.timers_sent(node, id, &op)?;
                    self.process(node, vec![NodeOutput::Send(id, op)])?;
                    self.journal_sent(node, id);
                }
                Output::Work(work) => {
                    let h = self.nodes.get(&node).ok_or("node not booted")?;
                    if h.exec.stopped
                        && matches!(
                            work,
                            Work::Start { .. }
                                | Work::StartTimer { .. }
                                | Work::StartLibrary { .. }
                        )
                    {
                        return Err(format!("node {node} started a run after it stopped"));
                    }
                    self.carry_out(node, work)?;
                }
                Output::Reply { message, outcome } => {
                    let h = self.nodes.get(&node).ok_or("node not booted")?;
                    if matches!(outcome, Outcome::Unknown(_))
                        && h.exec.tickets.values().any(|m| *m == Some(message))
                    {
                        self.coverage.insert("a fence failed a held reply");
                    }
                    let process = h.node.process();
                    self.audit.outcome(process, message, &outcome)?;
                }
                Output::Deliver { from, message } => {
                    let h = self.nodes.get_mut(&node).ok_or("node not booted")?;
                    h.exec.sent_from.insert(from.clone());
                    self.delivered(node, &from, message)?;
                }
                Output::Refuse { message, reason } => {
                    let actor = self.audit.call(message).map(|c| c.actor.clone());
                    let h = self.nodes.get_mut(&node).ok_or("node not booted")?;
                    let waited = actor.is_some_and(|a| h.exec.waited_for_room.remove(&a));
                    if reason == RefuseReason::AtCapacity && !waited {
                        self.coverage
                            .insert("a message refused past the waiter limit");
                    }
                    self.refused(message, &reason)?;
                }
                // Observers read this in the ownership effect.
                Output::GaveUp { .. } | Output::StartEnded { .. } => {}
                Output::Owner(effect) => {
                    let h = self.nodes.get(&node).ok_or("node not booted")?;
                    let effect = match effect {
                        Effect::Release {
                            activation,
                            replies,
                            check,
                        } => {
                            for (i, ticket) in replies.iter().enumerate() {
                                if i > 0 {
                                    self.coverage.insert("a check released several tickets");
                                }
                                self.audit.ticket_left(&activation, *ticket)?;
                            }
                            let messages = replies
                                .iter()
                                .map(|t| h.exec.message_of(*t))
                                .collect::<Result<Vec<Option<u64>>, String>>()?
                                .into_iter()
                                .flatten()
                                .collect();
                            let retired: Vec<String> = replies
                                .iter()
                                .flat_map(|t| h.exec.retiring.get(t).into_iter().flatten().cloned())
                                .collect();
                            self.audit.timers.tickets_retire(retired);
                            Effect::Release {
                                activation,
                                replies: messages,
                                check,
                            }
                        }
                        other => other,
                    };
                    let process = h.node.process();
                    self.cap_owner(process, &effect);
                    if let Effect::Evicted(a) | Effect::HandedOff(a) = &effect {
                        gone.push(a.actor.clone());
                    }
                    if let Effect::Unload { actor, reason } = &effect
                        && reason.contains("ownership check")
                    {
                        let actor = actor.clone();
                        self.timers_fenced(&actor);
                    }
                    let h = self.nodes.get(&node).ok_or("node not booted")?;
                    let sender_lost = match &effect {
                        Effect::Unload { actor, .. } => h.exec.sent_from.contains(actor),
                        Effect::Stopped(_) => !h.exec.sent_from.is_empty(),
                        _ => false,
                    };
                    if sender_lost {
                        self.coverage
                            .insert("a sender lost its actor after a send left");
                    }
                    self.owner_effect(node, effect)?;
                }
                Output::Notice(notice) => {
                    let notice = match notice {
                        Notice::Bound {
                            activation,
                            reply,
                            txid,
                        } => {
                            let h = self.nodes.get(&node).ok_or("node not booted")?;
                            // A run with no caller has nothing for the audit to bind.
                            let Some(reply) = h.exec.message_of(reply)? else {
                                continue;
                            };
                            Notice::Bound {
                                activation,
                                reply,
                                txid,
                            }
                        }
                        other => other,
                    };
                    self.storage_notice(node, notice)?;
                }
                Output::Held {
                    ticket,
                    message,
                    retire,
                    ..
                } => {
                    let h = self.nodes.get_mut(&node).ok_or("node not booted")?;
                    h.exec.tickets.insert(ticket, message);
                    h.exec.retiring.insert(ticket, retire);
                }
                Output::Wake { actor, entry } => {
                    self.wakes.push((actor, entry));
                }
                Output::WakeRefused { .. } => {
                    self.coverage.insert("a wake was refused");
                }
                Output::AtItsCap { .. } => {
                    self.coverage.insert("an actor waited at its size cap");
                }
                Output::WakeMoved {
                    actor, node: to, ..
                } => {
                    self.coverage
                        .insert("a wake was routed to the actor's owner");
                    self.wake_routes.insert(actor, to);
                }
                Output::WakeTaken { .. } => {
                    self.coverage.insert("a wake reached a loaded actor");
                }
                Output::EntryTaken { work, key } => {
                    let h = self.nodes.get_mut(&node).ok_or("node not booted")?;
                    h.exec.taken.insert(work, key);
                }
                // Messaging carries this, and whoever watches a run reads the others.
                Output::PointerWanted { .. }
                | Output::StartHook { .. }
                | Output::Confirmed { .. }
                | Output::Woke { .. } => {}
            }
        }
        Ok(())
    }
    fn refused(&mut self, message: u64, reason: &RefuseReason) -> Result<(), String> {
        let path = match reason {
            RefuseReason::Moved { .. } => "a message refused as moved",
            RefuseReason::Fenced => "a message refused by a fence",
            RefuseReason::MailboxFull => "a message refused by a full mailbox",
            RefuseReason::AtCapacity => "a wait for room ended at capacity",
            RefuseReason::ShuttingDown => "a message refused at shutdown",
            RefuseReason::LoadFailed => "a message refused by a failed hook",
            RefuseReason::Overloaded => "a message refused as overloaded",
            RefuseReason::OutOfFiles => "a message refused for lack of files",
            RefuseReason::WrongRelease => "a message refused for a release that lacks it",
            RefuseReason::CannotRun => "a message refused by a node that cannot run it",
            RefuseReason::AtItsCap => "a message refused at its actor's size cap",
        };
        self.coverage.insert(path);
        if let Some(sent) = self.sends.sent.get_mut(&message) {
            sent.refusals.push(reason.clone());
        }
        self.audit.refused(message)
    }
    fn delivered(&mut self, node: u64, from: &str, message: Outgoing) -> Result<(), String> {
        self.coverage.insert("a send left with its change");
        if A::OPAQUE {
            let h = self.nodes.get_mut(&node).ok_or("node not booted")?;
            let (process, runs) = (h.node.process(), h.exec.sent_by.get_mut(&message.id));
            self.audit
                .delivered_opaque(process, from, message.id, runs)?;
            self.audit.delivered(node, from, message.id)?;
        } else if A::WRITES_PROGRAMS {
            self.audit.delivered(node, from, message.id)?;
        } else if let Some(by) = A::sent_by(message.id, &self.shared) {
            self.audit.sends(message.id, by);
            self.audit.delivered(node, from, message.id)?;
        }
        let routed = self
            .nodes
            .get(&node)
            .is_some_and(|h| h.node.router().is_some());
        if routed {
            let h = self.nodes.get(&node).ok_or("node not booted")?;
            let (process, now_ms) = (h.node.process(), h.now().mono_ms);
            self.sends
                .delivered(message.id, &message.to, process, now_ms);
        } else {
            self.outbox.push((from.to_owned(), message));
        }
        Ok(())
    }
    fn carry_out(&mut self, node: u64, work: Work) -> Result<(), String> {
        let h = self.nodes.get_mut(&node).ok_or("node not booted")?;
        match work {
            Work::Install {
                work,
                activation,
                plan,
                objects,
            } => {
                h.exec.jobs.insert(
                    work,
                    Job::Install {
                        activation,
                        plan,
                        objects,
                    },
                );
            }
            Work::Reuse { work, activation } => {
                h.exec.jobs.insert(work, Job::Reuse { activation });
            }
            Work::Build { work, activation } => {
                let actor = activation.actor.clone();
                match h.local.slot(&actor) {
                    Ok(slot) => {
                        let now_ms = h.now().wall_ms;
                        let shared = h.shared.clone();
                        let future = Box::pin(run::activate::<A>(
                            h.given.clone(),
                            Ctx::hook(
                                actor.clone(),
                                activation.epoch,
                                slot.clone(),
                                now_ms,
                                shared,
                                h.board.clone(),
                            ),
                        ));
                        h.exec.tasks.insert(
                            work,
                            Task {
                                actor,
                                activation,
                                slot,
                                body: TaskBody::Hook { future },
                                runnable: true,
                                blocked: false,
                                cancelled: false,
                                polls: 0,
                            },
                        );
                    }
                    Err(error) => h.exec.report(
                        work,
                        Done::BuildFailed {
                            work,
                            activation,
                            error,
                        },
                    ),
                }
            }
            Work::Start {
                work,
                activation,
                message,
            } => return self.start_handler(node, work, activation, message),
            Work::StartTimer {
                work,
                activation,
                now_ms,
            } => {
                self.audit_cap_choice(node, &activation.actor, Chosen::Timer);
                return self.start_timer(node, work, activation, now_ms);
            }
            Work::StartLibrary {
                work,
                activation,
                run,
                ..
            } => {
                let slot = h.local.slot(&activation.actor).ok();
                let retrying = match &run {
                    LibraryRun::Retry(firing) => Some(firing.name.clone()),
                    _ => None,
                };
                let started = match &run {
                    LibraryRun::Retry(_) => Chosen::Retry,
                    LibraryRun::Reconcile => Chosen::Reconcile,
                    LibraryRun::Cleanup { .. } => Chosen::Cleanup,
                };
                h.exec.library.insert(work, run.clone());
                self.coverage.insert(match &run {
                    LibraryRun::Retry(_) => "a retry run started",
                    LibraryRun::Reconcile => "a reconcile run started",
                    LibraryRun::Cleanup { .. } => "a cleanup run started",
                });
                h.exec.jobs.insert(
                    work,
                    Job::Library {
                        activation: activation.clone(),
                        run,
                        slot,
                    },
                );
                self.audit_cap_choice(node, &activation.actor, started);
                if let Some(name) = retrying {
                    self.retry_started(&activation, &name);
                }
            }
            Work::Cancel { work } => {
                let Some(task) = h.exec.tasks.get_mut(&work) else {
                    return Ok(());
                };
                task.cancelled = true;
                let path = match (
                    &task.body,
                    h.node
                        .engine()
                        .and_then(|e| e.execution().view(&task.actor)),
                ) {
                    (TaskBody::Hook { .. }, Some(v)) if v.stage == Stage::Closing => {
                        "a hook passed its limit"
                    }
                    (TaskBody::Handler { message, .. }, Some(v))
                        if message.is_some()
                            && v.running.map(|r| *h.exec.names.get(&r).unwrap_or(&r))
                                == *message =>
                    {
                        "a handler passed its limit"
                    }
                    _ => "a fence cancelled a live future",
                };
                let blocked = task.blocked;
                self.coverage.insert(path);
                if blocked {
                    self.coverage.insert("a cancel reached a blocked handler");
                }
            }
            Work::Commit {
                work,
                actor,
                current,
            } => {
                let f = h
                    .exec
                    .finishing
                    .get(&work)
                    .ok_or_else(|| format!("nothing to commit for {actor}"))?;
                let job = Job::Commit {
                    activation: f.activation.clone(),
                    message: f.message,
                    slot: f.slot.clone(),
                    current,
                };
                h.exec.jobs.insert(work, job);
            }
            Work::Rollback { work, actor } => {
                let f = h
                    .exec
                    .finishing
                    .get(&work)
                    .ok_or_else(|| format!("nothing to roll back for {actor}"))?;
                let job = Job::Rollback {
                    activation: f.activation.clone(),
                    message: f.message,
                    slot: f.slot.clone(),
                };
                h.exec.jobs.insert(work, job);
            }
            Work::Capture {
                work,
                activation,
                txid,
                snapshot,
            } => {
                let slot = h.local.slot(&activation.actor).ok();
                h.exec.jobs.insert(
                    work,
                    Job::Capture {
                        activation,
                        txid,
                        snapshot,
                        slot,
                        part: 0,
                    },
                );
            }
            Work::Checkpoint { work, activation } => {
                h.exec.jobs.insert(work, Job::Checkpoint { activation });
            }
            Work::Compact { work, activation } => {
                let slot = h.local.slot(&activation.actor).ok();
                h.exec.jobs.insert(work, Job::Compact { activation, slot });
            }
            Work::DropInstance(actor) => {
                h.exec.instances.remove(&actor);
                h.exec.parked.retain(|_, (a, _)| *a != actor);
                h.exec.finishing.retain(|_, f| f.actor != actor);
            }
            Work::CloseDb(actor) => h.local.close(&actor),
            Work::CloseAll => h.local.close_all(),
        }
        Ok(())
    }
    fn start_handler(
        &mut self,
        node: u64,
        work: u64,
        activation: Activation,
        message: Message,
    ) -> Result<(), String> {
        let h = self.nodes.get_mut(&node).ok_or("node not booted")?;
        let actor = message.actor.clone();
        let id = message.id;
        let slot = h.local.slot(&actor)?;
        self.audit_turns_message(node, &actor)?;
        self.audit_cap_choice(node, &actor, Chosen::Message);
        let h = self.nodes.get_mut(&node).ok_or("node not booted")?;
        // What the audit needs before the handler can change anything.
        let saved = if A::WRITES_PROGRAMS {
            slot.observe(replay::read_log)?
        } else {
            vec![]
        };
        let instance = h.exec.instances.remove(&actor);
        let live = h
            .exec
            .tasks
            .values()
            .any(|t| t.actor == actor && matches!(t.body, TaskBody::Handler { .. }));
        // An instance of a type that holds no log has nothing to differ from what is saved.
        let memory = instance
            .as_ref()
            .map(|i| i.memory().map_or_else(|| saved.clone(), <[u64]>::to_vec));
        self.audit
            .handler_started(id, live, memory.as_deref(), &saved)?;
        self.coverage.insert("a handler started");
        self.journal_start_message(id);
        let h = self.nodes.get_mut(&node).ok_or("node not booted")?;
        let Some(instance) = instance else {
            return Err(format!("no instance for {actor}"));
        };
        if let Err(error) = slot.begin() {
            h.exec.finishing.insert(
                work,
                Finishing {
                    actor: actor.clone(),
                    activation,
                    message: Some(id),
                    slot,
                },
            );
            h.exec.report(
                work,
                Done::Returned {
                    work,
                    result: RunResult::Err(error.into()),
                    sends: vec![],
                    notes: vec![],
                    timers: TimerReport::default(),
                },
            );
            h.exec.report(work, Done::Ended { work });
            return Ok(());
        }
        let ctx = Ctx::handler(
            actor.clone(),
            activation.epoch,
            slot.clone(),
            h.now().wall_ms,
            h.shared.clone(),
            h.board.clone(),
        );
        let future = Box::pin(run::start(instance, h.given.clone(), message.body, ctx));
        h.exec.tasks.insert(
            work,
            Task {
                actor,
                activation,
                slot,
                body: TaskBody::Handler {
                    message: Some(id),
                    firing: None,
                    future,
                },
                runnable: true,
                blocked: false,
                cancelled: false,
                polls: 0,
            },
        );
        Ok(())
    }
    /// A timer run starts: its row is chosen inside its transaction, as production chooses it.
    fn start_timer(
        &mut self,
        node: u64,
        work: u64,
        activation: Activation,
        now_ms: u64,
    ) -> Result<(), String> {
        let actor = activation.actor.clone();
        let wanted = self.deliver_timer.remove(&actor);
        let run_before = wanted
            .as_ref()
            .and_then(|(timer, _)| self.timer_rows_run.get(&(actor.clone(), timer.clone())))
            .cloned();
        let h = self.nodes.get_mut(&node).ok_or("node not booted")?;
        let slot = h.local.slot(&actor)?;
        // What the audit needs before the run can change anything.
        let saved = slot.observe(|txn| txn.timers())?;
        // A delivery the host chose to make, of a row that need not be due or still be there.
        let delivered = match &wanted {
            // A lost branch can have handed its generation to another setting since, and a repeat of one
            // setting is no firing of another.
            Some((_, true)) => run_before.map(|row| {
                let same = saved.iter().any(|one| {
                    one.name == row.name
                        && one.generation == row.generation
                        && one.payload == row.payload
                });
                let generation = if same { row.generation } else { 0 };
                temperd_storage::db::TimerRow { generation, ..row }
            }),
            Some((timer, false)) => saved.iter().find(|row| row.name == *timer).cloned(),
            None => None,
        };
        let instance = h
            .exec
            .instances
            .remove(&actor)
            .ok_or_else(|| format!("no instance for {actor}"))?;
        h.exec.finishing.insert(
            work,
            Finishing {
                actor: actor.clone(),
                activation: activation.clone(),
                message: None,
                slot: slot.clone(),
            },
        );
        match run::begin_firing(&slot, now_ms).map(|chosen| delivered.clone().or(chosen)) {
            Err(error) => {
                h.exec.report(
                    work,
                    Done::Returned {
                        work,
                        result: RunResult::Err(error),
                        sends: vec![],
                        notes: vec![],
                        timers: TimerReport::default(),
                    },
                );
                h.exec.report(work, Done::Ended { work });
            }
            Ok(None) => {
                h.exec.instances.insert(actor, instance);
                let (earliest_ms, current) = slot.call(false, |txn| txn.timer_summary())?;
                h.exec.report(
                    work,
                    Done::Returned {
                        work,
                        result: RunResult::NothingDue,
                        sends: vec![],
                        notes: vec![],
                        timers: TimerReport {
                            change: Some(temperd_execution::TimerChange {
                                earliest_ms,
                                current,
                            }),
                            firing: None,
                        },
                    },
                );
                h.exec.report(work, Done::Ended { work });
                h.exec.nothing_due.insert(work);
                self.coverage.insert("a timer run found nothing due");
            }
            Ok(Some(row)) => {
                let firing = Firing {
                    name: row.name.clone(),
                    generation: row.generation,
                };
                if let Ok(payload) = serde_json::from_slice::<TimerPayload>(&row.payload) {
                    h.exec
                        .firing_settings
                        .insert(work, (payload.setting, row.attempt));
                }
                let future = Box::pin(run::fire(
                    instance,
                    h.given.clone(),
                    row.clone(),
                    // The time that made this timer due, as production gives it.
                    Ctx::handler(
                        actor.clone(),
                        activation.epoch,
                        slot.clone(),
                        now_ms,
                        h.shared.clone(),
                        h.board.clone(),
                    ),
                ));
                h.exec.tasks.insert(
                    work,
                    Task {
                        actor: actor.clone(),
                        activation: activation.clone(),
                        slot,
                        body: TaskBody::Handler {
                            message: None,
                            // A repeat is no firing of the row set now, so nothing retries it.
                            firing: delivered.is_none().then_some(firing),
                            future,
                        },
                        runnable: true,
                        blocked: false,
                        cancelled: false,
                        polls: 0,
                    },
                );
                if delivered.is_none() {
                    self.timer_rows_run
                        .insert((actor.clone(), row.name.clone()), row.clone());
                    self.timer_started(node, &activation, &row, &saved, now_ms)?;
                    self.journal_start_timer(node, &activation.actor, &row);
                } else {
                    self.coverage
                        .insert("a host delivered a timer of its own choosing");
                    self.timer_turn(node, &activation);
                }
            }
        }
        Ok(())
    }
    /// The counts stayed inside their limits, and an actor that left left nothing behind.
    pub(super) fn check_limits(&mut self, node: u64, gone: &[String]) -> Result<(), String> {
        let tuning = self.exec_tuning.unwrap_or_default();
        let h = self.nodes.get(&node).ok_or("node not booted")?;
        let Some(engine) = h.node.engine() else {
            return Ok(());
        };
        let core = engine.execution();
        let mut violations = vec![];
        if core.loaded_count() > tuning.loaded_limit {
            violations.push(format!(
                "{} actors loaded, past the limit of {}",
                core.loaded_count(),
                tuning.loaded_limit
            ));
        }
        if core.loading_count() > tuning.loading_limit {
            violations.push(format!(
                "{} actors loading, past the limit of {}",
                core.loading_count(),
                tuning.loading_limit
            ));
        }
        for (actor, mailbox) in core.mailboxes() {
            let waiting = mailbox.len();
            if waiting > tuning.mailbox_limit {
                violations.push(format!(
                    "{waiting} messages wait for {actor}, past the limit of {}",
                    tuning.mailbox_limit
                ));
            }
        }
        for actor in gone {
            if core.view(actor).is_none_or(|v| v.mailbox.is_empty())
                && (!h.exec.holds_nothing_for(actor) || h.local.has(actor))
            {
                violations.push(format!("{actor} left this node and left something behind"));
            }
        }
        // Once the core has let an actor go, leftover work included, nothing of it remains.
        let held = h
            .exec
            .instances
            .keys()
            .chain(h.exec.tasks.values().map(|t| &t.actor))
            .chain(h.exec.parked.values().map(|(a, _)| a));
        for actor in held {
            if core.view(actor).is_none() {
                violations.push(format!("the core let {actor} go and work of it remains"));
            }
        }
        // A wake takes no mailbox place, and nor does a timer.
        for (actor, mut waiting) in core.mailboxes() {
            let caller_of = |id: &u64| *h.exec.names.get(id).unwrap_or(id);
            if let Some(id) =
                waiting.find(|id| !A::OPAQUE && self.audit.call(caller_of(id)).is_none())
            {
                violations.push(format!(
                    "{actor}'s mailbox holds {id}, which no caller sent"
                ));
            }
        }
        for violation in violations {
            self.audit.violation(violation)?;
        }
        self.timers_step_done(node);
        self.audit_timer_violations()?;
        self.observe(node);
        Ok(())
    }
    /// The paths a step reached that show only in the engine's state.
    fn observe(&mut self, node: u64) {
        let Some(h) = self.nodes.get_mut(&node) else {
            return;
        };
        let Some(engine) = h.node.engine() else {
            return;
        };
        let core = engine.execution();
        let mut reached: Vec<&'static str> = vec![];
        for actor in core.actors() {
            let Some(view) = core.view(actor) else {
                continue;
            };
            if engine.close_waits(actor) {
                reached.push("a close waited for a capture");
            }
            if view.close_retry {
                reached.push("a close was refused");
            }
            if view.log_full {
                reached.push("a full log held handlers back");
                if !view.mailbox.is_empty() {
                    reached.push("a full log held a message back");
                }
            }
            if view.waiting_for_room {
                if view.in_flight == 0 {
                    h.exec.waited_for_room.insert(actor.to_owned());
                }
            } else if view.stage != Stage::Waiting && h.exec.waited_for_room.remove(actor) {
                reached.push("a wait for room ended in a load");
            }
            if view.stage == Stage::Waiting && !view.mailbox.is_empty() && view.in_flight > 0 {
                for task in h.exec.tasks.values().filter(|t| t.actor == actor) {
                    reached.push(match task.body {
                        TaskBody::Handler { .. } => "a reload waited for a handler",
                        TaskBody::Hook { .. } => "a reload waited for a hook",
                    });
                }
                for (work, job) in &h.exec.jobs {
                    if core.work_owner(*work) == Some(actor) {
                        reached.push(match job.kind() {
                            JobKind::Install => "a reload waited for an install",
                            JobKind::Commit => "a reload waited for a commit",
                            JobKind::Rollback => "a reload waited for a rollback",
                            JobKind::Capture => "a reload waited for a capture",
                            JobKind::Checkpoint => "a reload waited for a checkpoint",
                            JobKind::Compact => "a reload waited for a compaction",
                            JobKind::Library => "a reload waited for a library run",
                        });
                    }
                }
            }
        }
        self.coverage.extend(reached);
    }
    /// What a message arriving now finds, for the paths that depend on it.
    fn observe_arrival(&mut self, node: u64, actor: &str, id: u64) {
        let Some(core) = self
            .nodes
            .get(&node)
            .and_then(|h| h.node.engine())
            .map(Engine::execution)
        else {
            return;
        };
        let Some(view) = core.view(actor) else {
            return;
        };
        if view.stage == Stage::Closing {
            self.coverage.insert("a message arrived during closing");
        }
        if view.close_retry {
            self.coverage
                .insert("a message arrived between a refused close and its retry");
        }
        // Each is running a handler while the other's message waits for it to finish.
        if view.running.is_some()
            && let Some(from) = self.sender_of.get(&id)
            && let Some(other) = core.view(from)
            && other.running.is_some()
            && other
                .mailbox
                .iter()
                .any(|m| self.sender_of.get(m).is_some_and(|f| f == actor))
        {
            self.coverage
                .insert("two actors waited on each other's messages");
        }
    }
}

enum PollOutput<A> {
    Handler(Result<Finished<A>, Panicked>),
    Hook(Result<Result<A, String>, Panicked>),
}

fn drop_cancelled<A: SimActor>(exec: &mut Exec<A>, work: u64, task: Task<A>) {
    match task.body {
        TaskBody::Handler {
            message, future, ..
        } => {
            drop(future);
            exec.finishing.insert(
                work,
                Finishing {
                    actor: task.actor,
                    activation: task.activation,
                    message,
                    slot: task.slot,
                },
            );
            exec.report(
                work,
                Done::Returned {
                    work,
                    result: RunResult::Cancelled,
                    sends: vec![],
                    notes: vec![],
                    timers: TimerReport::default(),
                },
            );
            exec.report(work, Done::Ended { work });
        }
        TaskBody::Hook { future } => {
            drop(future);
            exec.report(
                work,
                Done::BuildFailed {
                    work,
                    activation: task.activation,
                    error: "the activation hook was cancelled".into(),
                },
            );
        }
    }
}

/// A handler's future finished. Returns what the audit should hear about.
fn finish_handler<A: SimActor>(
    exec: &mut Exec<A>,
    work: u64,
    task: Task<A>,
    output: Result<Finished<A>, Panicked>,
) -> Option<String> {
    let TaskBody::Handler {
        message, firing, ..
    } = task.body
    else {
        return None;
    };
    exec.finishing.insert(
        work,
        Finishing {
            actor: task.actor.clone(),
            activation: task.activation,
            message,
            slot: task.slot,
        },
    );
    let mut violation = None;
    let mut change = None;
    let mut notes = Vec::new();
    let (result, sends) = match output {
        Ok(Ok((mut instance, mut ctx, reply))) => {
            let sends = ctx.take_sends();
            notes = instance.told();
            for send in &sends {
                exec.sent_by.entry(send.id).or_default().push(message);
            }
            change = ctx.take_change();
            exec.parked.insert(work, (task.actor, instance));
            if let Some(message) = message.filter(|_| !A::OPAQUE) {
                match A::read_reply(&reply) {
                    Ok(body) => {
                        if body.mismatch {
                            violation = Some(format!(
                                "message {message}: the instance's memory differs from saved state"
                            ));
                        }
                        exec.views.insert(message, body.view);
                    }
                    Err(e) => violation = Some(e),
                }
            }
            (RunResult::Ok(reply), sends)
        }
        Ok(Err((_, error))) => (RunResult::Err(error), vec![]),
        Err(Panicked(text)) => (RunResult::Panicked(text), vec![]),
    };
    exec.report(
        work,
        Done::Returned {
            work,
            result,
            sends,
            notes,
            timers: TimerReport { change, firing },
        },
    );
    exec.report(work, Done::Ended { work });
    violation
}

/// An activation hook's future finished. Returns what the audit should hear about.
fn finish_hook<A: SimActor>(
    exec: &mut Exec<A>,
    work: u64,
    task: Task<A>,
    output: Result<Result<A, String>, Panicked>,
) -> Option<String> {
    let activation = task.activation;
    match output {
        Ok(Ok(instance)) => {
            let wrote = instance.hook_wrote();
            match run::read_change(&task.slot) {
                Ok(change) => {
                    let said = instance.said_at_start();
                    let pace = instance.fire_pace();
                    exec.parked.insert(work, (task.actor.clone(), instance));
                    exec.report(
                        work,
                        Done::Built {
                            work,
                            activation,
                            change,
                            said,
                            pace,
                        },
                    );
                }
                Err(error) => exec.report(
                    work,
                    Done::BuildFailed {
                        work,
                        activation,
                        error,
                    },
                ),
            }
            wrote.then(|| format!("the activation hook of {} wrote", task.actor))
        }
        Ok(Err(error)) => {
            exec.report(
                work,
                Done::BuildFailed {
                    work,
                    activation,
                    error: error.into(),
                },
            );
            None
        }
        Err(Panicked(error)) => {
            exec.report(
                work,
                Done::BuildFailed {
                    work,
                    activation,
                    error: run::hook_panicked(&error).into(),
                },
            );
            None
        }
    }
}
