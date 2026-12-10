//! Record facts from a real run of the engine for `models/execution_observations.qnt` and
//! `models/execution_flow_observations.qnt`. Model expectations never enter this path: a
//! fact comes from what the engine put out, what the executor reported, what the bucket
//! did, or the engine's own view of an actor.
//!
//! Message IDs follow the same scheme as the model-based driver: each attempt to send a
//! model's message has its own ID, `message * 100 + attempt`, and every log entry a run
//! reads back names the message that wrote it.
use super::exec::{Op, SimActor};
use super::{Cluster, IoId, Operation, Response, Step, Tuning, owns};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use temperd_execution::core::Stage;
use temperd_execution::engine::{Done, Output, Work};
use temperd_execution::{Outcome, RefuseReason, RunResult};
use temperd_ownership::{Effect, Owner, OwnerLookup, owner_key};
use temperd_storage::names::parse_key;
use temperd_storage::node::Notice;

type Result<T = ()> = std::result::Result<T, String>;

pub(super) const ATTEMPTS: u64 = 100;
const fn model_id(id: u64) -> u64 {
    id / ATTEMPTS
}
fn actor_number(actor: &str) -> Result<u64> {
    actor
        .strip_prefix('a')
        .and_then(|n| n.parse().ok())
        .ok_or_else(|| format!("{actor} is outside the models"))
}
fn view_of(log: &[u64]) -> Vec<u64> {
    log.iter().map(|id| model_id(*id)).collect()
}

#[derive(Debug, Serialize)]
pub struct ExecutionJournal {
    format: &'static str,
    steps: usize,
    observations: Vec<Record>,
    #[serde(skip)]
    seen: BTreeMap<(u64, String), Seen>,
    /// What each message's attempt does, by its ID.
    #[serde(skip)]
    programs: BTreeMap<u64, Vec<Op>>,
    /// The model's message behind each message a handler sends.
    #[serde(skip)]
    senders: BTreeMap<u64, u64>,
    /// Files whose landing the journal reports: first files and all others but final ones.
    #[serde(skip)]
    files: BTreeMap<(u64, String, u64, u64), FileKind>,
    /// Capture work the models see, by node and work.
    #[serde(skip)]
    captures: BTreeSet<(u64, u64)>,
    /// Files whose landing has been reported.
    #[serde(skip)]
    landed: BTreeSet<(String, u64, u64)>,
    /// The result reaching the engine in this step was a commit.
    #[serde(skip)]
    committed: bool,
}
#[derive(Debug, Serialize)]
struct Record {
    step: usize,
    node: u64,
    #[serde(flatten)]
    fact: Fact,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FileKind {
    Normal,
    Final,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Phase {
    #[default]
    None,
    Running,
    Awaiting,
}
/// What the journal has said so far about one actor on one node.
#[derive(Debug, Default)]
struct Seen {
    stage: Option<Stage>,
    phase: Phase,
    /// Rust's ID for the running message.
    running: u64,
    /// This activation was fenced, and work it left may still be out.
    leftover: bool,
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Fact {
    Receive {
        msg: u64,
        attempt: u64,
        write: bool,
        send: bool,
        refused: bool,
    },
    BeginLoad {
        a: u64,
    },
    ClaimStored {
        a: u64,
        epoch: u64,
    },
    /// The last page of the listing that fixes what a restore will hold.
    ListRead {
        a: u64,
    },
    ClaimWon {
        a: u64,
        epoch: u64,
    },
    Routed {
        a: u64,
    },
    Restored {
        a: u64,
        view: Vec<u64>,
    },
    SnapshotLand {
        a: u64,
    },
    Built {
        a: u64,
    },
    Rebuilt {
        a: u64,
    },
    BuildFailed {
        a: u64,
    },
    Start {
        a: u64,
        msg: u64,
    },
    Write {
        a: u64,
    },
    Send {
        a: u64,
    },
    AwaitStart {
        a: u64,
    },
    AwaitEnd {
        a: u64,
    },
    BlockStart {
        a: u64,
    },
    BlockEnd {
        a: u64,
    },
    Deadline {
        a: u64,
    },
    CancelTaken {
        a: u64,
    },
    ReturnOk {
        a: u64,
    },
    ReturnFail {
        a: u64,
    },
    Commit {
        a: u64,
        msg: u64,
        view: Vec<u64>,
    },
    Rollback {
        a: u64,
        msg: u64,
    },
    CaptureStart {
        a: u64,
    },
    CaptureDone {
        a: u64,
    },
    Compact {
        a: u64,
    },
    UploadLand {
        a: u64,
    },
    CheckStart {
        a: u64,
        msgs: Vec<u64>,
    },
    CheckRead {
        a: u64,
        passed: bool,
    },
    CheckResponse {
        a: u64,
        passed: bool,
    },
    Reply {
        msg: u64,
        outcome: &'static str,
    },
    Deliver {
        msg: u64,
    },
    CloseStart {
        a: u64,
    },
    CloseFinish {
        a: u64,
    },
    LeftoverGone {
        a: u64,
    },
    NoRoom {
        a: u64,
    },
    Refused {
        msg: u64,
    },
    Unload {
        a: u64,
    },
    LeaseStop,
    Crash,
    Shutdown,
}

impl ExecutionJournal {
    pub(super) fn new() -> Self {
        Self {
            format: "temperd-execution-observations-v1",
            steps: 0,
            observations: vec![],
            seen: BTreeMap::new(),
            programs: BTreeMap::new(),
            senders: BTreeMap::new(),
            files: BTreeMap::new(),
            captures: BTreeSet::new(),
            landed: BTreeSet::new(),
            committed: false,
        }
    }
    fn add(&mut self, node: u64, fact: Fact) {
        self.observations.push(Record {
            step: self.steps,
            node,
            fact,
        });
    }
    fn seen(&mut self, node: u64, actor: &str) -> &mut Seen {
        self.seen.entry((node, actor.to_owned())).or_default()
    }
    pub(super) fn record_step<A: SimActor>(&mut self, c: &mut Cluster<A>, step: &Step) -> Result {
        self.steps = c.trace.len() + 1;
        self.run_step(c, step)
            .map_err(|e| format!("step {} {step:?}: {e}", self.steps))
    }

    // ---- One step ----

    fn run_step<A: SimActor>(&mut self, c: &mut Cluster<A>, step: &Step) -> Result {
        // What a step means, read before it changes anything.
        let answering_check = match step {
            Step::Deliver(id) => Self::answers_check(c, *id),
            _ => false,
        };
        match step {
            Step::Report(n, work) => self.before_report(c, *n, *work)?,
            Step::Block(n, work) => {
                if let Some(a) = Self::handler_actor(c, *n, *work) {
                    self.add(
                        *n,
                        Fact::BlockStart {
                            a: actor_number(&a)?,
                        },
                    );
                }
            }
            Step::Unblock(n, work) => {
                if let Some(a) = Self::handler_actor(c, *n, *work) {
                    self.add(
                        *n,
                        Fact::BlockEnd {
                            a: actor_number(&a)?,
                        },
                    );
                }
            }
            Step::Wake(n, work) => {
                if let Some(a) = Self::handler_actor(c, *n, *work) {
                    self.seen(*n, &a).phase = Phase::Running;
                    self.add(
                        *n,
                        Fact::AwaitEnd {
                            a: actor_number(&a)?,
                        },
                    );
                }
            }
            Step::Shutdown(n) => self.add(*n, Fact::Shutdown),
            Step::Crash(n) => {
                self.seen.retain(|(node, _), _| node != n);
                self.add(*n, Fact::Crash);
            }
            Step::Receive { id, program, .. } => {
                self.programs.insert(*id, program.clone());
                for op in program {
                    if let Op::Send { id: out, .. } = op {
                        self.senders.insert(*out, model_id(*id));
                    }
                }
            }
            _ => {}
        }

        c.engine_log = Some(vec![]);
        let result = c.apply_step(step.clone());
        let outputs = c.engine_log.take().unwrap_or_default();
        result?;

        match step {
            Step::Receive { node, id, .. } => self.received(*node, *id, &outputs)?,
            Step::Poll(n, work) => self.polled(c, *n, *work)?,
            Step::Work(n, work) => self.worked(c, *n, *work)?,
            Step::Apply(id) => self.applied(c, *id)?,
            _ => {}
        }
        for (node, output) in &outputs {
            self.output(c, *node, output, answering_check)?;
        }
        self.look_at_views(c)
    }

    fn handler_actor<A: SimActor>(c: &Cluster<A>, n: u64, work: u64) -> Option<String> {
        c.task_message(n, work)?;
        c.task_actor(n, work)
    }
    fn answers_check<A: SimActor>(c: &Cluster<A>, id: IoId) -> bool {
        let IoId::Core(req) = id else {
            return false;
        };
        c.is_current(id)
            && c.nodes.get(&id.process().node).is_some_and(|h| {
                matches!(
                    h.node.ownership().owner_lookup(req),
                    Some(OwnerLookup::Check(..))
                )
            })
    }

    fn received(&mut self, node: u64, id: u64, outputs: &[(u64, Output)]) -> Result {
        let program = self.programs.get(&id).cloned().unwrap_or_default();
        let refused = outputs
            .iter()
            .any(|(_, o)| matches!(o, Output::Refuse { message, .. } if *message == id));
        let writes = program
            .iter()
            .any(|op| matches!(op, Op::Write | Op::WriteBlob | Op::WriteLog));
        let sends = program.iter().any(|op| matches!(op, Op::Send { .. }));
        self.add(
            node,
            Fact::Receive {
                msg: model_id(id),
                attempt: id % ATTEMPTS,
                write: writes,
                send: sends,
                refused,
            },
        );
        Ok(())
    }
    fn polled<A: SimActor>(&mut self, c: &Cluster<A>, n: u64, work: u64) -> Result {
        // Still there after a poll, so it stopped at an outside call.
        if let Some(actor) = Self::handler_actor(c, n, work) {
            self.seen(n, &actor).phase = Phase::Awaiting;
            self.add(
                n,
                Fact::AwaitStart {
                    a: actor_number(&actor)?,
                },
            );
        }
        Ok(())
    }
    /// The capture's second part fixes what it will copy.
    fn worked<A: SimActor>(&mut self, c: &Cluster<A>, n: u64, work: u64) -> Result {
        if self.captures.contains(&(n, work))
            && let Some((2, activation)) = c.capture_part(n, work)
        {
            let current = c
                .engine(n)
                .and_then(|e| e.execution().view(&activation.actor))
                .is_some_and(|v| v.activation.as_ref() == Some(activation));
            if current {
                self.add(
                    n,
                    Fact::CaptureStart {
                        a: actor_number(&activation.actor)?,
                    },
                );
            } else {
                self.captures.remove(&(n, work));
            }
        }
        Ok(())
    }
    fn before_report<A: SimActor>(&mut self, c: &Cluster<A>, n: u64, work: u64) -> Result {
        let Some(done) = c.next_report(n, work) else {
            return Ok(());
        };
        self.committed = matches!(done, Done::Committed { .. });
        let actor = c.work_actor(n, work);
        let view = actor
            .as_deref()
            .and_then(|a| c.engine(n)?.execution().view(a));
        match done {
            Done::Built { activation, .. } | Done::BuildFailed { activation, .. } => {
                let Some(view) = view.filter(|v| v.activation.as_ref() == Some(activation)) else {
                    return Ok(());
                };
                let a = actor_number(&activation.actor)?;
                match (done, view.stage) {
                    (Done::BuildFailed { .. }, _) => {
                        self.seen(n, &activation.actor).stage = Some(Stage::Closing);
                        self.add(n, Fact::BuildFailed { a });
                    }
                    (_, Stage::Building) => self.add(n, Fact::Built { a }),
                    (_, Stage::Rebuilding) => self.add(n, Fact::Rebuilt { a }),
                    _ => {}
                }
            }
            Done::Returned { result, .. } => {
                let Some(actor) = actor else {
                    return Ok(());
                };
                let running = self.seen(n, &actor).running;
                // A fenced handler's end is not this activation's.
                if view.and_then(|v| v.running) != Some(running) {
                    return Ok(());
                }
                let a = actor_number(&actor)?;
                match result {
                    RunResult::Ok(_) => {
                        let program = self.programs.get(&running).cloned().unwrap_or_default();
                        for op in &program {
                            match op {
                                Op::WriteBlob | Op::WriteLog => self.add(n, Fact::Write { a }),
                                Op::Send { .. } => self.add(n, Fact::Send { a }),
                                _ => {}
                            }
                        }
                        self.add(n, Fact::ReturnOk { a });
                    }
                    RunResult::Err(_) | RunResult::Panicked(_) => {
                        self.add(n, Fact::ReturnFail { a });
                    }
                    RunResult::NothingDue => {}
                    RunResult::Cancelled => {
                        if self.seen(n, &actor).phase != Phase::Awaiting {
                            self.add(n, Fact::AwaitStart { a });
                        }
                        self.add(n, Fact::CancelTaken { a });
                    }
                }
                self.seen(n, &actor).phase = Phase::None;
            }
            Done::CaptureBuilt { activation, .. } | Done::NoFile { activation, .. } => {
                if self.captures.remove(&(n, work))
                    && view.is_some_and(|v| v.activation.as_ref() == Some(activation))
                {
                    self.add(
                        n,
                        Fact::CaptureDone {
                            a: actor_number(&activation.actor)?,
                        },
                    );
                }
            }
            Done::Compacted { activation, ok, .. }
                if *ok && view.is_some_and(|v| v.activation.as_ref() == Some(activation)) =>
            {
                self.add(
                    n,
                    Fact::Compact {
                        a: actor_number(&activation.actor)?,
                    },
                );
            }
            _ => {}
        }
        Ok(())
    }
    /// What the bucket did, at the moment it did it.
    fn applied<A: SimActor>(&mut self, c: &Cluster<A>, id: IoId) -> Result {
        let f = c.io.get(&id).ok_or("unknown request")?;
        let r = f.result.as_ref().ok_or("missing store result")?;
        let n = id.process().node;
        if !c.is_current(id) {
            return Ok(());
        }
        match (id, &f.op, r) {
            (IoId::Core(req), Operation::Get { .. }, _) => {
                let host = c.nodes.get(&n).ok_or("node not booted")?;
                if let Some(OwnerLookup::Check(a, _)) = host.node.ownership().owner_lookup(req) {
                    self.add(
                        n,
                        Fact::CheckRead {
                            a: actor_number(&a.actor)?,
                            passed: owns(a, r),
                        },
                    );
                }
            }
            (IoId::Core(_), Operation::Put { key, bytes, .. }, Response::Stored { .. }) => {
                let Some(actor) = key
                    .strip_suffix("/owner.json")
                    .and_then(|k| k.strip_prefix("actors/"))
                else {
                    return Ok(());
                };
                debug_assert_eq!(*key, owner_key(actor));
                let o: Owner = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
                if let Some(holder) = o.holder {
                    self.add(
                        holder.node,
                        Fact::ClaimStored {
                            a: actor_number(actor)?,
                            epoch: o.epoch,
                        },
                    );
                }
            }
            (IoId::Storage(_), Operation::List { prefix, .. }, Response::Listed { next, .. }) => {
                let actor = prefix
                    .strip_prefix("actors/")
                    .and_then(|k| k.split('/').next())
                    .ok_or("a listing outside an actor")?;
                if next.is_none() {
                    self.add(
                        n,
                        Fact::ListRead {
                            a: actor_number(actor)?,
                        },
                    );
                }
            }
            (IoId::Storage(_), Operation::Put { key, .. }, Response::Stored { .. }) => {
                let actor = key
                    .strip_prefix("actors/")
                    .and_then(|k| k.split('/').next())
                    .ok_or("an upload with no actor")?
                    .to_owned();
                let name = parse_key(&actor, key).ok_or("an upload with no file name")?;
                let current = c
                    .engine(n)
                    .and_then(|e| e.execution().view(&actor))
                    .and_then(|v| v.activation)
                    .is_some_and(|a| a.epoch == name.epoch);
                if !current || !self.landed.insert((actor.clone(), name.epoch, name.txid)) {
                    return Ok(());
                }
                let a = actor_number(&actor)?;
                // An install sends the first file. Every other file comes from a capture.
                if name.txid == 1 {
                    self.add(n, Fact::SnapshotLand { a });
                } else if self.files.get(&(n, actor, name.epoch, name.txid))
                    == Some(&FileKind::Normal)
                {
                    self.add(n, Fact::UploadLand { a });
                }
            }
            _ => {}
        }
        Ok(())
    }

    // ---- What the engine put out ----

    fn output<A: SimActor>(
        &mut self,
        c: &Cluster<A>,
        n: u64,
        output: &Output,
        answering_check: bool,
    ) -> Result {
        match output {
            // Messaging's journal holds these. The lower models have no such step to compare.
            Output::GaveUp { .. } | Output::StartEnded { .. } => {}
            Output::Send(id, _) => {
                if let IoId::Core(req) = id
                    && let Some(host) = c.nodes.get(&n)
                    && let Some(OwnerLookup::Check(a, batch)) =
                        host.node.ownership().owner_lookup(*req)
                {
                    let msgs = batch
                        .iter()
                        .map(|t| c.ticket_message(n, *t))
                        .collect::<Result<Vec<Option<u64>>>>()?
                        .into_iter()
                        .flatten()
                        .map(model_id)
                        .collect();
                    self.add(
                        n,
                        Fact::CheckStart {
                            a: actor_number(&a.actor)?,
                            msgs,
                        },
                    );
                }
            }
            Output::Work(work) => self.work(c, n, work)?,
            Output::Held {
                activation,
                message,
                ..
            } => {
                let a = actor_number(&activation.actor)?;
                // A run with no caller is outside these models.
                let Some(message) = message else {
                    return Ok(());
                };
                let msg = model_id(*message);
                if self.committed {
                    let log = c
                        .view_of_message(n, *message)
                        .ok_or("a commit with no view")?;
                    self.add(
                        n,
                        Fact::Commit {
                            a,
                            msg,
                            view: view_of(&log),
                        },
                    );
                } else {
                    self.add(n, Fact::Rollback { a, msg });
                }
            }
            Output::Reply { message, outcome } => self.add(
                n,
                Fact::Reply {
                    msg: model_id(*message),
                    outcome: match outcome {
                        Outcome::Ok(_) => "ok",
                        Outcome::HandlerError(_) => "handler_error",
                        Outcome::Unknown(_) => "unknown",
                    },
                },
            ),
            Output::Deliver { message, .. } => {
                let msg = self
                    .senders
                    .get(&message.id)
                    .copied()
                    .ok_or_else(|| format!("message {} has no known sender", message.id))?;
                self.add(n, Fact::Deliver { msg });
            }
            Output::Refuse { message, reason } => {
                // A timer that also finds the lease gone refuses first and stops after, but
                // observers hear of the stop first. Either way the sender hears a refusal.
                let stopping = self
                    .observations
                    .iter()
                    .rev()
                    .take_while(|r| r.step == self.steps)
                    .any(|r| matches!(r.fact, Fact::LeaseStop));
                if *reason == RefuseReason::AtCapacity
                    && !stopping
                    && let Some(actor) = c.audit.call(*message).map(|call| call.actor.clone())
                {
                    let a = actor_number(&actor)?;
                    // One timeout refuses every waiting message of the actor.
                    let repeat = self
                        .observations
                        .iter()
                        .rev()
                        .take_while(|r| r.step == self.steps)
                        .any(|r| matches!(r.fact, Fact::NoRoom { a: x } if x == a));
                    if !repeat {
                        self.add(n, Fact::NoRoom { a });
                    }
                }
                self.add(
                    n,
                    Fact::Refused {
                        msg: model_id(*message),
                    },
                );
            }
            // These models have no timers.
            Output::Wake { .. }
            | Output::WakeRefused { .. }
            | Output::WakeMoved { .. }
            | Output::WakeTaken { .. }
            | Output::EntryTaken { .. }
            | Output::PointerWanted { .. }
            | Output::StartHook { .. }
            | Output::Confirmed { .. }
            | Output::Woke { .. }
            | Output::AtItsCap { .. } => {}
            Output::Owner(effect) => self.owner(n, effect, answering_check)?,
            Output::Notice(notice) => {
                if let Notice::Installed { activation, .. } = notice {
                    let log = c
                        .nodes
                        .get(&n)
                        .and_then(|h| h.views.get(&activation.actor))
                        .ok_or("installed without a database")?;
                    let view = view_of(log);
                    self.add(
                        n,
                        Fact::Restored {
                            a: actor_number(&activation.actor)?,
                            view,
                        },
                    );
                }
            }
        }
        Ok(())
    }
    fn work<A: SimActor>(&mut self, c: &Cluster<A>, n: u64, work: &Work) -> Result {
        match work {
            Work::Start {
                activation,
                message,
                ..
            } => {
                let seen = self.seen(n, &activation.actor);
                seen.phase = Phase::Running;
                seen.running = message.id;
                self.add(
                    n,
                    Fact::Start {
                        a: actor_number(&activation.actor)?,
                        msg: model_id(message.id),
                    },
                );
            }
            Work::Cancel { work } => {
                // A fence ends the handler, and the fence is the fact.
                if let Some(actor) = c.work_actor(n, *work)
                    && let Some(message) = c.task_message(n, *work)
                    && c.engine(n)
                        .and_then(|e| e.execution().view(&actor))
                        .is_some_and(|v| v.running == Some(message) && v.cancelled)
                {
                    self.add(
                        n,
                        Fact::Deadline {
                            a: actor_number(&actor)?,
                        },
                    );
                }
            }
            Work::Capture {
                work,
                activation,
                txid,
                ..
            } => {
                let closing = c
                    .engine(n)
                    .and_then(|e| e.execution().view(&activation.actor))
                    .is_some_and(|v| v.stage == Stage::Closing);
                let kind = if closing {
                    FileKind::Final
                } else {
                    FileKind::Normal
                };
                self.files
                    .insert((n, activation.actor.clone(), activation.epoch, *txid), kind);
                if kind == FileKind::Normal {
                    self.captures.insert((n, *work));
                }
            }
            _ => {}
        }
        Ok(())
    }
    fn owner(&mut self, n: u64, effect: &Effect, answering_check: bool) -> Result {
        match effect {
            Effect::Restore(a) => {
                let seen = self.seen(n, &a.actor);
                seen.stage = Some(Stage::Restoring);
                self.add(
                    n,
                    Fact::ClaimWon {
                        a: actor_number(&a.actor)?,
                        epoch: a.epoch,
                    },
                );
            }
            Effect::Route { actor, .. } => {
                if self.seen(n, actor).stage == Some(Stage::Claiming) {
                    self.seen(n, actor).stage = None;
                    self.add(
                        n,
                        Fact::Routed {
                            a: actor_number(actor)?,
                        },
                    );
                }
            }
            Effect::Release { activation, .. } => self.add(
                n,
                Fact::CheckResponse {
                    a: actor_number(&activation.actor)?,
                    passed: true,
                },
            ),
            Effect::Unload { actor, .. } => {
                let seen = self.seen(n, actor);
                seen.stage = None;
                seen.phase = Phase::None;
                seen.leftover = true;
                let a = actor_number(actor)?;
                // The models know one reason to unload. Any other is a fact they reject.
                self.add(
                    n,
                    if answering_check {
                        Fact::CheckResponse { a, passed: false }
                    } else {
                        Fact::Unload { a }
                    },
                );
            }
            Effect::Stopped(_) => {
                for ((node, _), seen) in &mut self.seen {
                    if *node == n {
                        seen.stage = None;
                        seen.phase = Phase::None;
                        seen.leftover = true;
                    }
                }
                self.add(n, Fact::LeaseStop);
            }
            Effect::Evicted(a) | Effect::HandedOff(a) => {
                self.seen(n, &a.actor).stage = None;
                self.add(
                    n,
                    Fact::CloseFinish {
                        a: actor_number(&a.actor)?,
                    },
                );
            }
            _ => {}
        }
        Ok(())
    }

    // ---- What only a look at the engine shows ----

    fn look_at_views<A: SimActor>(&mut self, c: &Cluster<A>) -> Result {
        let nodes: Vec<u64> = c.nodes.keys().copied().collect();
        for n in nodes {
            let Some(engine) = c.engine(n) else {
                continue;
            };
            let core = engine.execution();
            let mut facts = vec![];
            let seen_actors: Vec<String> = self
                .seen
                .keys()
                .filter(|(node, _)| *node == n)
                .map(|(_, a)| a.clone())
                .collect();
            // Fenced work that has ended, which a reload was waiting on.
            for actor in seen_actors {
                let idle = core.view(&actor).is_none_or(|v| v.in_flight == 0);
                let seen = self.seen(n, &actor);
                if seen.leftover && idle {
                    seen.leftover = false;
                    facts.push(Fact::LeftoverGone {
                        a: actor_number(&actor)?,
                    });
                }
            }
            let actors: Vec<String> = core.actors().map(ToOwned::to_owned).collect();
            for actor in actors {
                let Some(view) = core.view(&actor) else {
                    continue;
                };
                let seen = self.seen(n, &actor);
                let now = view.stage;
                let was = seen.stage;
                if now == Stage::Closing && was != Some(Stage::Closing) {
                    seen.stage = Some(Stage::Closing);
                    facts.push(Fact::CloseStart {
                        a: actor_number(&actor)?,
                    });
                } else if now == Stage::Claiming && was != Some(Stage::Claiming) {
                    seen.stage = Some(Stage::Claiming);
                    facts.push(Fact::BeginLoad {
                        a: actor_number(&actor)?,
                    });
                } else if now != Stage::Closing && now != Stage::Claiming && now != Stage::Waiting {
                    seen.stage = Some(now);
                }
            }
            for fact in facts {
                self.add(n, fact);
            }
        }
        Ok(())
    }
}

// ---- Seeded schedules ----

const NODE: u64 = 1;
const RIVAL: u64 = 2;

/// One attempt at a message whose handler may write, send, wait, or fail.
fn tour_program(rng: &mut super::Schedule, id: u64) -> Vec<Op> {
    let mut ops = vec![];
    if rng.choose(3) == 0 {
        ops.push(Op::Await);
    }
    if rng.choose(2) == 0 {
        ops.extend([Op::WriteBlob, Op::WriteLog]);
    }
    if rng.choose(3) == 0 {
        ops.push(Op::Send {
            to: "outside".into(),
            id: 1_000_000 + id,
        });
    }
    if rng.choose(6) == 0 {
        ops.push(Op::Error);
    }
    ops
}

impl<A: SimActor> Cluster<A> {
    /// The bucket's steps and the executor's for one node, leaving out what never ran.
    fn tour_progress(&self, nodes: &[u64]) -> Vec<Step> {
        let mut steps = vec![];
        for &n in nodes {
            steps.extend(self.executor_steps(n));
        }
        for (id, _, done) in self.operations() {
            if nodes.contains(&id.process().node) && self.is_current(id) {
                steps.push(if done {
                    Step::Deliver(id)
                } else {
                    Step::Apply(id)
                });
            }
        }
        steps
    }
    /// Nothing is out that a jump in time would send again.
    fn tour_quiet(&self, node: u64) -> bool {
        !self
            .operations()
            .any(|(id, _, _)| id.process().node == node && self.is_current(id))
            && self.outstanding(node).tasks.is_empty()
    }
    /// The log's length as the model counts it: two frames for a write, starting over
    /// after a reset. Real frames depend on page layout, and the storms use those.
    fn tour_step(&mut self, step: Step) -> Result {
        if let Step::Work(n, work) = &step
            && let Some(message) = self.commit_message(*n, *work)
            && let Some(view) = self
                .work_actor(*n, *work)
                .and_then(|a| self.engine(*n)?.execution().view(&a))
        {
            let writes = self.program_writes(message);
            self.next_commit_frames = Some(if !writes {
                view.log_frames
            } else if view.log_resettable {
                2
            } else {
                view.log_frames + 2
            });
        }
        self.step(step)
    }
    /// Time passes, and both nodes' timers run.
    fn tour_tick(&mut self, ms: u64) -> Result {
        self.step(Step::Advance(ms))?;
        self.step(Step::Timer(RIVAL))?;
        self.step(Step::Timer(NODE))
    }
    fn tour_restoring(&self) -> bool {
        self.engine(NODE).is_some_and(|e| {
            let core = e.execution();
            core.actors().any(|a| {
                core.view(a)
                    .is_some_and(|v| matches!(v.stage, Stage::Claiming | Stage::Restoring))
            })
        })
    }
    fn tour_epoch(&self, node: u64) -> u64 {
        self.engine(node)
            .map(|e| {
                let core = e.execution();
                core.actors()
                    .filter_map(|a| core.view(a)?.activation.map(|x| x.epoch))
                    .max()
                    .unwrap_or(0)
            })
            .unwrap_or(0)
    }
}

/// A seeded schedule for `models/execution_observations.qnt`, within what that model can
/// express: one node with the model's limits, no failed requests, and a rival that takes
/// an actor all at once.
pub fn execution_tour(c: &mut Cluster, seed: u64) -> Result {
    use super::exec::ExecTuning;
    const STEPS: usize = 500;
    const IDLE_MS: u64 = 30_000;
    let mut rng = super::Schedule::seeded(seed);
    let mut attempts: BTreeMap<u64, u64> = BTreeMap::new();
    let peers_dead = !seed.is_multiple_of(3);
    c.step(Step::Configure(Tuning {
        peers_look_dead: peers_dead,
        ..Tuning::MODEL
    }))?;
    c.step(Step::UseEngine(ExecTuning {
        scanner: false,
        wake_limit: None,
        scan_ms: None,
        entry_limit_ms: None,
        seam: false,
        start_after_snapshot: false,
        waits_for_its_lease: false,
        tell_commits: false,
        mailbox_limit: 2,
        loaded_limit: 2,
        loading_limit: 1,
        room_wait_ms: 1_000,
        room_waiters: 1_024,
        idle_ms: IDLE_MS,
        close_retry_ms: 0,
        hook_limit_ms: 1 << 40,
        log_limit_frames: 3,
    }))?;
    c.boot_until_live(NODE)?;
    c.boot_until_live(RIVAL)?;
    let mut stolen = false;
    if !peers_dead && seed.is_multiple_of(2) {
        // A live rival already owns this actor, so a message for it is routed.
        c.steal(1, 9_901)?;
        stolen = true;
    }
    let (mut stopped, mut draining) = (false, false);
    for _ in 0..STEPS {
        c.background()?;
        if c.tour_epoch(NODE) >= 3 {
            break;
        }
        let roll = rng.choose(1000);
        match roll {
            0..=3 if !draining => {
                c.step(Step::Crash(NODE))?;
                c.background()?;
                c.boot_until_live(NODE)?;
                stopped = false;
            }
            4..=5 if !stopped && !draining => {
                c.step(Step::Shutdown(NODE))?;
                draining = true;
            }
            6..=7 if !draining => {
                c.tour_tick(temperd_ownership::LEASE_MS + 1)?;
                stopped = !c.engine(NODE).is_some_and(|e| e.execution().admitting());
                c.step(Step::Crash(RIVAL))?;
                c.background()?;
                c.boot_until_live(RIVAL)?;
            }
            // The model's restore is one step, so the rival waits for none to be under way.
            8..=20 if !stolen && !stopped && !draining && peers_dead && !c.tour_restoring() => {
                let a = 1 + rng.choose(3) as u64;
                c.steal(a, 9_901)?;
                stolen = true;
            }
            21..=70 => {
                // Jump only when no request would be sent again, and tick otherwise.
                let ms = if c.tour_quiet(NODE) { 1_000 } else { 1 };
                c.tour_tick(ms)?;
            }
            71..=80 if c.tour_quiet(NODE) => {
                for _ in 0..(IDLE_MS / 1_000 + 2) {
                    c.tour_tick(1_000)?;
                    c.background()?;
                    if !c.tour_quiet(NODE) {
                        break;
                    }
                }
            }
            81..=95 => {
                let hook =
                    c.outstanding(NODE).tasks.into_iter().find(|w| {
                        c.task_message(NODE, *w).is_none() && !c.task_cancelled(NODE, *w)
                    });
                if let Some(work) = hook {
                    c.step(Step::FailHook(NODE, work))?;
                }
            }
            96..=130 => {
                let handler = c
                    .outstanding(NODE)
                    .tasks
                    .into_iter()
                    .find(|w| c.task_message(NODE, *w).is_some() && c.task_runnable(NODE, *w));
                if let Some(work) = handler {
                    c.step(Step::Block(NODE, work))?;
                }
            }
            131..=290 => {
                let m = 1 + rng.choose(5) as u64;
                let attempt = attempts.get(&m).copied().unwrap_or(0);
                let again = attempt == 0
                    || (attempt < 3
                        && c.audit
                            .call(m * ATTEMPTS + attempt)
                            .and_then(super::Call::ended)
                            .is_some_and(|e| matches!(e, super::Ended::Refused)));
                if again {
                    attempts.insert(m, attempt + 1);
                    let id = m * ATTEMPTS + attempt + 1;
                    let program = tour_program(&mut rng, id);
                    let limit_ms = (rng.choose(4) == 0).then(|| 1 + rng.choose(3) as u64);
                    let a = if m <= 3 { 1 } else { m - 2 };
                    c.step(Step::Receive {
                        node: NODE,
                        actor: format!("a{a}"),
                        id,
                        program,
                        limit_ms,
                    })?;
                }
            }
            _ => {
                // A stopped node's requests are as good as lost, as the model has them.
                let steps = c.tour_progress(&[NODE]);
                let steps: Vec<Step> = steps
                    .into_iter()
                    .filter(|s| !stopped || !matches!(s, Step::Apply(_) | Step::Deliver(_)))
                    .collect();
                if !steps.is_empty() {
                    let step = steps[rng.choose(steps.len())].clone();
                    c.tour_step(step)?;
                }
            }
        }
    }
    Ok(())
}

/// A seeded schedule for `models/execution_flow_observations.qnt`: two nodes, two actors,
/// and two messages from a client whose handlers each send one more.
pub fn flow_tour(c: &mut Cluster, seed: u64) -> Result {
    const STEPS: usize = 500;
    const NODES: [u64; 2] = [NODE, RIVAL];
    let mut rng = super::Schedule::seeded(seed);
    let program = |m: u64| match m {
        1 => vec![
            Op::Write,
            Op::Send {
                to: "a2".into(),
                id: 301,
            },
        ],
        2 => vec![
            Op::Write,
            Op::Send {
                to: "a1".into(),
                id: 401,
            },
        ],
        _ => vec![Op::Write],
    };
    let target = |m: u64| if m == 1 || m == 4 { "a1" } else { "a2" };
    let mut attempts: BTreeMap<u64, u64> = BTreeMap::new();
    c.step(Step::Configure(Tuning::MODEL))?;
    c.step(Step::UseEngine(super::exec::ExecTuning {
        hook_limit_ms: 1 << 40,
        ..Default::default()
    }))?;
    c.boot_until_live(NODE)?;
    c.boot_until_live(RIVAL)?;
    for _ in 0..STEPS {
        c.background()?;
        let settling = c.tour_epoch(NODE).max(c.tour_epoch(RIVAL)) >= 2;
        let roll = rng.choose(500);
        if roll < 1 && !settling {
            let n = NODES[rng.choose(2)];
            c.step(Step::Crash(n))?;
            c.background()?;
            c.boot_until_live(n)?;
        } else if roll < 100 && !settling {
            // The client calls, or a message a handler sent reaches its target.
            let mut ready: Vec<u64> = [1, 2]
                .into_iter()
                .filter(|m| !attempts.contains_key(m))
                .collect();
            ready.extend(c.outbox.iter().map(|(_, m)| m.id / ATTEMPTS));
            // A refused attempt never ran, so the sender may try again.
            for (m, attempt) in &attempts {
                let refused = c
                    .audit
                    .call(m * ATTEMPTS + attempt)
                    .and_then(super::Call::ended)
                    .is_some_and(|e| matches!(e, super::Ended::Refused));
                if refused {
                    ready.push(*m);
                }
            }
            if !ready.is_empty() {
                let m = ready[rng.choose(ready.len())];
                let attempt = attempts.entry(m).or_insert(0);
                *attempt += 1;
                let id = m * ATTEMPTS + *attempt;
                let node = NODES[rng.choose(2)];
                c.step(Step::Receive {
                    node,
                    actor: target(m).into(),
                    id,
                    program: program(m),
                    limit_ms: None,
                })?;
            }
        } else {
            let steps = c.tour_progress(&NODES);
            if !steps.is_empty() {
                let step = steps[rng.choose(steps.len())].clone();
                c.tour_step(step)?;
            }
        }
    }
    Ok(())
}
