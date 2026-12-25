//! Record facts from a real execution for `models/storage_observations.qnt` and
//! `models/storage_pipeline_observations.qnt`. Model expectations never enter this path:
//! everything here comes from the requests that ran and the bytes that were sent.
//!
//! Each journal covers one actor. No clock moves in these runs, since the models have
//! neither leases nor request deadlines.
use super::exec::SimActor;
use super::replay::rebuild_state;
use super::{Call, Cluster, Effect, IoId, Notice, Operation, Response, Step, owns};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use temperd_ownership::{Owner, OwnerLookup, owner_key};
use temperd_storage::names::parse_key;

type Result<T = ()> = std::result::Result<T, String>;

/// Every file sent, by epoch and TXID.
#[derive(Debug, Default)]
struct Sent(BTreeMap<u64, BTreeMap<u64, Vec<u8>>>);
impl Sent {
    fn insert(&mut self, epoch: u64, txid: u64, bytes: &[u8]) {
        self.0
            .entry(epoch)
            .or_default()
            .insert(txid, bytes.to_vec());
    }
    /// What the files through this TXID rebuild to, read through SQLite.
    fn log_through(&self, epoch: u64, txid: u64) -> Result<Vec<u64>> {
        let files: BTreeMap<u64, Vec<u8>> = self
            .0
            .get(&epoch)
            .map(|m| m.range(..=txid).map(|(t, b)| (*t, b.clone())).collect())
            .unwrap_or_default();
        Ok(rebuild_state(&files)?.map_or(vec![], |s| s.log))
    }
}

// ---- models/storage_observations.qnt ----

#[derive(Debug, Serialize)]
pub struct StorageJournal {
    format: &'static str,
    actor: String,
    steps: usize,
    observations: Vec<Record>,
    /// What each restore in progress has been shown, by node.
    #[serde(skip)]
    listing: BTreeMap<u64, BTreeSet<(u64, u64)>>,
    /// What each object holds, by key, as of its last sending.
    #[serde(skip)]
    files: BTreeMap<String, FileFact>,
    #[serde(skip)]
    sent: Sent,
}
#[derive(Debug, Serialize)]
struct Record {
    step: usize,
    node: u64,
    #[serde(flatten)]
    fact: Fact,
}
#[derive(Clone, Debug, Serialize)]
struct FileFact {
    epoch: u64,
    txid: u64,
    snapshot: bool,
    /// The commits in this file: all of them for a snapshot, and otherwise the ones
    /// added to the files before it.
    view: Vec<u64>,
}
#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Fact {
    Start,
    Pause,
    Resume,
    Crash,
    ReadClaim {
        owner: u64,
        epoch: u64,
    },
    RetryClaim,
    Claim {
        owner: u64,
        epoch: u64,
    },
    ListStart,
    ListFinish {
        epoch: u64,
        shown: Vec<(u64, u64)>,
        view: Vec<u64>,
    },
    Reuse {
        epoch: u64,
        view: Vec<u64>,
    },
    Ship(FileFact),
    FinalSnapshot(FileFact),
    /// A close whose newest file already was a stored snapshot of every commit.
    FinalSkipped,
    Land(FileFact),
    Drop(FileFact),
    Retry(FileFact),
    Ack {
        epoch: u64,
        txid: u64,
    },
    Invoke {
        op: u64,
        write: bool,
    },
    Handle {
        op: u64,
        epoch: u64,
        view: Vec<u64>,
    },
    CheckStart {
        seq: u64,
        epoch: u64,
        ids: Vec<u64>,
    },
    CheckRead {
        seq: u64,
        epoch: u64,
        owner: u64,
        passed: bool,
    },
    CheckResponse {
        seq: u64,
    },
    Reply {
        seq: u64,
        epoch: u64,
        op: u64,
        view: Vec<u64>,
    },
    Finish {
        seq: u64,
    },
    Fence,
    EvictFinish,
    Handoff {
        epoch: u64,
    },
}

impl StorageJournal {
    fn add(&mut self, node: u64, fact: Fact) {
        self.observations.push(Record {
            step: self.steps,
            node,
            fact,
        });
    }
    pub(super) fn new(actor: &str) -> Self {
        Self {
            format: "temperd-storage-observations-v1",
            actor: actor.into(),
            steps: 0,
            observations: vec![],
            listing: BTreeMap::new(),
            files: BTreeMap::new(),
            sent: Sent::default(),
        }
    }
    pub(super) fn record_step<A: SimActor>(&mut self, c: &mut Cluster<A>, step: &Step) -> Result {
        self.steps = c.trace.len() + 1;
        self.run_step(c, step)
            .map_err(|e| format!("step {} {step:?}: {e}", self.steps))
    }
    fn in_scope(&self, step: &Step) -> Result {
        match step {
            Step::Claim(_, a)
            | Step::Close(_, a)
            | Step::Handoff(_, a)
            | Step::Evict(_, a)
            | Step::Capture(_, a, _)
            | Step::Invoke { actor: a, .. }
                if a != &self.actor =>
            {
                Err("only one actor is in this projection".into())
            }
            Step::Configure(_)
            | Step::Boot(_)
            | Step::Crash(_)
            | Step::PowerLoss(..)
            | Step::Pause(_)
            | Step::Resume(_)
            | Step::Timer(_)
            | Step::Claim(..)
            | Step::Close(..)
            | Step::Handoff(..)
            | Step::Evict(..)
            | Step::Invoke { .. }
            | Step::Handle(_)
            | Step::Capture(..)
            | Step::Apply(_)
            | Step::ApplyHiding(..)
            | Step::Deliver(_)
            | Step::Lose(_)
            | Step::Drop(_)
            | Step::Corrupt(_)
            | Step::Timeout(_) => Ok(()),
            other => Err(format!("{other:?} is outside what storage.qnt describes")),
        }
    }
    /// What a delivery means, read before it happens. True if it answers a check.
    fn before_delivery<A: SimActor>(&mut self, c: &Cluster<A>, id: IoId) -> Result<bool> {
        let f = c.io.get(&id).ok_or("unknown delivery")?;
        let n = id.process().node;
        if !c.is_current(id) {
            return Ok(false);
        }
        match id {
            IoId::Messaging(_) | IoId::Listing(_) => Ok(false),
            IoId::Core(req) => {
                let host = c.nodes.get(&n).ok_or("node not booted")?;
                let check = matches!(
                    host.node.ownership().owner_lookup(req),
                    Some(OwnerLookup::Check(..))
                );
                if check {
                    self.add(n, Fact::CheckResponse { seq: req.sequence });
                } else if matches!((&f.op, &f.result),
                    (Operation::Put { key, bytes, .. }, Some(Response::Conflict | Response::Contended))
                        if *key == owner_key(&self.actor)
                            && serde_json::from_slice::<Owner>(bytes)
                                .is_ok_and(|o| o.holder.is_some()))
                {
                    self.add(n, Fact::RetryClaim);
                }
                Ok(check)
            }
            IoId::Timers(_) => Ok(false),
            IoId::Storage(_) => {
                if let (true, Some(Response::Listed { keys, .. })) = (c.awaited(id), &f.result) {
                    let shown = self.listing.entry(n).or_default();
                    for key in keys {
                        let name = parse_key(&self.actor, key)
                            .ok_or_else(|| format!("{key} is not a file"))?;
                        shown.insert((name.epoch, name.txid));
                    }
                }
                Ok(false)
            }
        }
    }
    fn run_step<A: SimActor>(&mut self, c: &mut Cluster<A>, step: &Step) -> Result {
        self.in_scope(step)?;
        let restarted = matches!(step, Step::Boot(n) if c.boots.contains_key(n));
        let check_callback = match step {
            Step::Deliver(id) => self.before_delivery(c, *id)?,
            _ => false,
        };
        let dropped_key = match step {
            Step::Drop(id) => c.io.get(id).map(|f| f.op.key().to_owned()),
            _ => None,
        };
        let existing: BTreeSet<IoId> = c.io.keys().copied().collect();
        let (notices, stored) = (c.notices.len(), c.stored.len());

        c.apply_step(step.clone())?;

        match step {
            Step::Boot(n) if restarted => self.add(*n, Fact::Start),
            Step::Pause(n) => self.add(*n, Fact::Pause),
            Step::Resume(n) => self.add(*n, Fact::Resume),
            Step::Crash(n) | Step::PowerLoss(n, _) => {
                self.listing.remove(n);
                self.add(*n, Fact::Crash);
            }
            Step::Invoke {
                id, node, write, ..
            } => self.add(
                *node,
                Fact::Invoke {
                    op: *id,
                    write: *write,
                },
            ),
            Step::Handle(op) => {
                let (a, v) = c
                    .audit
                    .call(*op)
                    .and_then(Call::handled_view)
                    .ok_or("missing handler result")?;
                self.add(
                    a.holder.node,
                    Fact::Handle {
                        op: *op,
                        epoch: a.epoch,
                        view: v.clone(),
                    },
                );
            }
            Step::Apply(id) | Step::ApplyHiding(id, _) => self.applied(c, *id)?,
            Step::Drop(id) => {
                if let Some(key) = &dropped_key {
                    self.dropped(c, id.process().node, key);
                }
            }
            _ => {}
        }
        for (n, notice) in &c.stored[stored..] {
            match notice {
                Notice::Installed {
                    activation, reused, ..
                } => {
                    let shown = self.listing.remove(n).unwrap_or_default();
                    let view = c
                        .nodes
                        .get(n)
                        .and_then(|h| h.views.get(&self.actor))
                        .ok_or("installed without a database")?
                        .clone();
                    let epoch = activation.epoch;
                    self.add(
                        *n,
                        if *reused {
                            Fact::Reuse { epoch, view }
                        } else {
                            Fact::ListFinish {
                                epoch,
                                shown: shown.into_iter().collect(),
                                view,
                            }
                        },
                    );
                }
                Notice::Durable {
                    activation, txid, ..
                } => self.add(
                    *n,
                    Fact::Ack {
                        epoch: activation.epoch,
                        txid: *txid,
                    },
                ),
                Notice::Failed { reason, .. } => {
                    return Err(format!("storage failed, outside this projection: {reason}"));
                }
                _ => {}
            }
        }
        for (n, e) in &c.notices[notices..] {
            match e {
                Effect::Release {
                    activation,
                    replies,
                    check,
                } => {
                    for &op in replies {
                        let view = c
                            .audit
                            .call(op)
                            .and_then(Call::reply)
                            .ok_or("missing client reply")?
                            .to_vec();
                        self.add(
                            *n,
                            Fact::Reply {
                                seq: check.sequence,
                                epoch: activation.epoch,
                                op,
                                view,
                            },
                        );
                    }
                    self.add(
                        *n,
                        Fact::Finish {
                            seq: check.sequence,
                        },
                    );
                }
                Effect::Unload { .. } if check_callback => {
                    self.listing.remove(n);
                    self.add(*n, Fact::Fence);
                }
                // Anything else that drops the actor also drops its local state, which
                // to this model is a process that stopped and started again.
                Effect::Unload { .. } => {
                    self.listing.remove(n);
                    self.add(*n, Fact::Crash);
                    self.add(*n, Fact::Start);
                }
                Effect::Evicted(_) => self.add(*n, Fact::EvictFinish),
                Effect::Route { .. } => {
                    return Err("a live lease routed a claim, and the model has no leases".into());
                }
                Effect::Stopped(reason) => {
                    return Err(format!("node stopped, outside this projection: {reason}"));
                }
                _ => {}
            }
        }
        for (&id, f) in &c.io {
            if !existing.contains(&id) {
                self.sent_request(c, id, f, matches!(step, Step::Close(..)))?;
            }
        }
        if let Step::Close(n, actor) = step
            && c.nodes
                .get(n)
                .is_some_and(|host| host.node.status(actor).final_stored)
        {
            self.add(*n, Fact::FinalSkipped);
        }
        Ok(())
    }
    fn sent_request<A: SimActor>(
        &mut self,
        c: &Cluster<A>,
        id: IoId,
        f: &super::Flight,
        closing: bool,
    ) -> Result {
        let n = id.process().node;
        match (id, &f.op) {
            (IoId::Core(req), _) => {
                let host = c.nodes.get(&n).ok_or("node not booted")?;
                if let Some(OwnerLookup::Check(a, batch)) = host.node.ownership().owner_lookup(req)
                {
                    self.add(
                        n,
                        Fact::CheckStart {
                            seq: req.sequence,
                            epoch: a.epoch,
                            ids: batch.to_vec(),
                        },
                    );
                }
            }
            (IoId::Storage(_), Operation::List { token: None, .. }) => {
                if let std::collections::btree_map::Entry::Vacant(listing) = self.listing.entry(n) {
                    listing.insert(BTreeSet::new());
                    self.add(n, Fact::ListStart);
                }
            }
            (IoId::Storage(_), Operation::Put { key, bytes, .. }) => {
                let name = parse_key(&self.actor, key).ok_or("an upload with no file name")?;
                let first = !self.files.contains_key(key);
                self.sent.insert(name.epoch, name.txid, bytes);
                let whole = self.sent.log_through(name.epoch, name.txid)?;
                let view = if name.snapshot {
                    whole
                } else {
                    let before = self.sent.log_through(name.epoch, name.txid - 1)?;
                    whole
                        .strip_prefix(before.as_slice())
                        .map_or_else(|| whole.clone(), <[u64]>::to_vec)
                };
                let file = FileFact {
                    epoch: name.epoch,
                    txid: name.txid,
                    snapshot: name.snapshot,
                    view,
                };
                self.files.insert(key.clone(), file.clone());
                if !first {
                    self.add(n, Fact::Retry(file));
                } else if name.txid != 1 {
                    // The model's restore sends TXID 1 as part of finishing.
                    self.add(
                        n,
                        if closing {
                            Fact::FinalSnapshot(file)
                        } else {
                            Fact::Ship(file)
                        },
                    );
                }
            }
            _ => {}
        }
        Ok(())
    }
    /// One copy of an object failed. It matters only if no other copy is still out.
    fn dropped<A: SimActor>(&mut self, c: &Cluster<A>, node: u64, key: &str) {
        let others = c.io.values().any(|f| {
            f.result.is_none() && matches!(&f.op, Operation::Put { key: k, .. } if k == key)
        });
        if !others && let Some(file) = self.files.get(key).cloned() {
            self.add(node, Fact::Drop(file));
        }
    }
    fn applied<A: SimActor>(&mut self, c: &Cluster<A>, id: IoId) -> Result {
        let f = c.io.get(&id).ok_or("unknown request")?;
        let r = f.result.as_ref().ok_or("missing store result")?;
        let n = id.process().node;
        let owner_record = owner_key(&self.actor);
        match (id, &f.op, r) {
            (IoId::Core(req), Operation::Get { key }, _) if *key == owner_record => {
                if !c.is_current(id) {
                    return Ok(());
                }
                let owner = r.clone().object::<Owner>()?.map(|(o, _)| o);
                let epoch = owner.as_ref().map_or(0, |o| o.epoch);
                let holder = owner.and_then(|o| o.holder).map_or(0, |p| p.node);
                let host = c.nodes.get(&n).ok_or("node not booted")?;
                match host.node.ownership().owner_lookup(req) {
                    Some(OwnerLookup::Check(a, _)) => self.add(
                        n,
                        Fact::CheckRead {
                            seq: req.sequence,
                            epoch,
                            owner: holder,
                            passed: owns(a, r),
                        },
                    ),
                    Some(OwnerLookup::Claim) => self.add(
                        n,
                        Fact::ReadClaim {
                            owner: holder,
                            epoch,
                        },
                    ),
                    // Settling a lost answer is ownership.qnt's subject. This model's
                    // claim is one step, and this read changes nothing.
                    Some(OwnerLookup::ReadBack) | None => {}
                }
            }
            (IoId::Core(_), Operation::Put { key, bytes, .. }, Response::Stored { .. })
                if *key == owner_record =>
            {
                if !c.is_current(id) {
                    return Err("a dead process's claim landed, outside this projection".into());
                }
                let o: Owner = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
                match o.holder {
                    Some(p) => self.add(
                        n,
                        Fact::Claim {
                            owner: p.node,
                            epoch: o.epoch,
                        },
                    ),
                    None => self.add(n, Fact::Handoff { epoch: o.epoch }),
                }
            }
            (
                IoId::Storage(_),
                Operation::Put { key, .. },
                Response::Stored { .. } | Response::Conflict | Response::Contended,
            ) => {
                let file = self
                    .files
                    .get(key)
                    .cloned()
                    .ok_or("an object never seen sent")?;
                self.add(n, Fact::Land(file));
            }
            (IoId::Storage(_), Operation::Put { key, .. }, Response::Failed(_)) => {
                self.dropped(c, n, key);
            }
            _ => {}
        }
        Ok(())
    }
}

// ---- models/storage_pipeline_observations.qnt ----

/// The one node of a pipeline journal.
const OWNER: u64 = 1;

#[derive(Debug, Serialize)]
pub struct PipelineJournal {
    format: &'static str,
    actor: String,
    steps: usize,
    observations: Vec<PipeRecord>,
    #[serde(skip)]
    sent: Sent,
}
#[derive(Debug, Serialize)]
struct PipeRecord {
    step: usize,
    #[serde(flatten)]
    fact: PipeFact,
}
#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum PipeFact {
    Begin {
        t: u64,
    },
    Spill {
        t: u64,
    },
    Commit {
        t: u64,
        view: Vec<u64>,
    },
    Rollback {
        t: u64,
    },
    HandleRead {
        t: u64,
        view: Vec<u64>,
    },
    CapturerRelease,
    CapturerAcquire,
    /// `seq` is the newest commit the file holds, as the database reports it.
    CapturePass {
        snapshot: bool,
        seq: u64,
    },
    Checkpoint,
    WalReset,
    /// `view` is what the files through this one rebuild to, from the bytes sent.
    UploadStart {
        t: u64,
        view: Vec<u64>,
    },
    UploadLand {
        t: u64,
    },
    UploadFail {
        t: u64,
    },
    GiveUp,
    Ack {
        t: u64,
    },
    Bind {
        t: u64,
        bound: u64,
    },
    Release {
        t: u64,
    },
    Crash,
}

impl PipelineJournal {
    fn add(&mut self, fact: PipeFact) {
        self.observations.push(PipeRecord {
            step: self.steps,
            fact,
        });
    }
    pub(super) fn new(actor: &str) -> Self {
        Self {
            format: "temperd-pipeline-observations-v1",
            actor: actor.into(),
            steps: 0,
            observations: vec![],
            sent: Sent::default(),
        }
    }
    pub(super) fn record_step<A: SimActor>(&mut self, c: &mut Cluster<A>, step: &Step) -> Result {
        self.steps = c.trace.len() + 1;
        self.run_step(c, step)
            .map_err(|e| format!("step {} {step:?}: {e}", self.steps))
    }
    fn in_scope<A: SimActor>(c: &Cluster<A>, step: &Step) -> Result {
        let node = match step {
            Step::Boot(n)
            | Step::Crash(n)
            | Step::PowerLoss(n, _)
            | Step::Timer(n)
            | Step::Claim(n, _)
            | Step::CaptureRelease(n, _)
            | Step::CaptureAcquire(n, _)
            | Step::CapturePass(n, _, _)
            | Step::Checkpoint(n, _)
            | Step::Invoke { node: n, .. } => Some(*n),
            Step::Configure(_)
            | Step::Begin(_)
            | Step::Spill(_)
            | Step::Abort(_)
            | Step::Handle(_)
            | Step::Apply(_)
            | Step::Deliver(_)
            | Step::Lose(_)
            | Step::Drop(_)
            | Step::Corrupt(_)
            | Step::Timeout(_) => None,
            other => {
                return Err(format!(
                    "{other:?} is outside what storage_pipeline.qnt describes"
                ));
            }
        };
        if node.is_some_and(|n| n != OWNER) {
            return Err("this model has one node".into());
        }
        if matches!(step, Step::Boot(_)) && c.boots.contains_key(&OWNER) {
            return Err("a crash ends this model's story".into());
        }
        Ok(())
    }
    fn run_step<A: SimActor>(&mut self, c: &mut Cluster<A>, step: &Step) -> Result {
        Self::in_scope(c, step)?;
        let generation = c.log_salts(OWNER, &self.actor);
        let retrying = c.status(OWNER, &self.actor).retry_due;
        let dropped_key = match step {
            Step::Drop(id) => c.io.get(id).map(|f| f.op.key().to_owned()),
            _ => None,
        };
        let existing: BTreeSet<IoId> = c.io.keys().copied().collect();
        let (notices, stored) = (c.notices.len(), c.stored.len());

        c.apply_step(step.clone())?;

        // SQLite restarts the log on the first write after everything was copied.
        let now = c.log_salts(OWNER, &self.actor);
        if generation.is_some() && now.is_some() && generation != now {
            self.add(PipeFact::WalReset);
        }
        match step {
            Step::Crash(_) | Step::PowerLoss(..) => self.add(PipeFact::Crash),
            Step::Begin(t) => self.add(PipeFact::Begin { t: *t }),
            Step::Spill(t) => self.add(PipeFact::Spill { t: *t }),
            Step::Abort(t) => self.add(PipeFact::Rollback { t: *t }),
            Step::Handle(t) => {
                let call = c.audit.call(*t).ok_or("unknown call")?;
                let (_, view) = call.handled_view().ok_or("missing handler result")?;
                let (t, view) = (*t, view.clone());
                self.add(if call.write {
                    PipeFact::Commit { t, view }
                } else {
                    PipeFact::HandleRead { t, view }
                });
            }
            Step::CaptureRelease(..) => self.add(PipeFact::CapturerRelease),
            Step::CaptureAcquire(..) => self.add(PipeFact::CapturerAcquire),
            Step::Checkpoint(..) if c.checkpoint_ran => self.add(PipeFact::Checkpoint),
            Step::Apply(id) => self.applied(c, *id)?,
            Step::Drop(_) => {
                if let Some(key) = &dropped_key {
                    self.dropped(c, key)?;
                }
            }
            _ => {}
        }
        for (_, notice) in &c.stored[stored..] {
            match notice {
                // Reading the new database is the first thing the capturer does.
                Notice::Installed { .. } => self.add(PipeFact::CapturerAcquire),
                Notice::Built { name, seq, .. } => self.add(PipeFact::CapturePass {
                    snapshot: name.snapshot,
                    seq: *seq,
                }),
                Notice::Bound { reply, txid, .. } => self.add(PipeFact::Bind {
                    t: *reply,
                    bound: *txid,
                }),
                Notice::Durable { txid, .. } => self.add(PipeFact::Ack { t: *txid }),
                Notice::Failed { reason, .. } => {
                    return Err(format!("storage failed, outside this projection: {reason}"));
                }
                Notice::FinalStored(_) => {}
            }
        }
        for (_, e) in &c.notices[notices..] {
            match e {
                Effect::Release { replies, .. } => {
                    for &t in replies {
                        self.add(PipeFact::Release { t });
                    }
                }
                Effect::Unload { reason, .. } | Effect::Stopped(reason) => {
                    return Err(format!("{reason}, outside this projection"));
                }
                _ => {}
            }
        }
        if !retrying && c.status(OWNER, &self.actor).retry_due {
            self.add(PipeFact::GiveUp);
        }
        for (id, f) in &c.io {
            if existing.contains(id) {
                continue;
            }
            if let (IoId::Storage(_), Operation::Put { key, bytes, .. }) = (id, &f.op) {
                let name = parse_key(&self.actor, key).ok_or("an upload with no file name")?;
                self.sent.insert(name.epoch, name.txid, bytes);
                let view = self.sent.log_through(name.epoch, name.txid)?;
                self.add(PipeFact::UploadStart { t: name.txid, view });
            }
        }
        Ok(())
    }
    /// One copy of a file failed. It matters only if no other copy is still out.
    fn dropped<A: SimActor>(&mut self, c: &Cluster<A>, key: &str) -> Result {
        let others = c.io.values().any(|f| {
            f.result.is_none() && matches!(&f.op, Operation::Put { key: k, .. } if k == key)
        });
        if !others {
            let name = parse_key(&self.actor, key).ok_or("an upload with no file name")?;
            self.add(PipeFact::UploadFail { t: name.txid });
        }
        Ok(())
    }
    fn applied<A: SimActor>(&mut self, c: &Cluster<A>, id: IoId) -> Result {
        let f = c.io.get(&id).ok_or("unknown request")?;
        let (IoId::Storage(_), Operation::Put { key, .. }) = (id, &f.op) else {
            return Ok(());
        };
        match f.result.as_ref().ok_or("missing store result")? {
            Response::Stored { .. } | Response::Conflict | Response::Contended => {
                let name = parse_key(&self.actor, key).ok_or("an upload with no file name")?;
                self.add(PipeFact::UploadLand { t: name.txid });
            }
            Response::Failed(_) => self.dropped(c, key)?,
            _ => {}
        }
        Ok(())
    }
}
