//! Make the real engine follow `models/timer_firing_mbt.qnt` and `models/timer_entries_mbt.qnt`,
//! and compare after each step.
//!
//! The model names what happens, and this turns each name into real steps: real handler futures
//! on real SQLite, with the same audit every other run has. It reads the whole trace first,
//! because a message carries its program when it arrives and the model decides what a handler
//! does as it goes.
use super::exec::{ExecTuning, JobKind, Op, TimerPayload};
use super::{Cluster, Ended, IoId, Operation, Step, Tuning, mbt::equal};
use serde::Deserialize;
use std::collections::BTreeMap;
use temperd_execution::core::Stage;
use temperd_ownership::owner_key;
use temperd_storage::db::TimerRow;

type Result<T = ()> = std::result::Result<T, String>;

const NODE: u64 = 1;
pub(super) const ACTOR: &str = "a1";
/// One tick of the model is the 2 s a first retry waits.
const TICK_MS: u64 = 2_000;

fn timer_name(k: u64) -> String {
    format!("n{k}")
}

// ---- Model 1 ----

#[derive(Deserialize, Debug, Clone)]
struct Driver {
    name: String,
    k: u64,
    d: u64,
    n: u64,
    m: u64,
    fail: u64,
    forced: bool,
}
#[derive(Deserialize, Debug)]
struct Frame {
    driver: Driver,
    s: State,
}
#[derive(Deserialize, Debug)]
struct State {
    clock: u64,
    saved: Table,
    stored: Table,
    hint: u64,
    mailbox: Vec<u64>,
    cur: Running,
    #[serde(rename = "nextGen")]
    next_gen: u64,
}
#[derive(Deserialize, Debug)]
struct Table {
    rows: BTreeMap<u64, Row>,
    fired: std::collections::BTreeSet<u64>,
    cancelled: std::collections::BTreeSet<u64>,
    replaced: std::collections::BTreeSet<u64>,
}
#[derive(Deserialize, Debug)]
struct Row {
    #[serde(rename = "gen")]
    generation: u64,
    deadline: u64,
    retries: u64,
    attempt: u64,
    #[serde(rename = "gaveUp")]
    gave_up: bool,
}
#[derive(Deserialize, Debug)]
struct Running {
    kind: String,
    name: u64,
}

/// What each message's handler does, read ahead from the trace.
fn programs(frames: &[Frame]) -> BTreeMap<u64, Vec<Op>> {
    let mut out: BTreeMap<u64, Vec<Op>> = BTreeMap::new();
    let mut running = 0;
    for (i, frame) in frames.iter().enumerate() {
        let d = &frame.driver;
        match d.name.as_str() {
            "startMessage" => running = d.m,
            "handlerSet" => {
                let setting = frames.get(i.wrapping_sub(1)).map_or(1, |p| p.s.next_gen);
                out.entry(running).or_default().push(Op::SetTimer {
                    name: timer_name(d.k),
                    deadline_ms: d.d * TICK_MS,
                    retries: u32::try_from(d.n).unwrap_or(0),
                    setting,
                    fail: u32::try_from(d.fail).unwrap_or(0),
                    then: vec![Op::Await],
                });
            }
            "handlerCancel" => out.entry(running).or_default().push(Op::CancelTimer {
                name: timer_name(d.k),
            }),
            "failRun" if d.m != 0 => out.entry(running).or_default().push(Op::Error),
            _ => {}
        }
    }
    out
}

impl Cluster {
    fn firing_saved(&self) -> Result<Vec<TimerRow>> {
        let h = self.nodes.get(&NODE).ok_or("node down")?;
        let slot = h.local.slot(ACTOR)?;
        Ok(slot.call(true, |txn| txn.timers())?)
    }
    /// What the model does not see: lease renewals, ownership checks, wake entries, deletes,
    /// quiet checkpoints and a rebuild after a failure all run at once.
    pub(super) fn firing_background(&mut self) -> Result {
        for _ in 0..4_096 {
            let mut next = None;
            let current = self.nodes.get(&NODE).map(|h| h.node.process());
            for (id, op, done) in self.operations() {
                if Some(id.process()) != current {
                    continue;
                }
                let file = matches!(id, IoId::Storage(_)) && matches!(op, Operation::Put { .. });
                if !file {
                    next = Some(if done {
                        Step::Deliver(id)
                    } else {
                        Step::Apply(id)
                    });
                    break;
                }
            }
            if next.is_none() {
                next = self
                    .outstanding(NODE)
                    .reports
                    .first()
                    .map(|work| Step::Report(NODE, *work));
            }
            if next.is_none() {
                for work in self.outstanding(NODE).jobs {
                    let nothing = self
                        .nodes
                        .get(&NODE)
                        .is_some_and(|h| h.exec.found_nothing(work));
                    match self.job_kind(NODE, work) {
                        Some(JobKind::Checkpoint | JobKind::Install | JobKind::Compact) => {
                            next = Some(Step::Work(NODE, work));
                            break;
                        }
                        // A run the model never saw: its hint was out of date, as the model's
                        // never is here, and the row it hinted at had gone.
                        Some(JobKind::Commit) if nothing => {
                            next = Some(Step::Work(NODE, work));
                            break;
                        }
                        _ => {}
                    }
                }
            }
            if next.is_none() {
                // A hook runs to its end by itself, here.
                for work in self.outstanding(NODE).tasks {
                    if self.task_message(NODE, work).is_none() && !self.firing_task(work) {
                        next = Some(if self.task_runnable(NODE, work) {
                            Step::Poll(NODE, work)
                        } else {
                            Step::Wake(NODE, work)
                        });
                        break;
                    }
                }
            }
            let Some(step) = next else {
                return Ok(());
            };
            self.step(step)?;
        }
        Err("the background work did not end".into())
    }
    fn firing_task(&self, work: u64) -> bool {
        self.nodes
            .get(&NODE)
            .is_some_and(|h| h.exec.is_firing(work))
    }
    /// The running run's future, whichever kind.
    pub(super) fn firing_run(&self) -> Option<u64> {
        self.outstanding(NODE)
            .tasks
            .into_iter()
            .find(|work| self.task_message(NODE, *work).is_some() || self.firing_task(*work))
    }
    pub(super) fn firing_finish_task(&mut self) -> Result {
        let work = self.firing_run().ok_or("no run to finish")?;
        for _ in 0..16 {
            if !self.outstanding(NODE).tasks.contains(&work) {
                break;
            }
            let step = if self.task_runnable(NODE, work) {
                Step::Poll(NODE, work)
            } else {
                Step::Wake(NODE, work)
            };
            self.step(step)?;
        }
        self.firing_background()?;
        self.firing_disk(JobKind::Commit)?;
        self.firing_disk(JobKind::Rollback)?;
        self.firing_background()
    }
    /// Run this kind of disk work, if some is out.
    fn firing_disk(&mut self, kind: JobKind) -> Result {
        for work in self.outstanding(NODE).jobs {
            if self.job_kind(NODE, work) == Some(kind) {
                self.step(Step::Work(NODE, work))?;
                self.firing_background()?;
            }
        }
        Ok(())
    }
    /// A retry run is out.
    pub(super) fn firing_retry_out(&self) -> bool {
        self.outstanding(NODE)
            .jobs
            .iter()
            .any(|w| self.job_kind(NODE, *w) == Some(JobKind::Library))
    }
    pub(super) fn firing_retry(&mut self) -> Result {
        self.firing_disk(JobKind::Library)?;
        self.firing_background()?;
        self.firing_disk(JobKind::Commit)?;
        self.firing_background()
    }
    pub(super) fn firing_store(&mut self) -> Result {
        for work in self.outstanding(NODE).jobs {
            if self.job_kind(NODE, work) == Some(JobKind::Capture) {
                while self.outstanding(NODE).jobs.contains(&work) {
                    self.step(Step::Work(NODE, work))?;
                }
                self.firing_background()?;
            }
        }
        for _ in 0..8 {
            let file = self.operations().find(|(id, op, _)| {
                matches!(id, IoId::Storage(_)) && matches!(op, Operation::Put { .. })
            });
            let Some((id, _, done)) = file else {
                break;
            };
            if !done {
                self.step(Step::Apply(id))?;
            }
            self.step(Step::Deliver(id))?;
            self.firing_background()?;
        }
        Ok(())
    }
    pub(super) fn firing_load(&mut self) -> Result {
        self.step(Step::Load(NODE, ACTOR.to_owned()))?;
        self.firing_background()?;
        // The first file of this activation lands, as the model's `stored` already holds it.
        self.firing_store()
    }
    pub(super) fn firing_step_crash(&mut self) -> Result {
        let leftover: Vec<IoId> = self
            .operations()
            .filter(|(id, _, _)| id.process().node == NODE)
            .map(|(id, _, _)| id)
            .collect();
        self.step(Step::Crash(NODE))?;
        // Nothing of the old process lands: the model's crash restores what it stored.
        for id in leftover {
            self.io.remove(&id);
        }
        self.step(Step::Boot(NODE))?;
        self.firing_background()?;
        self.firing_load()
    }
    fn firing_step(&mut self, d: &Driver, programs: &BTreeMap<u64, Vec<Op>>) -> Result {
        match d.name.as_str() {
            "tick" => {
                self.step(Step::Advance(TICK_MS))?;
                self.step(Step::Timer(NODE))?;
                self.firing_background()
            }
            "send" => self.step(Step::Receive {
                node: NODE,
                actor: ACTOR.to_owned(),
                id: d.m,
                program: programs.get(&d.m).cloned().unwrap_or_default(),
                limit_ms: None,
            }),
            "store" => self.firing_store(),
            "crash" => self.firing_step_crash(),
            "succeed" | "failRun" => self.firing_finish_task(),
            "retryRun" => self.firing_retry(),
            // The step before it did this: a commit or a load teaches it, and a start needs its
            // flag, which the commit, the load or the tick set.
            "learn" | "startMessage" | "startTimer" | "handlerSet" | "handlerCancel" => {
                self.firing_background()
            }
            other => Err(format!("unknown model step {other}")),
        }
    }
    fn firing_compare(&mut self, s: &State) -> Result {
        let h = self.nodes.get(&NODE).ok_or("node down")?;
        let engine = h.node.engine().ok_or("no engine")?;
        equal("clock", h.now().wall_ms, s.clock * TICK_MS)?;
        let view = engine
            .execution()
            .view(ACTOR)
            .ok_or("the actor has no slot")?;
        equal("stage", view.stage, Stage::Ready)?;
        equal("mailbox", view.mailbox.clone(), s.mailbox.clone())?;
        let hint = engine.timers().earliest_ms(ACTOR).unwrap_or(0);
        equal("hint", hint, s.hint * TICK_MS)?;
        let running = match s.cur.kind.as_str() {
            "message" => (Some(s.cur.name), false),
            "timer" => (None, true),
            _ => (None, false),
        };
        equal("running", (view.running, view.running_timer), running)?;
        let saved = rows_of(&self.firing_saved()?)?;
        equal("saved rows", saved, model_rows(&s.saved))?;
        let image = self.restorable_timers(ACTOR).cloned().unwrap_or_default();
        equal("stored rows", rows_of(&image.rows)?, model_rows(&s.stored))?;
        equal("stored firings", image.fired, s.stored.fired.clone())?;
        let ended: std::collections::BTreeSet<u64> = s
            .stored
            .cancelled
            .union(&s.stored.replaced)
            .copied()
            .collect();
        equal("stored ends", image.ended, ended)
    }
}

type Comparable = BTreeMap<String, (u64, u64, u64, u64, bool)>;
fn rows_of(rows: &[TimerRow]) -> Result<Comparable> {
    rows.iter()
        .map(|row| {
            let payload: TimerPayload =
                serde_json::from_slice(&row.payload).map_err(|e| e.to_string())?;
            Ok((
                row.name.clone(),
                (
                    payload.setting,
                    row.deadline_ms,
                    u64::from(row.retries_left),
                    u64::from(row.attempt),
                    row.gave_up,
                ),
            ))
        })
        .collect()
}
fn model_rows(table: &Table) -> Comparable {
    table
        .rows
        .iter()
        .filter(|(_, row)| row.generation != 0)
        .map(|(k, row)| {
            (
                timer_name(*k),
                (
                    row.generation,
                    row.deadline * TICK_MS,
                    row.retries,
                    row.attempt,
                    row.gave_up,
                ),
            )
        })
        .collect()
}

/// Follow one `timer_firing_mbt` trace. Returns how many states were compared.
pub fn drive_firing(c: &mut Cluster, data: &str) -> Result<usize> {
    let trace: itf::Trace<Frame> =
        itf::trace_from_str(data).map_err(|e| format!("invalid ITF: {e}"))?;
    let frames: Vec<Frame> = trace.states.into_iter().map(|s| s.value).collect();
    if frames.first().is_none_or(|f| f.driver.name != "init") {
        return Err("expected a trace of timer_firing_mbt.qnt".into());
    }
    let programs = programs(&frames);
    c.step(Step::Configure(Tuning::MODEL))?;
    c.step(Step::UseEngine(ExecTuning::default()))?;
    c.step(Step::Boot(NODE))?;
    c.firing_background()?;
    c.firing_load()?;
    let mut checked = 0;
    for (i, frame) in frames.iter().enumerate().skip(1) {
        let step = &frame.driver;
        c.firing_step(step, &programs)
            .map_err(|e| format!("model step {i} {}: {e}", step.name))?;
        if frames.get(i + 1).is_none_or(|next| !next.driver.forced) {
            c.firing_compare(&frame.s)
                .map_err(|e| format!("model state {i} after {}: {e}", step.name))?;
            checked += 1;
        }
    }
    Ok(checked)
}

// ---- Model 2 ----

const NODES: [u64; 3] = [1, 2, 3];
/// Two ticks of the model make one minute, as `minute(t) = t / 2` says.
const ENTRY_TICK_MS: u64 = 30_000;
/// Small enough that a node renews its lease on the way through a tick.
const RENEW_STEP_MS: u64 = 3_000;

#[derive(Deserialize, Debug, Clone)]
struct EntryDriver {
    name: String,
    n: u64,
    k: u64,
    d: u64,
    id: u64,
    op: u64,
    e: u64,
    forced: bool,
}
#[derive(Deserialize, Debug)]
struct EntryFrame {
    driver: EntryDriver,
    s: EntryState,
}
#[derive(Deserialize, Debug)]
struct EntryState {
    clock: u64,
    owner: u64,
    epoch: u64,
    insts: BTreeMap<u64, Inst>,
    store: BTreeMap<u64, Stored>,
    bucket: std::collections::BTreeSet<u64>,
    released: std::collections::BTreeSet<u64>,
}
#[derive(Deserialize, Debug)]
struct Inst {
    phase: String,
    epoch: u64,
    local: Vec<EntryTable>,
    gate: Vec<EntryTicket>,
    batch: Vec<EntryTicket>,
}
#[derive(Deserialize, Debug)]
struct EntryTicket {
    op: u64,
}
#[derive(Deserialize, Debug)]
struct Stored {
    snap: bool,
    table: EntryTable,
}
#[derive(Deserialize, Debug, Clone)]
struct EntryTable {
    timers: BTreeMap<u64, u64>,
    current: u64,
}

/// One trace's run: which real key each model entry has, and which messages have a limit.
#[derive(Default)]
struct EntryRun {
    keys: BTreeMap<u64, String>,
    rollbacks: std::collections::BTreeSet<u64>,
    next_setting: u64,
}

fn entry_actor() -> String {
    ACTOR.to_owned()
}

impl Cluster {
    /// What the model does not see: leases, quiet checkpoints, and results from the executor that
    /// the model treats as part of a step it has already taken.
    fn entries_background(&mut self) -> Result {
        for _ in 0..4_096 {
            let mut next = None;
            for node in NODES {
                if !self.booted(node) {
                    continue;
                }
                let current = self.nodes.get(&node).map(|h| h.node.process());
                for (id, op, done) in self.operations() {
                    if Some(id.process()) != current || !matches!(id, IoId::Core(_)) {
                        continue;
                    }
                    let lease = op.key().starts_with("nodes/") || op.key().starts_with("probes/");
                    if lease {
                        next = Some(if done {
                            Step::Deliver(id)
                        } else {
                            Step::Apply(id)
                        });
                        break;
                    }
                }
                if next.is_some() {
                    break;
                }
                if let Some(work) = self.outstanding(node).reports.first() {
                    next = Some(Step::Report(node, *work));
                    break;
                }
                for work in self.outstanding(node).jobs {
                    let nothing = self
                        .nodes
                        .get(&node)
                        .is_some_and(|h| h.exec.found_nothing(work));
                    if nothing
                        || matches!(
                            self.job_kind(node, work),
                            Some(JobKind::Checkpoint | JobKind::Compact)
                        )
                    {
                        next = Some(Step::Work(node, work));
                        break;
                    }
                }
                if next.is_some() {
                    break;
                }
            }
            let Some(step) = next else {
                return Ok(());
            };
            self.step(step)?;
        }
        Err("the background work did not end".into())
    }
    fn answer_flight(&mut self, id: IoId) -> Result {
        if !self.operations().any(|(i, _, done)| i == id && done) {
            self.step(Step::Apply(id))?;
        }
        if self.is_current(id) {
            self.step(Step::Deliver(id))?;
        } else {
            self.io.remove(&id);
        }
        self.entries_background()
    }
    fn flight_of(&self, node: u64, wanted: impl Fn(&IoId, &Operation) -> bool) -> Option<IoId> {
        let process = self.nodes.get(&node).map(|h| h.node.process())?;
        self.operations()
            .find(|(id, op, _)| id.process() == process && wanted(id, op))
            .map(|(id, _, _)| id)
    }
    fn run_disk(&mut self, node: u64, kind: JobKind) -> Result {
        let work = self
            .outstanding(node)
            .jobs
            .into_iter()
            .find(|w| self.job_kind(node, *w) == Some(kind))
            .ok_or_else(|| {
                format!(
                    "node {node} has no {kind:?} out: {}, keys {:?}",
                    self.timer_debug(node, ACTOR),
                    self.wake_entries()
                )
            })?;
        while self.outstanding(node).jobs.contains(&work) {
            self.step(Step::Work(node, work))?;
        }
        self.entries_background()
    }
    /// A fence may leave work out, and a reload waits for it. The model has no such wait.
    fn entries_finish_leftovers(&mut self, node: u64) -> Result {
        for _ in 0..64 {
            let out = self.outstanding(node);
            if let Some(work) = out.jobs.first() {
                self.step(Step::Work(node, *work))?;
            } else if let Some(work) = out.tasks.first() {
                let step = if self.task_blocked(node, *work) {
                    Step::Unblock(node, *work)
                } else if self.task_runnable(node, *work) || self.task_cancelled(node, *work) {
                    Step::Poll(node, *work)
                } else {
                    Step::Wake(node, *work)
                };
                self.step(step)?;
            } else {
                return Ok(());
            }
            self.entries_background()?;
        }
        Err("the leftover work did not end".into())
    }
    /// A handler or a hook runs to its end.
    fn run_future(&mut self, node: u64) -> Result {
        let work = *self
            .outstanding(node)
            .tasks
            .first()
            .ok_or_else(|| format!("node {node} has no future to run"))?;
        for _ in 0..16 {
            if !self.outstanding(node).tasks.contains(&work) {
                break;
            }
            let step = if self.task_runnable(node, work) {
                Step::Poll(node, work)
            } else {
                Step::Wake(node, work)
            };
            self.step(step)?;
        }
        self.entries_background()
    }
    /// The key a change just took, if it took one.
    fn note_entry(&self, run: &mut EntryRun, node: u64, id: u64) {
        let Some(process) = self.nodes.get(&node).map(|h| h.node.process()) else {
            return;
        };
        let taken = self
            .operations()
            .filter(|(i, op, _)| {
                i.process() == process
                    && matches!(i, IoId::Timers(_))
                    && matches!(op, Operation::Put { .. })
            })
            .map(|(_, op, _)| op.key().to_owned())
            .find(|key| !run.keys.values().any(|k| k == key));
        if let Some(key) = taken {
            run.keys.insert(id, key);
        }
    }
    fn entries_step(
        &mut self,
        run: &mut EntryRun,
        d: &EntryDriver,
        programs: &BTreeMap<u64, Vec<Op>>,
    ) -> Result {
        let n = d.n;
        match d.name.as_str() {
            "claim" => {
                self.entries_finish_leftovers(n)?;
                self.step(Step::Load(n, entry_actor()))?;
                self.entries_background()?;
                for _ in 0..8 {
                    let key = owner_key(ACTOR);
                    let Some(id) = self.flight_of(n, |_, op| op.key() == key) else {
                        break;
                    };
                    self.answer_flight(id)?;
                }
                Ok(())
            }
            "restore" => {
                for _ in 0..64 {
                    let read = self.flight_of(n, |id, op| {
                        matches!(id, IoId::Storage(_)) && !matches!(op, Operation::Put { .. })
                    });
                    let Some(id) = read else {
                        break;
                    };
                    self.answer_flight(id)?;
                }
                self.run_disk(n, JobKind::Install)?;
                self.run_future(n)
            }
            "snapshotLand" | "uploadLand" => {
                let file = self
                    .flight_of(n, |id, op| {
                        matches!(id, IoId::Storage(_)) && matches!(op, Operation::Put { .. })
                    })
                    .ok_or("no file is out")?;
                self.answer_flight(file)
            }
            "tick" => {
                let mut left = ENTRY_TICK_MS;
                while left > 0 {
                    self.step(Step::Advance(RENEW_STEP_MS))?;
                    left -= RENEW_STEP_MS;
                    for node in NODES {
                        if self.booted(node) {
                            self.step(Step::Timer(node))?;
                        }
                    }
                    self.entries_background()?;
                }
                Ok(())
            }
            "setTimer" | "cancelTimer" => {
                self.step(Step::Receive {
                    node: n,
                    actor: entry_actor(),
                    id: d.op,
                    program: programs.get(&d.op).cloned().unwrap_or_default(),
                    limit_ms: run.rollbacks.contains(&d.op).then_some(1),
                })?;
                self.entries_background()?;
                self.run_future(n)?;
                self.note_entry(run, n, d.id);
                Ok(())
            }
            "fire" | "reconcile" => {
                if d.name == "reconcile" {
                    let current = self
                        .nodes
                        .get(&n)
                        .and_then(|h| h.node.engine())
                        .and_then(|e| e.timers().current(ACTOR))
                        .map(temperd_timers::names::entry_key);
                    if let Some(entry) = current
                        && self
                            .outstanding(n)
                            .jobs
                            .iter()
                            .all(|w| self.job_kind(n, *w) != Some(JobKind::Library))
                    {
                        self.step(Step::WakeArrives {
                            node: n,
                            actor: entry_actor(),
                            entry,
                        })?;
                    }
                    self.entries_background()?;
                    self.run_disk(n, JobKind::Library)?;
                } else {
                    if self.outstanding(n).tasks.is_empty() {
                        self.step(Step::Timer(n))?;
                        self.entries_background()?;
                    }
                    self.run_future(n)?;
                }
                self.note_entry(run, n, d.id);
                Ok(())
            }
            "commit" => {
                // Its entry has landed, and only now does the run hear that.
                if d.id != 0
                    && let Some(key) = run.keys.get(&d.id).cloned()
                    && let Some(put) =
                        self.flight_of(n, |i, op| matches!(i, IoId::Timers(_)) && op.key() == key)
                {
                    self.answer_flight(put)?;
                }
                self.run_disk(n, JobKind::Commit)
            }
            "rollback" => {
                self.step(Step::Advance(1))?;
                self.step(Step::Timer(n))?;
                self.entries_background()?;
                self.run_disk(n, JobKind::Rollback)?;
                self.run_future(n)?;
                // Its error waits in the gate like a reply. The model has no ticket for it, and
                // its schedule only rolls back when this check is the next thing and passes.
                let key = owner_key(ACTOR);
                if let Some(id) = self.flight_of(
                    n,
                    |_, op| matches!(op, Operation::Get { key: k } if *k == key),
                ) {
                    self.answer_flight(id)?;
                }
                Ok(())
            }
            "wakeStale" => {
                let entry = run.keys.get(&d.id).cloned().ok_or("an entry with no key")?;
                self.step(Step::WakeArrives {
                    node: n,
                    actor: entry_actor(),
                    entry,
                })?;
                self.entries_background()?;
                self.run_disk(n, JobKind::Library)?;
                self.run_disk(n, JobKind::Commit)
            }
            "capture" => self.run_disk(n, JobKind::Capture),
            // The core sent this as soon as the ticket was ready.
            "checkStart" | "init" => self.entries_background(),
            "checkRead" => {
                let key = owner_key(ACTOR);
                let id = self
                    .flight_of(
                        n,
                        |_, op| matches!(op, Operation::Get { key: k } if *k == key),
                    )
                    .ok_or("no check is out")?;
                self.step(Step::Apply(id))
            }
            "checkResponse" => {
                let key = owner_key(ACTOR);
                let id = self
                    .flight_of(
                        n,
                        |_, op| matches!(op, Operation::Get { key: k } if *k == key),
                    )
                    .ok_or("no check is out")?;
                self.step(Step::Deliver(id))?;
                self.entries_background()
            }
            "crash" => {
                let gone: Vec<IoId> = self
                    .operations()
                    .filter(|(id, _, _)| id.process().node == n && !matches!(id, IoId::Timers(_)))
                    .filter(|(id, op, _)| {
                        !(matches!(id, IoId::Storage(_)) && matches!(op, Operation::Put { .. }))
                    })
                    .map(|(id, _, _)| id)
                    .collect();
                self.step(Step::Crash(n))?;
                for id in gone {
                    self.io.remove(&id);
                }
                // Reads that entries and deletes leave behind stay, as they can still land.
                self.step(Step::Boot(n))?;
                self.entries_background()
            }
            "putLand" | "delLand" | "putLost" | "delLost" => {
                let key = run.keys.get(&d.id).cloned().ok_or("an entry with no key")?;
                let delete = d.name.starts_with("del");
                let flight = self
                    .operations()
                    .find(|(i, op, _)| {
                        matches!(i, IoId::Timers(_))
                            && op.key() == key
                            && matches!(op, Operation::Delete { .. }) == delete
                    })
                    .map(|(i, _, _)| i)
                    .ok_or_else(|| format!("no request for {key} is out"))?;
                if d.name.ends_with("Lost") {
                    self.step(Step::Drop(flight))
                } else if delete {
                    self.answer_flight(flight)
                } else {
                    // The run hears of it at its commit, so a rollback can still come first.
                    self.step(Step::Apply(flight))
                }
            }
            "lateLand" | "lateLost" => {
                let folder = format!("/e{}/", d.e);
                let flight = self
                    .operations()
                    .find(|(i, op, _)| {
                        matches!(i, IoId::Storage(_))
                            && matches!(op, Operation::Put { .. })
                            && op.key().contains(&folder)
                    })
                    .map(|(i, _, _)| i)
                    .ok_or_else(|| format!("no file of epoch {} is out", d.e))?;
                if d.name == "lateLost" {
                    self.step(Step::Drop(flight))
                } else {
                    self.step(Step::Apply(flight))?;
                    self.io.remove(&flight);
                    Ok(())
                }
            }
            other => Err(format!("unknown model step {other}")),
        }
    }
    fn entries_compare(&self, run: &EntryRun, s: &EntryState) -> Result {
        equal("clock", self.wall_now() / ENTRY_TICK_MS, s.clock)?;
        // The bucket.
        let keys: std::collections::BTreeSet<String> = s
            .bucket
            .iter()
            .map(|id| {
                run.keys
                    .get(id)
                    .cloned()
                    .unwrap_or_else(|| format!("no key for {id}"))
            })
            .collect();
        let real: std::collections::BTreeSet<String> = self.wake_entries().into_iter().collect();
        equal("bucket", real, keys)?;
        // What a restore returns.
        let latest = s
            .store
            .iter()
            .filter(|(_, v)| v.snap)
            .map(|(e, _)| *e)
            .max()
            .unwrap_or(0);
        let table = &s.store[&latest].table;
        let image = self.restorable_timers(ACTOR).cloned().unwrap_or_default();
        let rows: BTreeMap<String, u64> = image
            .rows
            .iter()
            .map(|r| (r.name.clone(), r.deadline_ms))
            .collect();
        equal("restorable timers", rows, model_timers(table))?;
        equal(
            "restorable current",
            image.current,
            table_current(run, table),
        )?;
        // Replies.
        for op in &s.released {
            if self.audit.call(*op).is_some()
                && self.audit.call(*op).and_then(super::Call::ended) != Some(Ended::Reply)
            {
                return Err(format!("released: change {op} has no reply"));
            }
        }
        // Each node.
        for (n, inst) in &s.insts {
            let activation = self.nodes.get(n).and_then(|h| h.node.activation(ACTOR));
            match inst.phase.as_str() {
                "none" => equal(&format!("node {n} phase"), activation.is_none(), true)?,
                _ => {
                    equal(&format!("node {n} phase"), activation.is_some(), true)?;
                    equal(
                        &format!("node {n} epoch"),
                        activation.map(|a| a.epoch),
                        Some(inst.epoch),
                    )?;
                }
            }
            if inst.phase == "active" {
                let h = self.nodes.get(n).ok_or("node down")?;
                let slot = h.local.slot(ACTOR)?;
                let saved = slot.call(true, |txn| txn.timers());
                let table = inst.local.last().ok_or("no local table")?;
                let open = h
                    .node
                    .engine()
                    .and_then(|e| e.execution().view(ACTOR))
                    .is_some_and(|v| v.run_open);
                // An open transaction holds what no saved state does yet.
                if !open {
                    let rows: BTreeMap<String, u64> = saved?
                        .into_iter()
                        .map(|r| (r.name, r.deadline_ms))
                        .collect();
                    equal(&format!("node {n} timers"), rows, model_timers(table))?;
                }
                let view = h.node.engine().and_then(|e| e.execution().view(ACTOR));
                let held = view.map_or(0, |v| {
                    v.tickets
                        .iter()
                        .filter(|t| !run.rollbacks.contains(t))
                        .count()
                });
                let model_held = inst
                    .gate
                    .iter()
                    .chain(&inst.batch)
                    .filter(|t| t.op != 0 && self.audit.call(t.op).is_some())
                    .count();
                equal(&format!("node {n} tickets"), held, model_held)?;
            }
        }
        let _ = (s.owner, s.epoch);
        Ok(())
    }
}

fn model_timers(table: &EntryTable) -> BTreeMap<String, u64> {
    table
        .timers
        .iter()
        .filter(|(_, d)| **d != 0)
        .map(|(k, d)| (timer_name(*k), d * ENTRY_TICK_MS))
        .collect()
}
fn table_current(run: &EntryRun, table: &EntryTable) -> Option<String> {
    (table.current != 0).then(|| {
        run.keys
            .get(&table.current)
            .cloned()
            .unwrap_or_else(|| format!("no key for {}", table.current))
    })
}

/// Follow one `timer_entries_mbt` trace. Returns how many states were compared.
pub fn drive_entries(c: &mut Cluster, data: &str) -> Result<usize> {
    let trace: itf::Trace<EntryFrame> =
        itf::trace_from_str(data).map_err(|e| format!("invalid ITF: {e}"))?;
    let frames: Vec<EntryFrame> = trace.states.into_iter().map(|s| s.value).collect();
    if frames.first().is_none_or(|f| f.driver.name != "init") {
        return Err("expected a trace of timer_entries_mbt.qnt".into());
    }
    let mut run = EntryRun::default();
    let mut programs: BTreeMap<u64, Vec<Op>> = BTreeMap::new();
    for frame in &frames {
        let d = &frame.driver;
        match d.name.as_str() {
            "setTimer" => {
                run.next_setting += 1;
                programs.insert(
                    d.op,
                    vec![Op::SetTimer {
                        name: timer_name(d.k),
                        deadline_ms: d.d * ENTRY_TICK_MS,
                        retries: 0,
                        setting: run.next_setting,
                        fail: 0,
                        then: vec![],
                    }],
                );
            }
            "cancelTimer" => {
                programs.insert(
                    d.op,
                    vec![Op::CancelTimer {
                        name: timer_name(d.k),
                    }],
                );
            }
            "rollback" => {
                run.rollbacks.insert(d.op);
            }
            _ => {}
        }
    }
    c.step(Step::Configure(Tuning::MODEL))?;
    c.step(Step::UseEngine(ExecTuning::default()))?;
    for node in NODES {
        c.step(Step::Boot(node))?;
    }
    c.entries_background()?;
    let mut compared = 0;
    for (i, frame) in frames.iter().enumerate().skip(1) {
        let d = &frame.driver;
        if d.name == "end" {
            break;
        }
        c.entries_step(&mut run, d, &programs)
            .map_err(|e| format!("ITF state {i}, {d:?}: {e}"))?;
        if frames.get(i + 1).is_some_and(|next| !next.driver.forced) {
            c.entries_compare(&run, &frame.s)
                .map_err(|e| format!("ITF state {i}, {d:?}: {e}"))?;
            compared += 1;
        }
    }
    Ok(compared)
}

// ---- A walk for journals ----

/// Chooses what happens next on one actor and three nodes, inside Model 2's bounds, from what the
/// cluster can do. It reads nothing of the model.
pub(super) struct EntryTour {
    run: EntryRun,
    programs: BTreeMap<u64, Vec<Op>>,
    clock: u64,
    claims: u64,
    ops: u64,
    next_entry: u64,
    woken: std::collections::BTreeSet<(u64, String)>,
    done: bool,
}
const MAX_CLAIMS: u64 = 4;
const MAX_OPS: u64 = 6;
const MAX_IDS: u64 = 6;
const MAX_CLOCK: u64 = 3;
impl EntryTour {
    pub(super) fn new(c: &mut Cluster) -> Result<Self> {
        c.step(Step::Configure(Tuning::MODEL))?;
        c.step(Step::UseEngine(ExecTuning::default()))?;
        for node in NODES {
            c.step(Step::Boot(node))?;
        }
        c.entries_background()?;
        Ok(Self {
            run: EntryRun::default(),
            programs: BTreeMap::new(),
            clock: 0,
            claims: 0,
            ops: 0,
            next_entry: 1,
            woken: std::collections::BTreeSet::new(),
            done: false,
        })
    }
    fn driver(name: &str, n: u64) -> EntryDriver {
        EntryDriver {
            name: name.to_owned(),
            n,
            k: 0,
            d: 0,
            id: 0,
            op: 0,
            e: 0,
            forced: false,
        }
    }
    fn do_step(&mut self, c: &mut Cluster, d: &EntryDriver) -> Result {
        c.entries_step(&mut self.run, d, &self.programs)
            .map_err(|e| format!("{d:?}: {e}"))
    }
    /// A change that may have taken a name.
    fn after_change(&mut self) {
        if self.run.keys.contains_key(&self.next_entry) {
            self.next_entry += 1;
        }
    }
    /// One move: what Rust started by itself comes first, and then one seeded choice.
    pub(super) fn step(&mut self, c: &mut Cluster, rng: &mut super::Schedule) -> Result {
        if self.done {
            return Ok(());
        }
        // What Rust has already begun has to be taken as its own step.
        for n in NODES {
            let view = c.engine(n).and_then(|e| e.execution().view(ACTOR));
            let Some(view) = view else {
                continue;
            };
            let library = c
                .outstanding(n)
                .jobs
                .iter()
                .any(|w| c.job_kind(n, *w) == Some(JobKind::Library));
            if view.running_timer && !c.outstanding(n).tasks.is_empty() || library {
                if self.ops >= MAX_OPS || self.next_entry > MAX_IDS {
                    self.done = true;
                    return Ok(());
                }
                self.ops += 1;
                let mut d = Self::driver(if library { "reconcile" } else { "fire" }, n);
                d.id = self.next_entry;
                self.do_step(c, &d)?;
                self.after_change();
                return Ok(());
            }
        }
        let mut options: Vec<EntryDriver> = vec![];
        for n in NODES {
            let core = c
                .engine(n)
                .map(temperd_execution::engine::Engine::execution);
            let view = core.and_then(|e| e.view(ACTOR));
            let held = c.activation(n, ACTOR).is_some();
            if !held
                && self.claims < MAX_CLAIMS
                && view.as_ref().is_none_or(|v| v.stage == Stage::Waiting)
            {
                options.push(Self::driver("claim", n));
            }
            let Some(view) = view else {
                continue;
            };
            if view.stage == Stage::Restoring {
                options.push(Self::driver("restore", n));
                continue;
            }
            let file = c.flight_of(n, |id, op| {
                matches!(id, IoId::Storage(_)) && matches!(op, Operation::Put { .. })
            });
            if file.is_some() && held {
                let first = c.status(n, ACTOR).durable_txid == 0;
                options.push(Self::driver(
                    if first { "snapshotLand" } else { "uploadLand" },
                    n,
                ));
            }
            if c.outstanding(n)
                .jobs
                .iter()
                .any(|w| c.job_kind(n, *w) == Some(JobKind::Capture))
                && file.is_none()
                && c.status(n, ACTOR).durable_txid > 0
            {
                options.push(Self::driver("capture", n));
            }
            let check = c.flight_of(n, |id, op| {
                matches!(id, IoId::Core(_))
                    && matches!(op, Operation::Get { key } if key.ends_with("/owner.json"))
            });
            if let Some(check) = check {
                let applied = c.operations().any(|(i, _, done)| i == check && done);
                options.push(Self::driver(
                    if applied {
                        "checkResponse"
                    } else {
                        "checkRead"
                    },
                    n,
                ));
            }
            if view.stage == Stage::Ready && !view.run_open && self.ops < MAX_OPS {
                let mut set = Self::driver("setTimer", n);
                set.k = 1 + rng.choose(2) as u64;
                set.d = 1 + rng.choose(3) as u64;
                set.id = self.next_entry;
                options.push(set);
                let mut cancel = Self::driver("cancelTimer", n);
                cancel.k = 1 + rng.choose(2) as u64;
                cancel.id = self.next_entry;
                let has = c
                    .nodes
                    .get(&n)
                    .and_then(|h| h.local.slot(ACTOR).ok())
                    .and_then(|s| s.call(true, |t| t.timer(&timer_name(cancel.k))).ok())
                    .flatten()
                    .is_some();
                if has {
                    options.push(cancel);
                }
            }
            if view.stage == Stage::Ready && !view.run_open {
                for key in c.wake_entries() {
                    let id = self
                        .run
                        .keys
                        .iter()
                        .find(|(_, k)| **k == key)
                        .map(|(id, _)| *id);
                    let current = c
                        .engine(n)
                        .and_then(|e| e.timers().current(ACTOR))
                        .map(temperd_timers::names::entry_key);
                    let due = super::timers_audit::parse_wake_key(&key)
                        .is_some_and(|(_, minute)| minute <= c.wall_now());
                    if let Some(id) = id
                        && due
                        && current.as_deref() != Some(key.as_str())
                        && !self.woken.contains(&(n, key.clone()))
                    {
                        let mut wake = Self::driver("wakeStale", n);
                        wake.id = id;
                        options.push(wake);
                    }
                }
            }
            if view.holding_entry
                || c.outstanding(n)
                    .jobs
                    .iter()
                    .any(|w| c.job_kind(n, *w) == Some(JobKind::Commit))
            {
                // The commit goes once its entry is in the bucket, or at once if it needs none.
                let key = c
                    .nodes
                    .get(&n)
                    .and_then(|h| h.exec.any_taken().map(ToOwned::to_owned));
                let stored = key.as_ref().is_none_or(|k| c.wake_entries().contains(k));
                if stored {
                    let mut commit = Self::driver("commit", n);
                    commit.id = key
                        .and_then(|k| {
                            self.run
                                .keys
                                .iter()
                                .find(|(_, v)| **v == k)
                                .map(|(id, _)| *id)
                        })
                        .unwrap_or(0);
                    options.push(commit);
                }
            }
        }
        // The network.
        let flying: Vec<(u64, bool)> = c
            .operations()
            .filter(|(id, op, done)| {
                matches!(id, IoId::Timers(_)) && !done && !op.key().ends_with("scanner.json")
            })
            .filter_map(|(_, op, _)| {
                let id = self
                    .run
                    .keys
                    .iter()
                    .find(|(_, k)| k.as_str() == op.key())?
                    .0;
                Some((*id, matches!(op, Operation::Delete { .. })))
            })
            .collect();
        for (id, delete) in flying {
            let mut land = Self::driver(if delete { "delLand" } else { "putLand" }, 0);
            land.id = id;
            options.push(land);
        }
        let quiet = NODES.into_iter().all(|n| {
            let view = c.engine(n).and_then(|e| e.execution().view(ACTOR));
            view.is_none_or(|v| !v.run_open && v.stage != Stage::Restoring)
                && c.flight_of(n, |id, op| {
                    matches!(id, IoId::Storage(_) | IoId::Timers(_))
                        || (matches!(id, IoId::Core(_)) && op.key().ends_with("owner.json"))
                })
                .is_none()
        });
        if quiet && self.clock < MAX_CLOCK {
            options.push(Self::driver("tick", 0));
        }
        if rng.choose(20) == 0 {
            let n = NODES[rng.choose(NODES.len())];
            if c.activation(n, ACTOR).is_some() {
                options.push(Self::driver("crash", n));
            }
        }
        if options.is_empty() {
            self.done = true;
            return Ok(());
        }
        let d = options[rng.choose(options.len())].clone();
        match d.name.as_str() {
            "claim" => self.claims += 1,
            "setTimer" => {
                self.ops += 1;
                self.programs.insert(
                    self.ops + 100,
                    vec![Op::SetTimer {
                        name: timer_name(d.k),
                        deadline_ms: d.d * ENTRY_TICK_MS,
                        retries: 0,
                        setting: self.ops,
                        fail: 0,
                        then: vec![],
                    }],
                );
            }
            "cancelTimer" => {
                self.ops += 1;
                self.programs.insert(
                    self.ops + 100,
                    vec![Op::CancelTimer {
                        name: timer_name(d.k),
                    }],
                );
            }
            "wakeStale" => {
                let key = self.run.keys.get(&d.id).cloned().unwrap_or_default();
                self.woken.insert((d.n, key));
            }
            "tick" => self.clock += 1,
            _ => {}
        }
        let mut d = d;
        if matches!(d.name.as_str(), "setTimer" | "cancelTimer") {
            d.op = self.ops + 100;
        }
        self.do_step(c, &d)?;
        if d.name == "tick" {
            c.journal_tick(self.clock);
        }
        self.after_change();
        Ok(())
    }
}
