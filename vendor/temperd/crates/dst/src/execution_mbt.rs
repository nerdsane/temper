//! Make the real engine follow `models/execution_mbt.qnt`, and compare after each step.
//!
//! The model names what happens, and this turns each name into real steps: real handler
//! futures on real SQLite, with the same audit every other run has. It reads the whole
//! trace first, because a message carries its program when it arrives and the model
//! decides what a handler does as it goes.
//!
//! Rust does some things by itself in one step, where the model takes a step for each. So
//! the two are compared only at states where the model has nothing forced left to do.
use super::exec::{ExecTuning, JobKind, Op};
use super::{Cluster, Ended, IoId, Operation, Step, Tuning, mbt::equal};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use temperd_execution::core::{Stage, View};
use temperd_ownership::{LEASE_MS, actor_prefix, owner_key};

type Result<T = ()> = std::result::Result<T, String>;

const NODE: u64 = 1;
const RIVAL: u64 = 2;
/// The model's limits, which must match `execution.qnt`.
const MAILBOX_LIMIT: usize = 2;
const LOADED_LIMIT: usize = 2;
const LOADING_LIMIT: usize = 1;
const LOG_LIMIT: u64 = 3;
/// How far time moves for each kind of timer.
const DEADLINE_STEP_MS: u64 = 1;
const ROOM_WAIT_MS: u64 = 1_000;
const IDLE_MS: u64 = 30_000;
/// Each attempt to send a model message has its own ID, and every write it makes is one
/// entry in the log. The model's foreign write is 99.
const ATTEMPTS: u64 = 100;
const FOREIGN: u64 = 99;

const fn rust_id(message: u64, attempt: u64) -> u64 {
    message * ATTEMPTS + attempt
}
const fn model_id(id: u64) -> u64 {
    id / ATTEMPTS
}
fn actor_name(a: u64) -> String {
    format!("a{a}")
}

#[derive(Deserialize, Debug, Clone)]
struct Driver {
    name: String,
    actor: u64,
    msg: u64,
    forced: bool,
}
#[derive(Deserialize, Debug)]
struct Frame {
    driver: Driver,
    s: State,
}
#[derive(Deserialize, Debug)]
struct State {
    mode: String,
    actors: BTreeMap<u64, ModelActor>,
    msgs: BTreeMap<u64, ModelMsg>,
    sent: BTreeSet<u64>,
}
#[derive(Deserialize, Debug)]
struct ModelActor {
    stage: String,
    epoch: u64,
    mailbox: Vec<u64>,
    cur: u64,
    log: u64,
    resettable: bool,
    gate: Vec<ModelTicket>,
    batch: Vec<ModelTicket>,
    saved: Vec<u64>,
}
#[derive(Deserialize, Debug)]
struct ModelTicket {
    msg: u64,
}
#[derive(Deserialize, Debug)]
struct ModelMsg {
    status: String,
    view: Vec<u64>,
    ok: bool,
}

/// What each attempt does, from reading ahead.
#[derive(Default, Debug)]
struct Plan {
    programs: BTreeMap<u64, Vec<Op>>,
    limits: BTreeMap<u64, u64>,
}
fn plan(frames: &[Frame]) -> Plan {
    let mut out = Plan::default();
    let mut attempts: BTreeMap<u64, u64> = BTreeMap::new();
    let mut writes: BTreeMap<u64, u8> = BTreeMap::new();
    let mut started: BTreeMap<u64, u64> = BTreeMap::new();
    let mut clock = 0;
    for frame in frames {
        let d = &frame.driver;
        let id = rust_id(d.msg, attempts.get(&d.msg).copied().unwrap_or(0));
        match d.name.as_str() {
            "accept" => {
                let attempt = attempts.entry(d.msg).or_insert(0);
                *attempt += 1;
                let id = rust_id(d.msg, *attempt);
                out.programs.insert(id, vec![]);
                writes.remove(&id);
            }
            "startHandler" => {
                started.insert(id, clock);
            }
            "handlerWrite" => {
                let count = writes.entry(id).or_default();
                *count += 1;
                let op = if *count == 1 {
                    Op::WriteBlob
                } else {
                    Op::WriteLog
                };
                out.programs.entry(id).or_default().push(op);
            }
            "handlerSend" => out.programs.entry(id).or_default().push(Op::Send {
                to: "outside".into(),
                id: send_id(id),
            }),
            "awaitStart" => out.programs.entry(id).or_default().push(Op::Await),
            "returnFail" => out.programs.entry(id).or_default().push(Op::Error),
            "deadline" => {
                clock += DEADLINE_STEP_MS;
                let since = started.get(&id).copied().unwrap_or(clock);
                out.limits.insert(id, clock - since);
            }
            "noRoom" => clock += ROOM_WAIT_MS,
            _ => {}
        }
    }
    out
}
/// A message a handler sends has an ID that names its sender.
const fn send_id(sender: u64) -> u64 {
    1_000_000 + sender
}

/// One trace's run.
struct Run {
    plan: Plan,
    attempts: BTreeMap<u64, u64>,
    steals: u64,
}
impl Run {
    fn current(&self, message: u64) -> u64 {
        rust_id(message, self.attempts.get(&message).copied().unwrap_or(0))
    }
}

impl Cluster {
    fn exec_view(&self, a: u64) -> Option<View> {
        self.nodes
            .get(&NODE)?
            .node
            .engine()?
            .execution()
            .view(&actor_name(a))
    }

    // ---- The pieces of a step ----

    /// The future running this actor's handler or hook.
    fn task_of(&self, a: u64) -> Option<u64> {
        let name = actor_name(a);
        let h = self.nodes.get(&NODE)?;
        let core = h.node.engine()?.execution();
        self.outstanding(NODE)
            .tasks
            .into_iter()
            .find(|w| core.work_owner(*w) == Some(name.as_str()))
    }
    fn job_of(&self, a: u64, kind: JobKind) -> Option<u64> {
        let name = actor_name(a);
        let h = self.nodes.get(&NODE)?;
        let core = h.node.engine()?.execution();
        self.outstanding(NODE).jobs.into_iter().find(|w| {
            core.work_owner(*w) == Some(name.as_str()) && self.job_kind(NODE, *w) == Some(kind)
        })
    }
    fn report_all(&mut self, work: u64) -> Result {
        while self.outstanding(NODE).reports.contains(&work) {
            self.step(Step::Report(NODE, work))?;
        }
        Ok(())
    }
    fn run_kind(&mut self, a: u64, kind: JobKind) -> Result {
        let work = self
            .job_of(a, kind)
            .ok_or_else(|| format!("no {kind:?} for actor {a}"))?;
        self.step(Step::Work(NODE, work))?;
        self.report_all(work)
    }
    /// Run the hook to its end: one poll to its outside call, and one after.
    fn finish_hook(&mut self, a: u64) -> Result {
        let work = self
            .task_of(a)
            .ok_or_else(|| format!("actor {a} runs no hook"))?;
        self.step(Step::Poll(NODE, work))?;
        self.step(Step::Wake(NODE, work))?;
        self.step(Step::Poll(NODE, work))?;
        self.report_all(work)
    }
    fn poll_handler(&mut self, a: u64) -> Result {
        let work = self
            .task_of(a)
            .ok_or_else(|| format!("actor {a} runs no handler"))?;
        self.step(Step::Poll(NODE, work))?;
        self.report_all(work)
    }
    /// The bucket answers one request of this actor's.
    fn flight(&self, a: u64, wanted: impl Fn(&IoId, &Operation) -> bool) -> Option<IoId> {
        let prefix = actor_prefix(&actor_name(a));
        self.operations()
            .find(|(id, op, _)| {
                let key = match op {
                    Operation::Put { key, .. }
                    | Operation::Get { key }
                    | Operation::Delete { key } => key.clone(),
                    Operation::List { prefix, .. } => prefix.clone(),
                };
                id.process().node == NODE
                    && self.is_current(*id)
                    && key.starts_with(&prefix)
                    && wanted(id, op)
            })
            .map(|(id, _, _)| id)
    }
    fn answer(&mut self, id: IoId) -> Result {
        let applied = self.operations().any(|(i, _, done)| i == id && done);
        if !applied {
            self.step(Step::Apply(id))?;
        }
        self.step(Step::Deliver(id))
    }
    fn is_owner_op(a: u64, op: &Operation) -> bool {
        let key = owner_key(&actor_name(a));
        matches!(op, Operation::Put { key: k, .. } | Operation::Get { key: k } if *k == key)
    }
    /// An ownership check reads the owner record, and no claim is out alongside it.
    fn check_of(&self, a: u64) -> Option<IoId> {
        self.flight(a, |_, op| {
            Self::is_owner_op(a, op) && matches!(op, Operation::Get { .. })
        })
    }
    fn is_file_op(op: &Operation) -> bool {
        matches!(op, Operation::Put { .. })
    }
    fn run_until(&mut self, what: &str, mut work: impl FnMut(&mut Self) -> Result<bool>) -> Result {
        for _ in 0..64 {
            if !work(self)? {
                return Ok(());
            }
        }
        Err(format!("{what} did not finish"))
    }
    fn claim(&mut self, a: u64) -> Result {
        self.run_until("the claim", |c| {
            if c.exec_view(a).is_some_and(|v| v.stage != Stage::Claiming) {
                return Ok(false);
            }
            // A claim reads the rival's lease, which `background` answers.
            c.background()?;
            if c.exec_view(a).is_some_and(|v| v.stage != Stage::Claiming) {
                return Ok(false);
            }
            let id = c
                .flight(a, |_, op| Self::is_owner_op(a, op))
                .ok_or_else(|| format!("actor {a} has no claim out"))?;
            c.answer(id)?;
            Ok(true)
        })
    }
    fn restore(&mut self, a: u64) -> Result {
        self.run_until("the restore", |c| {
            if c.exec_view(a).is_some_and(|v| v.stage != Stage::Restoring) {
                return Ok(false);
            }
            if let Some(id) = c.flight(a, |_, op| {
                !Self::is_owner_op(a, op) && !Self::is_file_op(op)
            }) {
                c.answer(id)?;
                return Ok(true);
            }
            c.run_kind(a, JobKind::Install)?;
            Ok(true)
        })
    }
    fn upload(&mut self, a: u64) -> Result {
        let id = self
            .flight(a, |_, op| Self::is_file_op(op) && !Self::is_owner_op(a, op))
            .ok_or_else(|| format!("actor {a} has no upload out"))?;
        self.answer(id)
    }
    fn close_finish(&mut self, a: u64) -> Result {
        self.run_until("the close", |c| {
            let Some(view) = c.exec_view(a) else {
                return Ok(false);
            };
            if view.stage != Stage::Closing {
                return Ok(false);
            }
            if view.close_retry {
                c.step(Step::Timer(NODE))?;
                return Ok(true);
            }
            if c.job_of(a, JobKind::Capture).is_some() {
                c.run_kind(a, JobKind::Capture)?;
                return Ok(true);
            }
            // The last file, and at a handoff the write that gives up the owner record.
            if let Some(id) = c.flight(a, |_, op| Self::is_file_op(op)) {
                c.answer(id)?;
                return Ok(true);
            }
            let reports: Vec<u64> = c.outstanding(NODE).reports;
            if let Some(work) = reports.first() {
                c.report_all(*work)?;
                return Ok(true);
            }
            Err(format!("actor {a} is closing with nothing to do"))
        })
    }
    /// Everything a fenced activation left behind ends.
    fn finish_leftovers(&mut self, a: u64) -> Result {
        self.run_until("the leftover work", |c| {
            if let Some(work) = c.task_of(a) {
                if c.task_blocked(NODE, work) {
                    c.step(Step::Unblock(NODE, work))?;
                }
                c.step(Step::Poll(NODE, work))?;
                c.report_all(work)?;
                return Ok(true);
            }
            for kind in [
                JobKind::Install,
                JobKind::Commit,
                JobKind::Rollback,
                JobKind::Capture,
                JobKind::Checkpoint,
                JobKind::Compact,
            ] {
                if let Some(work) = c.job_of(a, kind) {
                    c.step(Step::Work(NODE, work))?;
                    c.report_all(work)?;
                    return Ok(true);
                }
            }
            Ok(false)
        })
    }
    /// A rival claims the actor and stores one write of its own.
    pub(super) fn steal(&mut self, a: u64, id: u64) -> Result {
        let name = actor_name(a);
        self.step(Step::Receive {
            node: RIVAL,
            actor: name,
            id,
            program: vec![Op::Write],
            limit_ms: None,
        })?;
        for _ in 0..200 {
            if self.audit.call(id).and_then(super::Call::ended).is_some() {
                return Ok(());
            }
            let mut steps: Vec<Step> = self
                .operations()
                .filter(|(i, _, _)| i.process().node == RIVAL && self.is_current(*i))
                .map(|(i, _, done)| {
                    if done {
                        Step::Deliver(i)
                    } else {
                        Step::Apply(i)
                    }
                })
                .collect();
            steps.extend(self.executor_steps(RIVAL));
            let Some(step) = steps.into_iter().next() else {
                return Err("the rival stalled".into());
            };
            self.step(step)?;
        }
        Err("the rival did not finish".into())
    }
    /// What the model does not see: lease renewals and quiet checkpoints run at once, and a
    /// request whose sender is gone never reaches the bucket.
    pub(super) fn background(&mut self) -> Result {
        for node in [NODE, RIVAL] {
            if !self.booted(node) || self.paused(node) {
                continue;
            }
            for work in self.outstanding(node).jobs {
                if self.job_kind(node, work) == Some(JobKind::Checkpoint) {
                    self.step(Step::Work(node, work))?;
                    while self.outstanding(node).reports.contains(&work) {
                        self.step(Step::Report(node, work))?;
                    }
                }
            }
        }
        let gone: Vec<IoId> = self
            .operations()
            .map(|(id, _, _)| id)
            .filter(|id| !self.is_current(*id))
            .collect();
        for id in gone {
            self.io.remove(&id);
        }
        for _ in 0..16 {
            let lease = self.operations().find(|(id, op, _)| {
                matches!(id, IoId::Core(_))
                    && matches!(op, Operation::Put { key, .. } | Operation::Get { key } if key.starts_with("nodes/"))
            });
            let Some((id, _, _)) = lease else {
                break;
            };
            self.answer(id)?;
        }
        Ok(())
    }

    // ---- One model step ----

    fn mbt_step(&mut self, run: &mut Run, frame: &Frame) -> Result {
        let d = &frame.driver;
        let a = d.actor;
        match d.name.as_str() {
            "init" => {
                self.step(Step::Configure(Tuning::MODEL))?;
                self.step(Step::UseEngine(ExecTuning {
                    scanner: false,
                    wake_limit: None,
                    scan_ms: None,
                    entry_limit_ms: None,
                    seam: false,
                    start_after_snapshot: false,
                    waits_for_its_lease: false,
                    tell_commits: false,
                    mailbox_limit: MAILBOX_LIMIT,
                    loaded_limit: LOADED_LIMIT,
                    loading_limit: LOADING_LIMIT,
                    room_wait_ms: ROOM_WAIT_MS,
                    room_waiters: 1_024,
                    idle_ms: IDLE_MS,
                    close_retry_ms: 0,
                    hook_limit_ms: 1 << 40,
                    log_limit_frames: LOG_LIMIT,
                }))?;
                self.boot_until_live(NODE)?;
                self.boot_until_live(RIVAL)
            }
            "accept" => {
                let attempt = run.attempts.entry(d.msg).or_insert(0);
                *attempt += 1;
                let id = rust_id(d.msg, *attempt);
                let program = run.plan.programs.get(&id).cloned().unwrap_or_default();
                self.step(Step::Receive {
                    node: NODE,
                    actor: actor_name(a),
                    id,
                    program,
                    limit_ms: run.plan.limits.get(&id).copied(),
                })
            }
            // The model's own bookkeeping, or what Rust did in the step before.
            "resend" | "beginLoad" | "startHandler" | "checkStart" | "handlerWrite"
            | "handlerSend" => Ok(()),
            // Rust asked at once. If a file was still out it was refused, and tries again on
            // its next timer, which comes at once in these runs.
            "closeStart" => {
                if self.exec_view(a).is_some_and(|v| v.close_retry) {
                    self.step(Step::Timer(NODE))?;
                }
                Ok(())
            }
            "claimWon" => self.claim(a),
            "restored" => self.restore(a),
            "snapshotLand" | "uploadLand" => self.upload(a),
            "built" | "rebuilt" => self.finish_hook(a),
            "buildFailed" => {
                let work = self
                    .task_of(a)
                    .ok_or_else(|| format!("actor {a} runs no hook"))?;
                self.step(Step::FailHook(NODE, work))?;
                self.report_all(work)
            }
            "awaitStart" => {
                let work = self
                    .task_of(a)
                    .ok_or_else(|| format!("actor {a} runs no handler"))?;
                if self.exec_view(a).is_some_and(|v| v.cancelled) {
                    return Ok(());
                }
                self.step(Step::Poll(NODE, work))
            }
            "awaitEnd" => {
                let work = self
                    .task_of(a)
                    .ok_or_else(|| format!("actor {a} runs no handler"))?;
                self.step(Step::Wake(NODE, work))
            }
            "blockStart" => {
                let work = self
                    .task_of(a)
                    .ok_or_else(|| format!("actor {a} runs no handler"))?;
                self.step(Step::Block(NODE, work))
            }
            "blockEnd" => {
                let work = self
                    .task_of(a)
                    .ok_or_else(|| format!("actor {a} runs no handler"))?;
                self.step(Step::Unblock(NODE, work))
            }
            "deadline" => {
                self.step(Step::Advance(DEADLINE_STEP_MS))?;
                self.step(Step::Timer(NODE))
            }
            "cancelTaken" | "returnOk" | "returnFail" => self.poll_handler(a),
            "commit" => {
                let frames = frame.s.actors.get(&a).map_or(0, |y| y.log);
                self.next_commit_frames = Some(frames);
                self.run_kind(a, JobKind::Commit)
            }
            "rollback" => self.run_kind(a, JobKind::Rollback),
            "captureStart" => {
                // The first two parts of the capture, which fix what it will copy.
                let work = self
                    .job_of(a, JobKind::Capture)
                    .ok_or_else(|| format!("actor {a} has no capture"))?;
                self.step(Step::Work(NODE, work))?;
                self.step(Step::Work(NODE, work))
            }
            "captureDone" => self.run_kind(a, JobKind::Capture),
            "compact" => self.run_kind(a, JobKind::Compact),
            "checkRead" => {
                let id = self
                    .check_of(a)
                    .ok_or_else(|| format!("actor {a} has no check out"))?;
                self.step(Step::Apply(id))
            }
            "checkResponse" => {
                let id = self
                    .check_of(a)
                    .ok_or_else(|| format!("actor {a} has no check out"))?;
                self.step(Step::Deliver(id))
            }
            "closeFinish" => self.close_finish(a),
            "zombieGone" => self.finish_leftovers(a),
            "steal" => {
                run.steals += 1;
                self.steal(a, rust_id(FOREIGN, run.steals))
            }
            "idleClose" => {
                for _ in 0..(IDLE_MS / 1_000 + 2) {
                    if self.exec_view(a).is_some_and(|v| v.stage == Stage::Closing) {
                        return Ok(());
                    }
                    self.step(Step::Advance(1_000))?;
                    self.step(Step::Timer(NODE))?;
                    self.background()?;
                }
                Err(format!("actor {a} did not close when idle"))
            }
            "noRoom" => {
                self.step(Step::Advance(ROOM_WAIT_MS))?;
                self.step(Step::Timer(NODE))
            }
            "leaseStop" => {
                self.step(Step::Advance(LEASE_MS + 1))?;
                self.step(Step::Timer(NODE))
            }
            "crash" => {
                self.step(Step::Crash(NODE))?;
                self.background()?;
                self.boot_until_live(NODE)
            }
            "rejoin" => {
                self.step(Step::Crash(NODE))?;
                self.background()?;
                self.boot_until_live(NODE)
            }
            "shutdown" => self.step(Step::Shutdown(NODE)),
            other => Err(format!("unsupported model step {other}")),
        }?;
        self.background()
    }

    // ---- The comparison ----

    fn mbt_compare(&self, run: &Run, m: &State) -> Result {
        let h = self.nodes.get(&NODE).ok_or("the node is not booted")?;
        let engine = h.node.engine().ok_or("the node runs no engine")?;
        let core = engine.execution();
        equal("admitting", core.admitting(), m.mode == "live")?;
        for (&a, y) in &m.actors {
            let context = |field: &str| format!("actor {a} {field}");
            let view = self.exec_view(a);
            // Rust forgets an actor the model keeps as unloaded.
            let stage = view.as_ref().map_or("unloaded", |v| stage_name(v));
            equal(&context("stage"), stage, y.stage.as_str())?;
            let mailbox: Vec<u64> = view.as_ref().map_or(vec![], |v| {
                v.mailbox.iter().map(|id| model_id(*id)).collect()
            });
            equal(&context("mailbox"), &mailbox, &y.mailbox)?;
            let cur = view.as_ref().and_then(|v| v.running).map_or(0, model_id);
            equal(&context("current message"), cur, y.cur)?;
            let tickets: Vec<u64> = view.as_ref().map_or(vec![], |v| {
                v.tickets.iter().map(|id| model_id(*id)).collect()
            });
            let expected: Vec<u64> = y.batch.iter().chain(&y.gate).map(|t| t.msg).collect();
            equal(&context("tickets"), &tickets, &expected)?;
            if let Some(v) = view.as_ref().filter(|v| v.stage != Stage::Waiting) {
                let epoch = v.activation.as_ref().map(|x| x.epoch);
                if !matches!(v.stage, Stage::Claiming) {
                    equal(&context("epoch"), epoch, Some(y.epoch))?;
                }
                equal(&context("log"), v.log_frames, y.log)?;
                equal(&context("log resettable"), v.log_resettable, y.resettable)?;
            }
            let _ = &y.saved;
        }
        for (&i, msg) in &m.msgs {
            if msg.status == "new" {
                continue;
            }
            let id = run.current(i);
            let call = self.audit.call(id);
            let ended = call.and_then(super::Call::ended);
            let expected = match msg.status.as_str() {
                "refused" => Some(Ended::Refused),
                "released" if msg.ok => Some(Ended::Reply),
                "released" => Some(Ended::HandlerError),
                "error" | "lost" => Some(Ended::Unknown),
                _ => None,
            };
            equal(&format!("message {i} outcome"), ended, expected)?;
            if matches!(msg.status.as_str(), "held" | "released") {
                let view = call
                    .and_then(|c| c.handled_view())
                    .map(|(_, v)| compress(v));
                equal(
                    &format!("message {i} view"),
                    view,
                    Some(compress_model(&msg.view)),
                )?;
            }
        }
        let sent: BTreeSet<u64> = self
            .outbox
            .iter()
            .map(|(_, out)| model_id(out.id - 1_000_000))
            .collect();
        equal("sent", &sent, &m.sent)?;
        Ok(())
    }
}

fn stage_name(v: &View) -> &'static str {
    match v.stage {
        Stage::Waiting if v.mailbox.is_empty() => "unloaded",
        Stage::Waiting => "waiting",
        Stage::Claiming => "claiming",
        Stage::Restoring => "restoring",
        Stage::Starting => "starting",
        Stage::Building => "building",
        Stage::Ready => "ready",
        Stage::Rebuilding => "rebuilding",
        Stage::Closing => "closing",
    }
}
/// Rust logs a message once, and the model twice for its two writes.
fn compress(log: &[u64]) -> Vec<u64> {
    log.iter().map(|id| model_id(*id)).collect()
}
fn compress_model(log: &[u64]) -> Vec<u64> {
    let mut out: Vec<u64> = log.to_vec();
    out.dedup();
    out
}

/// Follow one trace of `models/execution_mbt.qnt` on a fresh cluster.
pub fn drive_execution(c: &mut Cluster, data: &str) -> Result<usize> {
    let trace: itf::Trace<Frame> =
        itf::trace_from_str(data).map_err(|e| format!("invalid ITF: {e}"))?;
    let frames: Vec<Frame> = trace.states.into_iter().map(|s| s.value).collect();
    if frames.first().is_none_or(|f| f.driver.name != "init") {
        return Err("expected a trace of execution_mbt.qnt".into());
    }
    let mut run = Run {
        plan: plan(&frames),
        attempts: BTreeMap::new(),
        steals: 0,
    };
    let mut compared = 0;
    for (i, frame) in frames.iter().enumerate() {
        c.mbt_step(&mut run, frame)
            .map_err(|e| format!("ITF state {i}, {:?}: {e}", frame.driver))?;
        // A forced step comes next, so Rust has already done what the model has not. The
        // last state may have one due too, with no way to tell.
        let settled = frames.get(i + 1).is_some_and(|next| !next.driver.forced);
        if settled {
            c.mbt_compare(&run, &frame.s)
                .map_err(|e| format!("ITF state {i}, {:?}: {e}", frame.driver))?;
            compared += 1;
        }
    }
    Ok(compared)
}
