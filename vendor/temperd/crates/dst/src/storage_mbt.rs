//! Compare Rust's storage decisions with `models/storage_*.qnt`.
//!
//! [`check_restore_choices`] compares one decision. [`drive_storage`] and
//! [`drive_pipeline`] make the real cluster follow an ITF trace, and after each state
//! compare the bucket, the local databases and the client history with the model's.
//!
//! No clock moves in these runs. The models have no leases and let any node claim at any
//! moment, so a run reads every other node's lease as absent, and a retry is due at once.
use super::exec::SimActor;
use super::mbt::equal;
use super::{Cluster, Flight, IoId, Notice, Operation, Step, Tuning, owns, replay};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use temperd_ownership::{Owner, OwnerLookup, owner_key};
use temperd_storage::names::{Name, list_prefix, parse_key, plan_restore};

const ACTOR: &str = "account-42";
type Result<T = ()> = std::result::Result<T, String>;

#[derive(Deserialize)]
struct ChoiceFrame {
    kinds: BTreeMap<u64, u64>,
    chosen: Vec<u64>,
}

/// `plan_restore` against each state of a `storage_restore_mbt.qnt` trace. Returns how
/// many listings were compared.
pub fn check_restore_choices(data: &str) -> Result<usize> {
    let trace: itf::Trace<ChoiceFrame> =
        itf::trace_from_str(data).map_err(|e| format!("invalid ITF: {e}"))?;
    for (index, state) in trace.states.iter().enumerate() {
        let frame = &state.value;
        let listed: Vec<Name> = frame
            .kinds
            .iter()
            .filter(|(_, kind)| **kind > 0)
            .map(|(id, kind)| Name {
                epoch: id / 100,
                txid: id % 100,
                snapshot: *kind == 2,
            })
            .collect();
        let actual: Vec<u64> = plan_restore(&listed).map_or(vec![], |plan| {
            plan.objects
                .iter()
                .map(|n| n.epoch * 100 + n.txid)
                .collect()
        });
        if actual != frame.chosen {
            return Err(format!(
                "state {index}: for {listed:?} the model restores {:?}, plan_restore chose {actual:?}",
                frame.chosen
            ));
        }
    }
    Ok(trace.states.len())
}

// ---- What the two drivers have in common ----

impl<A: SimActor> Cluster<A> {
    pub fn is_current(&self, id: IoId) -> bool {
        self.nodes
            .get(&id.process().node)
            .is_some_and(|h| h.node.process() == id.process())
    }
    /// A running process's storage core still waits for this response.
    pub(super) fn awaited(&self, id: IoId) -> bool {
        let IoId::Storage(req) = id else {
            return false;
        };
        self.is_current(id)
            && self
                .nodes
                .get(&id.process().node)
                .is_some_and(|h| h.node.storage().request_owner(req).is_some())
    }
}

impl Cluster {
    /// The ownership request this node's running process has outstanding, if any.
    fn core_flight(&self, n: u64, wanted: impl Fn(&Flight) -> bool) -> Option<IoId> {
        self.io
            .iter()
            .find(|&(&id, f)| {
                matches!(id, IoId::Core(_))
                    && id.process().node == n
                    && self.is_current(id)
                    && wanted(f)
            })
            .map(|(&id, _)| id)
    }
    fn owner_put(&self, n: u64) -> Result<IoId> {
        let key = owner_key(ACTOR);
        self.core_flight(
            n,
            |f| matches!(&f.op, Operation::Put { key: k, .. } if *k == key),
        )
        .ok_or_else(|| format!("node {n} has no owner record write outstanding"))
    }
    pub(super) fn check_flight(&self, n: u64) -> Result<IoId> {
        let host = self.nodes.get(&n).ok_or("node not booted")?;
        self.io
            .keys()
            .copied()
            .find(|id| match id {
                IoId::Core(req) if self.is_current(*id) && id.process().node == n => {
                    matches!(
                        host.node.ownership().owner_lookup(*req),
                        Some(OwnerLookup::Check(..))
                    )
                }
                _ => false,
            })
            .ok_or_else(|| format!("node {n} has no ownership check outstanding"))
    }
    /// The request for this file that the sender is waiting on.
    fn file_flight(&self, n: u64, epoch: u64, txid: u64) -> Option<IoId> {
        self.io
            .iter()
            .find(|&(&id, f)| {
                let key = match &f.op {
                    Operation::Put { key, .. } | Operation::Get { key } => key,
                    Operation::List { .. } | Operation::Delete { .. } => return false,
                };
                id.process().node == n
                    && self.awaited(id)
                    && parse_key(ACTOR, key).is_some_and(|m| (m.epoch, m.txid) == (epoch, txid))
            })
            .map(|(&id, _)| id)
    }
    /// Unapplied uploads of this object, from any process.
    fn uploads_of(&self, epoch: u64, txid: u64) -> Vec<IoId> {
        self.io
            .iter()
            .filter(|(_, f)| {
                f.result.is_none()
                    && matches!(&f.op, Operation::Put { key, .. }
                        if parse_key(ACTOR, key).is_some_and(|m| (m.epoch, m.txid) == (epoch, txid)))
            })
            .map(|(&id, _)| id)
            .collect()
    }
    /// See one file through until the owner counts it as stored. The models allow this
    /// once the object is in the bucket, even if the attempt under way has not landed:
    /// the sender gives up on that one, and it stays in the network.
    fn settle_upload(&mut self, n: u64, epoch: u64, txid: u64) -> Result {
        let mut own_attempt = false;
        for _ in 0..16 {
            let status = self.status(n, ACTOR);
            if status.sending != txid {
                return Ok(());
            }
            if status.retry_due {
                self.step(Step::Timer(n))?;
                own_attempt = true;
                continue;
            }
            let id = self
                .file_flight(n, epoch, txid)
                .ok_or_else(|| format!("no request under way for TXID {txid}"))?;
            let flight = &self.io[&id];
            let step = match (&flight.result, &flight.op) {
                (Some(_), _) => Step::Deliver(id),
                (None, Operation::Put { .. }) if !own_attempt => Step::Timeout(id),
                (None, _) => Step::Apply(id),
            };
            self.step(step)?;
        }
        Err(format!("TXID {txid} did not settle"))
    }
    /// Boot a node and bring its lease up, leaving every other process's requests alone.
    pub(super) fn boot_until_live(&mut self, n: u64) -> Result {
        self.step(Step::Boot(n))?;
        for _ in 0..32 {
            if self.live(n) {
                return Ok(());
            }
            let id = self
                .core_flight(n, |_| true)
                .ok_or_else(|| format!("node {n} stalled while starting"))?;
            self.step_flight(id)?;
        }
        Err(format!("node {n} did not become live"))
    }
    /// Move a request on by one step: to the store, or back to its sender.
    pub(super) fn step_flight(&mut self, id: IoId) -> Result {
        let applied = self.io[&id].result.is_some();
        self.step(if applied {
            Step::Deliver(id)
        } else {
            Step::Apply(id)
        })
    }
    fn object_names(&self) -> BTreeSet<(u64, u64, bool)> {
        self.bucket
            .under(&list_prefix(ACTOR))
            .filter_map(|(key, _)| parse_key(ACTOR, key))
            .map(|n| (n.epoch, n.txid, n.snapshot))
            .collect()
    }
    /// The log an upload would leave its epoch with, once it landed.
    fn view_after(&self, name: Name, bytes: &[u8]) -> Result<Vec<u64>> {
        let mut files: BTreeMap<u64, Vec<u8>> = self
            .bucket
            .under(&format!("{}{}/", list_prefix(ACTOR), name.epoch))
            .filter_map(|(key, stored)| {
                let m = parse_key(ACTOR, key)?;
                (m.txid < name.txid).then(|| (m.txid, stored.to_vec()))
            })
            .collect();
        files.insert(name.txid, bytes.to_vec());
        let state = replay::rebuild_state(&files)?;
        Ok(state.map_or(vec![], |s| s.log))
    }
}

// ---- models/storage_mbt.qnt ----

#[derive(Deserialize, Debug)]
struct Put {
    epoch: u64,
    txid: u64,
    snapshot: bool,
    log: Vec<u64>,
}
#[derive(Deserialize, Debug)]
struct Driver {
    name: String,
    node: u64,
    op: u64,
    write: bool,
    snapshot: bool,
    keep: u64,
    put: Put,
    hidden: Vec<(u64, u64)>,
}
#[derive(Deserialize)]
struct File {
    present: bool,
    snapshot: bool,
    log: Vec<u64>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ModelNode {
    mode: u64,
    phase: u64,
    epoch: u64,
    local: Vec<u64>,
    shipped: u64,
    durable: u64,
    next_txid: u64,
    sending: u64,
    memo: u64,
    check_phase: u64,
    #[serde(rename = "checkOK")]
    check_ok: bool,
    check_ops: Vec<u64>,
}
#[derive(Deserialize)]
struct ModelOp {
    status: u64,
    node: u64,
    epoch: u64,
    write: bool,
    view: Vec<u64>,
}
#[derive(Deserialize)]
struct State {
    owner: u64,
    epoch: u64,
    nodes: BTreeMap<u64, ModelNode>,
    files: BTreeMap<u64, BTreeMap<u64, File>>,
    puts: Vec<Put>,
    ops: BTreeMap<u64, ModelOp>,
}
#[derive(Deserialize)]
struct Frame {
    driver: Driver,
    s: State,
}

/// What the files of one model epoch replay to, through TXID `through`.
fn model_log(files: &BTreeMap<u64, File>, through: u64) -> Vec<u64> {
    let mut out = vec![];
    for (_, f) in files.range(..=through).filter(|(_, f)| f.present) {
        if f.snapshot {
            out.clone_from(&f.log);
        } else {
            out.extend(&f.log);
        }
    }
    out
}

impl Cluster {
    fn storage_step(&mut self, frame: &Frame) -> Result {
        let d = &frame.driver;
        let n = d.node;
        let actor = || ACTOR.to_string();
        let model = frame.s.nodes.get(&n);
        match d.name.as_str() {
            "init" => {
                self.step(Step::Configure(Tuning::MODEL))?;
                for node in 1..=3 {
                    self.boot_until_live(node)?;
                }
                Ok(())
            }
            "start" => self.boot_until_live(n),
            "crash" => self.step(Step::Crash(n)),
            "powerLoss" => self.step(Step::PowerLoss(n, d.keep)),
            "pause" => self.step(Step::Pause(n)),
            "resume" => self.step(Step::Resume(n)),
            // A conflict's retry has already sent the read, and only needs it answered.
            "readClaim" => {
                if self.core_flight(n, |_| true).is_none() {
                    self.step(Step::Claim(n, actor()))?;
                }
                for _ in 0..4 {
                    if self.owner_put(n).is_ok() {
                        return Ok(());
                    }
                    let id = self.core_flight(n, |_| true).ok_or("claim stalled")?;
                    self.exchange(id)?;
                }
                Err("the claim did not reach its conditional write".into())
            }
            "claimCAS" => self.step(Step::Apply(self.owner_put(n)?)),
            "retryClaim" => self.exchange(self.owner_put(n)?),
            "listStart" | "reuseLocal" => {
                self.step(Step::Deliver(self.owner_put(n)?))?;
                let reused = self
                    .stored
                    .iter()
                    .rev()
                    .find_map(|(m, x)| match x {
                        Notice::Installed { reused, .. } if *m == n => Some(*reused),
                        _ => None,
                    })
                    .unwrap_or(false);
                if d.name == "reuseLocal" && !reused {
                    return Err("the model reused the local file and Rust did not".into());
                }
                Ok(())
            }
            "listFinish" => self.finish_listing(n, &d.hidden),
            "shipFile" => self.step(Step::Capture(n, actor(), d.snapshot)),
            "uploadLand" => {
                for id in self.uploads_of(d.put.epoch, d.put.txid) {
                    self.step(Step::Apply(id))?;
                }
                Ok(())
            }
            "uploadDrop" => {
                for id in self.uploads_of(d.put.epoch, d.put.txid) {
                    self.step(Step::Drop(id))?;
                }
                Ok(())
            }
            // The sender gives up on an attempt that landed but whose answer never came.
            "uploadRetry" => {
                let status = self.status(n, ACTOR);
                if !status.retry_due {
                    let epoch = self.activation(n, ACTOR).ok_or("actor not loaded")?.epoch;
                    let id = self
                        .file_flight(n, epoch, status.sending)
                        .ok_or("no attempt to give up on")?;
                    self.step(Step::Lose(id))?;
                }
                self.step(Step::Timer(n))
            }
            "uploadAck" => {
                let txid = self.status(n, ACTOR).sending;
                let epoch = self.activation(n, ACTOR).ok_or("actor not loaded")?.epoch;
                self.settle_upload(n, epoch, txid)
            }
            "invoke" => self.step(Step::Invoke {
                node: n,
                actor: actor(),
                id: d.op,
                write: d.write,
            }),
            "handle" => self.step(Step::Handle(d.op)),
            // Rust started this check itself. Confirm it holds the batch the model chose.
            "checkStart" => {
                let id = self.check_flight(n)?;
                let IoId::Core(req) = id else {
                    return Err("a check is an ownership request".into());
                };
                let host = self.nodes.get(&n).ok_or("node not booted")?;
                let Some(OwnerLookup::Check(_, batch)) = host.node.ownership().owner_lookup(req)
                else {
                    return Err("not a check".into());
                };
                let mut batch = batch.to_vec();
                batch.sort_unstable();
                let mut wanted = model.ok_or("missing model node")?.check_ops.clone();
                wanted.sort_unstable();
                equal("ownership check's batch", batch, wanted)
            }
            "checkRead" => {
                let id = self.check_flight(n)?;
                self.step(Step::Apply(id))?;
                let a = self.activation(n, ACTOR).ok_or("actor not loaded")?;
                let result = self.io[&id].result.as_ref().ok_or("no result")?;
                let wanted = model.ok_or("missing model node")?.check_ok;
                equal("ownership check's result", owns(a, result), wanted)
            }
            // A passing answer releases the batch, at the model's first release. A
            // failing one unloads the actor now.
            "checkResponse" => {
                if model.is_some_and(|m| m.check_phase == 3) {
                    Ok(())
                } else {
                    self.step(Step::Deliver(self.check_flight(n)?))
                }
            }
            "release" => {
                if self.audit.call(d.op).and_then(super::Call::reply).is_none() {
                    self.step(Step::Deliver(self.check_flight(n)?))?;
                }
                Ok(())
            }
            "finishCheck" => Ok(()),
            "finalSnapshot" => self.step(Step::Close(n, actor())),
            "evictFinish" => self.step(Step::Evict(n, actor())),
            "handoff" => {
                self.step(Step::Handoff(n, actor()))?;
                self.exchange(self.owner_put(n)?)
            }
            other => Err(format!("unsupported model command {other}")),
        }
    }
    /// Every page of the listing, as if the hidden objects landed just after their page
    /// was read, then every download, leaving TXID 1's upload in the network.
    fn finish_listing(&mut self, n: u64, hidden: &[(u64, u64)]) -> Result {
        let keys: Vec<String> = self
            .bucket
            .under(&list_prefix(ACTOR))
            .filter(|(key, _)| {
                parse_key(ACTOR, key).is_some_and(|m| hidden.contains(&(m.epoch, m.txid)))
            })
            .map(|(key, _)| key.to_owned())
            .collect();
        for _ in 0..64 {
            if self.status(n, ACTOR).active {
                return Ok(());
            }
            let id = self
                .io
                .iter()
                .find(|&(&id, f)| {
                    id.process().node == n
                        && self.awaited(id)
                        && matches!(f.op, Operation::List { .. } | Operation::Get { .. })
                })
                .map(|(&id, _)| id)
                .ok_or("the restore stalled")?;
            let step = if let Operation::List { prefix, .. } = &self.io[&id].op {
                // A restore may list one epoch: hide only what this listing could have seen.
                let under = keys.iter().filter(|key| key.starts_with(prefix.as_str()));
                Step::ApplyHiding(id, under.cloned().collect())
            } else {
                Step::Apply(id)
            };
            self.step(step)?;
            self.step(Step::Deliver(id))?;
        }
        Err("the restore did not finish".into())
    }
    fn storage_compare(&self, m: &State) -> Result {
        let owner = self
            .bucket
            .peek::<Owner>(&owner_key(ACTOR))
            .map_or((0, 0), |o| (o.holder.map_or(0, |p| p.node), o.epoch));
        equal("owner record", owner, (m.owner, m.epoch))?;

        let mut expected = BTreeSet::new();
        for (&e, files) in &m.files {
            for (&t, f) in files {
                if f.present {
                    expected.insert((e, t, f.snapshot));
                }
            }
        }
        equal("objects in the bucket", self.object_names(), expected)?;
        for (&e, files) in &m.files {
            let first = files.get(&1).is_some_and(|f| f.present);
            equal(
                &format!("epoch {e} in the bucket, read through SQLite"),
                self.epoch_history(ACTOR, e)?,
                first.then(|| model_log(files, u64::MAX)),
            )?;
        }

        // Uploads still in the network, by what they would leave their epoch with.
        let mut flying = BTreeSet::new();
        for f in self.io.values().filter(|f| f.result.is_none()) {
            if let Operation::Put { key, bytes, .. } = &f.op
                && let Some(name) = parse_key(ACTOR, key)
            {
                let view = self.view_after(name, bytes)?;
                flying.insert((name.epoch, name.txid, name.snapshot, view));
            }
        }
        let mut wanted = BTreeSet::new();
        for p in &m.puts {
            let mut view = if p.snapshot {
                vec![]
            } else {
                model_log(&m.files[&p.epoch], p.txid - 1)
            };
            view.extend(&p.log);
            wanted.insert((p.epoch, p.txid, p.snapshot, view));
        }
        equal("uploads in flight", flying, wanted)?;

        for (&n, x) in &m.nodes {
            self.compare_node(n, x)?;
        }
        for (&i, o) in &m.ops {
            let Some(c) = self.audit.call(i) else {
                equal(&format!("call {i} invoked"), false, o.status != 0)?;
                continue;
            };
            equal(&format!("call {i} node"), c.node, o.node)?;
            equal(&format!("call {i} kind"), c.write, o.write)?;
            let handled = c.handled_view();
            equal(
                &format!("call {i} handled"),
                handled.is_some(),
                o.status >= 2,
            )?;
            if let Some((a, view)) = handled {
                equal(&format!("call {i} epoch"), a.epoch, o.epoch)?;
                equal(&format!("call {i} view"), view, &o.view)?;
            }
            // Rust releases a batch at once. The model takes one reply per step.
            let in_batch = m.nodes.get(&o.node).is_some_and(|x| {
                x.check_phase == 3 && x.check_ops.contains(&i) && o.epoch == x.epoch
            });
            if !in_batch {
                equal(
                    &format!("call {i} replied"),
                    c.reply().is_some(),
                    o.status == 3,
                )?;
            }
        }
        Ok(())
    }
    fn compare_node(&self, n: u64, x: &ModelNode) -> Result {
        let host = self.nodes.get(&n);
        equal(
            &format!("node {n} mode"),
            host.map_or(0, |h| if h.paused { 2 } else { 1 }),
            x.mode,
        )?;
        let Some(h) = host else { return Ok(()) };
        let status = h.node.status(ACTOR);
        equal(
            &format!("node {n} actor ready"),
            status.active,
            x.phase >= 4,
        )?;
        if x.phase < 4 {
            if x.phase == 0 {
                let marker = h.node.storage().reuse_marker(ACTOR).unwrap_or(0);
                equal(&format!("node {n} reuse marker"), marker, x.memo)?;
            }
            return Ok(());
        }
        equal(
            &format!("node {n} epoch"),
            h.node.activation(ACTOR).map(|a| a.epoch),
            Some(x.epoch),
        )?;
        equal(
            &format!("node {n} database"),
            h.views.get(ACTOR),
            Some(&x.local),
        )?;
        equal(
            &format!("node {n} next TXID"),
            status.built_txid + 1,
            x.next_txid,
        )?;
        equal(
            &format!("node {n} file being sent"),
            status.sending,
            x.sending,
        )?;
        equal(
            &format!("node {n} commits in files"),
            status.built_seq,
            x.shipped,
        )?;
        equal(
            &format!("node {n} commits stored"),
            status.durable_seq,
            x.durable,
        )?;
        equal(&format!("node {n} closing"), status.closing, x.phase == 5)
    }
}

/// Follow one trace of `models/storage_mbt.qnt` on a fresh cluster.
pub fn drive_storage(c: &mut Cluster, data: &str) -> Result<usize> {
    let trace: itf::Trace<Frame> =
        itf::trace_from_str(data).map_err(|e| format!("invalid ITF: {e}"))?;
    if trace
        .states
        .first()
        .is_none_or(|s| s.value.driver.name != "init")
    {
        return Err("expected a trace of storage_mbt.qnt".into());
    }
    for (i, state) in trace.states.iter().enumerate() {
        let frame = &state.value;
        c.storage_step(frame)
            .and_then(|()| c.storage_compare(&frame.s))
            .map_err(|e| format!("ITF state {i}, {:?}: {e}", frame.driver))?;
    }
    Ok(trace.states.len())
}

// ---- models/storage_pipeline_mbt.qnt ----

#[derive(Deserialize, Debug)]
struct PipeDriver {
    name: String,
    t: u64,
    snapshot: bool,
}
#[derive(Deserialize)]
struct PipeFile {
    snapshot: bool,
    commits: Vec<u64>,
}
#[derive(Deserialize)]
struct PipeMsg {
    status: u64,
    view: Vec<u64>,
    bound: u64,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PipeState {
    alive: bool,
    commit_log: Vec<u64>,
    reader: i64,
    files: Vec<PipeFile>,
    inflight: Vec<u64>,
    attempt: u64,
    bucket: Vec<u64>,
    confirmed: u64,
    msgs: BTreeMap<u64, PipeMsg>,
}
#[derive(Deserialize)]
struct PipeFrame {
    driver: PipeDriver,
    s: PipeState,
}
const OWNER: u64 = 1;
const EPOCH: u64 = 1;

impl Cluster {
    fn pipeline_step(&mut self, frame: &PipeFrame) -> Result {
        let d = &frame.driver;
        let actor = || ACTOR.to_string();
        match d.name.as_str() {
            // Installing the actor builds TXID 1 and sends it. Nothing is left to do for
            // the model's first read transaction and pass.
            "ready" => {
                self.step(Step::Configure(Tuning::MODEL))?;
                self.boot_until_live(OWNER)?;
                self.step(Step::Claim(OWNER, actor()))?;
                while !self.status(OWNER, ACTOR).active {
                    let id = self
                        .io
                        .keys()
                        .next()
                        .copied()
                        .ok_or("the first activation stalled")?;
                    self.step_flight(id)?;
                }
                Ok(())
            }
            "firstAcquire" | "firstPass" | "walReset" | "bind" => Ok(()),
            "begin" | "handleRead" => {
                let write = d.name == "begin";
                self.step(Step::Invoke {
                    node: OWNER,
                    actor: actor(),
                    id: d.t,
                    write,
                })?;
                self.step(if write {
                    Step::Begin(d.t)
                } else {
                    Step::Handle(d.t)
                })
            }
            "spill" => self.step(Step::Spill(d.t)),
            "commit" => self.step(Step::Handle(d.t)),
            "rollback" => self.step(Step::Abort(d.t)),
            "capturerRelease" => self.step(Step::CaptureRelease(OWNER, actor())),
            "capturerAcquire" => self.step(Step::CaptureAcquire(OWNER, actor())),
            "capturePass" => self.step(Step::CapturePass(OWNER, actor(), d.snapshot)),
            "checkpoint" => self.step(Step::Checkpoint(OWNER, actor())),
            // Rust sends the next file by itself. It only waits after a failure.
            "uploadStart" => {
                if self.status(OWNER, ACTOR).retry_due {
                    self.step(Step::Timer(OWNER))?;
                }
                Ok(())
            }
            "uploadLand" => {
                for id in self.uploads_of(EPOCH, d.t) {
                    self.step(Step::Apply(id))?;
                }
                Ok(())
            }
            "uploadFail" => {
                for id in self.uploads_of(EPOCH, d.t) {
                    self.step(Step::Drop(id))?;
                }
                Ok(())
            }
            "uploadGiveUp" => {
                if let Some(id) = self.file_flight(OWNER, EPOCH, d.t) {
                    let applied = self.io[&id].result.is_some();
                    self.step(if applied {
                        Step::Lose(id)
                    } else {
                        Step::Timeout(id)
                    })?;
                }
                Ok(())
            }
            "uploadAck" => self.settle_upload(OWNER, EPOCH, d.t),
            // Bound and durable, so all that is left is the ownership check.
            "release" => {
                for _ in 0..8 {
                    if self.audit.call(d.t).and_then(super::Call::reply).is_some() {
                        return Ok(());
                    }
                    self.step_flight(self.check_flight(OWNER)?)?;
                }
                Err(format!("reply {} never left", d.t))
            }
            "crash" => self.step(Step::Crash(OWNER)),
            other => Err(format!("unsupported model command {other}")),
        }
    }
    fn pipeline_compare(&self, m: &PipeState) -> Result {
        let mut wanted = BTreeSet::new();
        for &k in &m.bucket {
            let file = m
                .files
                .get(k as usize - 1)
                .ok_or("the model stored a file it never built")?;
            wanted.insert((EPOCH, k, file.snapshot));
        }
        equal("objects in the bucket", self.object_names(), wanted)?;
        let through = |k: usize| -> Vec<u64> {
            m.files[..k]
                .iter()
                .flat_map(|f| f.commits.clone())
                .collect()
        };
        equal(
            "the bucket, read through SQLite",
            self.epoch_history(ACTOR, EPOCH)?,
            (!m.bucket.is_empty()).then(|| through(m.bucket.len())),
        )?;

        // Rust starts the next upload at once. The model takes a forced step for it.
        let mut flying = BTreeSet::new();
        for f in self.io.values().filter(|f| f.result.is_none()) {
            if let Operation::Put { key, .. } = &f.op
                && let Some(name) = parse_key(ACTOR, key)
            {
                flying.insert(name.txid);
            }
        }
        let inflight: BTreeSet<u64> = m.inflight.iter().copied().collect();
        if !inflight.is_subset(&flying) {
            return Err(format!(
                "uploads in flight: expected {inflight:?}, observed {flying:?}"
            ));
        }
        if m.attempt != 0 {
            equal("uploads in flight", flying, inflight)?;
        }

        equal("owner alive", self.booted(OWNER), m.alive)?;
        // Rust built TXID 1 while installing. The model's first forced steps build it.
        if !m.alive || m.files.is_empty() {
            return Ok(());
        }
        let host = self.nodes.get(&OWNER).ok_or("node not booted")?;
        let status = host.node.status(ACTOR);
        equal("database", host.views.get(ACTOR), Some(&m.commit_log))?;
        equal(
            "read transaction",
            self.reading(OWNER, ACTOR),
            m.reader >= 0,
        )?;
        equal("files stored", status.durable_txid, m.confirmed)?;

        let built: Vec<(u64, bool, u64)> = self
            .stored
            .iter()
            .filter_map(|(_, x)| match x {
                Notice::Built { name, seq, .. } => Some((name.txid, name.snapshot, *seq)),
                _ => None,
            })
            .collect();
        let expected: Vec<(u64, bool, u64)> = m
            .files
            .iter()
            .enumerate()
            .map(|(i, f)| ((i + 1) as u64, f.snapshot, through(i + 1).len() as u64))
            .collect();
        equal("files built", built, expected)?;

        for (&i, msg) in &m.msgs {
            if msg.status == 0 {
                continue;
            }
            let c = self
                .audit
                .call(i)
                .ok_or_else(|| format!("call {i} was not made"))?;
            let view = c.handled_view().map(|(_, v)| v);
            equal(&format!("call {i} view"), view, Some(&msg.view))?;
            if msg.status >= 2 {
                let bound = self.stored.iter().find_map(|(_, x)| match x {
                    Notice::Bound { reply, txid, .. } if *reply == i => Some(*txid),
                    _ => None,
                });
                // A file that is confirmed is forgotten, so a reply it covered binds to
                // the newest confirmed file, which is also stored.
                let later_stored = bound.is_some_and(|t| t > msg.bound && t <= m.confirmed);
                if !later_stored {
                    equal(&format!("call {i} tied to file"), bound, Some(msg.bound))?;
                }
            }
            if msg.status == 3 && c.reply().is_none() {
                return Err(format!("call {i} should have had its reply"));
            }
            // A batch leaves together, so Rust can be ahead only for a stored reply.
            if c.reply().is_some() && (msg.status < 2 || msg.bound > m.confirmed) {
                return Err(format!("call {i} had a reply before its file was stored"));
            }
        }
        Ok(())
    }
}

/// Follow one trace of `models/storage_pipeline_mbt.qnt` on a fresh cluster.
pub fn drive_pipeline(c: &mut Cluster, data: &str) -> Result<usize> {
    let trace: itf::Trace<PipeFrame> =
        itf::trace_from_str(data).map_err(|e| format!("invalid ITF: {e}"))?;
    if trace
        .states
        .first()
        .is_none_or(|s| s.value.driver.name != "ready")
    {
        return Err("expected a trace of storage_pipeline_mbt.qnt".into());
    }
    for (i, state) in trace.states.iter().enumerate() {
        let frame = &state.value;
        c.pipeline_step(frame)
            .and_then(|()| c.pipeline_compare(&frame.s))
            .map_err(|e| format!("ITF state {i}, {:?}: {e}", frame.driver))?;
    }
    Ok(trace.states.len())
}
