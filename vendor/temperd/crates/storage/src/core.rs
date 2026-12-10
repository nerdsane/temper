//! Storage decisions. [`Storage::step`] takes a clock sample and an event and returns
//! effects. It performs no I/O, reads no clock and spawns nothing, the same form as
//! `Ownership`, so a simulator can replay any order of events and a model can be
//! checked against it.
use crate::{
    Config,
    names::{Name, Plan, list_prefix, object_key, parse_key, plan_restore},
};
use std::collections::{BTreeMap, VecDeque};
use temperd_ownership::{
    Activation, Now, Process, Request, RequestId,
    store::{Condition, Operation, Response},
};
use temperd_probe::Reached;

mod probe;
mod validate;
pub use probe::Probe;

/// A change file ready for the bucket.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Built {
    pub txid: u64,
    pub snapshot: bool,
    /// The commit this file brings the database up to.
    pub seq: u64,
    pub bytes: Vec<u8>,
    pub checksum: String,
}

#[derive(Clone, Debug)]
pub enum Event {
    /// Ownership has confirmed this activation. Start a restore or reuse the local file.
    Activate(Activation),
    /// The database is ready, and this is its TXID 1.
    Installed {
        activation: Activation,
        file: Built,
    },
    /// A later pass of the capturer produced this file.
    Built {
        activation: Activation,
        file: Built,
    },
    /// A handler finished. Its reply needs every commit up to `seq` to be saved.
    Handled {
        activation: Activation,
        reply: u64,
        seq: u64,
    },
    Completed(RequestId, Response),
    /// A request may have timed out, or a retry may be due.
    Timer,
    /// Stop admitting handlers: the next file is the final snapshot.
    Closing(Activation),
    /// The final snapshot is stored and the actor is unloaded but still owned here.
    Evicted(Activation),
    /// Forget this actor's activation, for example after a failed ownership check.
    Discard(String),
    /// The process stopped serving. Nothing local may be trusted again.
    Stopped,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    Send(Request),
    /// Open the local database: its last eviction saved everything and nobody owned since.
    Reuse(Activation),
    /// Build the local database from these objects. No plan means a new actor.
    Install {
        activation: Activation,
        plan: Option<Plan>,
        objects: Vec<Vec<u8>>,
    },
    /// Handlers may run.
    Restored {
        activation: Activation,
        txid: u64,
    },
    /// This reply's changes are all in files through this TXID.
    Bound {
        activation: Activation,
        reply: u64,
        txid: u64,
    },
    /// The bucket holds every file through this TXID.
    Durable {
        activation: Activation,
        txid: u64,
    },
    /// Everything is stored, including the final snapshot. Eviction or handoff may finish.
    FinalStored(Activation),
    Failed {
        activation: Activation,
        reason: String,
    },
}

#[derive(Clone, Debug)]
enum Stage {
    Listing {
        keys: Vec<Name>,
    },
    Fetching {
        plan: Plan,
        objects: Vec<Vec<u8>>,
    },
    /// Waiting for the caller to build the local database.
    Installing,
    Active,
}

/// A file moves at this rate or better, or its request counts as lost.
const SLOWEST_BYTES_PER_MS: u64 = 4 << 10;

/// How long a request may take. A file may need longer than a small request, and a fixed limit
/// would retry a large file forever: every attempt would run out of time, and the replies
/// behind it would never leave. A read may fetch any file, so it gets time for the largest.
fn request_ms(operation: &Operation, largest_file: u64, base_ms: u64) -> u64 {
    let bytes = match operation {
        Operation::Put { bytes, .. } => bytes.len() as u64,
        Operation::Get { .. } => largest_file,
        Operation::List { .. } | Operation::Delete { .. } => 0,
    };
    base_ms.saturating_add(bytes / SLOWEST_BYTES_PER_MS)
}

#[derive(Clone, Debug)]
enum Sending {
    List(Option<String>),
    Fetch,
    Upload,
    ReadBack,
}

#[derive(Debug)]
struct Actor {
    activation: Activation,
    stage: Stage,
    /// What a retry will resend, and when.
    backoff: Option<(Sending, u64)>,
    attempts: u32,
    in_flight: bool,
    /// Newest TXID built, and the newest commit in any built file.
    built_txid: u64,
    built_seq: u64,
    committed_seq: u64,
    durable_txid: u64,
    durable_seq: Option<u64>,
    /// The commit the database stood at when this activation got it, which earlier files hold.
    restored_seq: u64,
    /// Built, not yet confirmed. The front one is the one being uploaded.
    files: VecDeque<Built>,
    /// The commit each unconfirmed file brings the database up to, and the newest
    /// confirmed one, which covers every commit before it.
    covers: BTreeMap<u64, u64>,
    /// Handled, not yet in a file. In handling order.
    unbound: VecDeque<(u64, u64)>,
    files_since_snapshot: u64,
    bytes_since_snapshot: u64,
    closing: bool,
    final_stored: bool,
}

/// What a test can compare with a model. A read-only view of an activation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Status {
    pub active: bool,
    pub closing: bool,
    pub final_stored: bool,
    pub built_txid: u64,
    pub built_seq: u64,
    pub committed_seq: u64,
    pub durable_txid: u64,
    pub durable_seq: u64,
    /// The commit the database stood at when this activation got it.
    pub restored_seq: u64,
    /// The file being uploaded or waiting to be retried. Zero when none.
    pub sending: u64,
    pub retry_due: bool,
}

#[derive(Debug)]
pub struct Storage {
    process: Process,
    config: Config,
    next: u64,
    actors: BTreeMap<String, Actor>,
    pending: BTreeMap<RequestId, (u64, Activation, Sending)>,
    /// The epoch this process last evicted each actor at. Only ever in memory: after
    /// a restart the local disk may have lost commits this would vouch for.
    reuse: BTreeMap<String, u64>,
    out: Vec<Effect>,
    reached: Reached<Probe>,
}

/// A claim at `epoch` reuses the local files a process evicted at `marker`: every claim raises the epoch by one, so a
/// match means nobody claimed since.
fn reuses(marker: Option<u64>, epoch: u64) -> bool {
    marker.is_some_and(|evicted| evicted.checked_add(1) == Some(epoch))
}

impl Storage {
    #[must_use]
    pub const fn new(process: Process, config: Config) -> Self {
        Self {
            process,
            config,
            next: 0,
            actors: BTreeMap::new(),
            pending: BTreeMap::new(),
            reuse: BTreeMap::new(),
            out: vec![],
            reached: Reached::new(),
        }
    }
    /// The probes this process has taken.
    pub fn probes(&self) -> impl Iterator<Item = Probe> + '_ {
        self.reached.iter()
    }
    /// The probes taken, one bit each.
    #[must_use]
    pub const fn probe_bits(&self) -> u64 {
        self.reached.bits()
    }
    /// Record a code probe. Never changes what the core decides.
    fn hit(&mut self, p: Probe) {
        self.reached.hit(p);
    }
    #[must_use]
    pub fn activation(&self, actor: &str) -> Option<&Activation> {
        self.actors.get(actor).map(|a| &a.activation)
    }
    pub fn actors(&self) -> impl Iterator<Item = &Activation> {
        self.actors.values().map(|a| &a.activation)
    }
    /// Some actor here is not active: `status(&a.actor).active` is false for one of `actors()`, read in one walk.
    /// Each is held under its own activation's name (`activate`), so no lookup is needed.
    #[must_use]
    pub fn any_inactive(&self) -> bool {
        self.actors
            .values()
            .any(|a| !matches!(a.stage, Stage::Active))
    }
    #[must_use]
    pub fn status(&self, actor: &str) -> Status {
        let Some(a) = self.actors.get(actor) else {
            return Status::default();
        };
        Status {
            active: matches!(a.stage, Stage::Active),
            closing: a.closing,
            final_stored: a.final_stored,
            built_txid: a.built_txid,
            built_seq: a.built_seq,
            committed_seq: a.committed_seq,
            durable_txid: a.durable_txid,
            durable_seq: a.durable_seq.unwrap_or(0),
            restored_seq: a.restored_seq,
            sending: a.files.front().map_or(0, |f| f.txid),
            retry_due: a.backoff.is_some(),
        }
    }
    /// The activation a pending request belongs to. For observers only.
    #[must_use]
    pub fn request_owner(&self, id: RequestId) -> Option<&Activation> {
        self.pending.get(&id).map(|(_, a, _)| a)
    }
    /// The epoch this process last evicted `actor` at. For observers only.
    #[must_use]
    pub fn reuse_marker(&self, actor: &str) -> Option<u64> {
        self.reuse.get(actor).copied()
    }
    /// A claim of `actor` at `epoch` would reuse this process's local files of it rather than restore from the bucket,
    /// by the rule `activate` claims by. For observers only.
    #[must_use]
    pub fn reuses(&self, actor: &str, epoch: u64) -> bool {
        reuses(self.reuse.get(actor).copied(), epoch)
    }
    /// A handler may run: this activation has its database and has not begun closing.
    #[must_use]
    pub fn may_handle(&self, a: &Activation) -> bool {
        self.held(a)
            .is_some_and(|s| matches!(s.stage, Stage::Active) && !s.closing)
    }
    /// All replies are in files and nothing is left to upload, so the actor can close.
    #[must_use]
    pub fn may_close(&self, a: &Activation) -> bool {
        self.may_handle(a)
            && self
                .held(a)
                .is_some_and(|s| s.unbound.is_empty() && s.files.is_empty())
    }
    #[must_use]
    pub fn may_finish_closing(&self, a: &Activation) -> bool {
        self.held(a).is_some_and(|s| s.final_stored)
    }
    /// There are commits not in a file, and the uploader is free to take a new one.
    /// Waiting here is what batches commits while an upload is in flight.
    #[must_use]
    pub fn wants_capture(&self, actor: &str) -> bool {
        self.actors.get(actor).is_some_and(|a| {
            matches!(a.stage, Stage::Active) && a.files.is_empty() && a.committed_seq > a.built_seq
        })
    }
    /// The TXID and kind of the next file. The snapshot rule is decided here so the
    /// caller only ever carries it out.
    #[must_use]
    pub fn next_file(&self, a: &Activation, force_snapshot: bool) -> Option<(u64, bool)> {
        let s = self.held(a)?;
        let due = s.files_since_snapshot >= self.config.snapshot_files
            || s.bytes_since_snapshot >= self.config.snapshot_bytes;
        Some((s.built_txid + 1, force_snapshot || due))
    }
    /// Delay until the next timer. Sample the clock again after waking or resuming.
    #[must_use]
    pub fn next_wakeup_ms(&self, now: Now) -> Option<u64> {
        let requests = self.pending.values().map(|(at, _, _)| *at);
        let retries = self
            .actors
            .values()
            .filter_map(|a| a.backoff.as_ref().map(|(_, at)| *at));
        requests
            .chain(retries)
            .min()
            .map(|at| at.saturating_sub(now.mono_ms))
    }

    pub fn step(&mut self, now: Now, event: Event) -> Vec<Effect> {
        match event {
            Event::Activate(a) => self.activate(now, a),
            Event::Installed { activation, file } => {
                if let Some(s) = self.held_mut(&activation) {
                    s.stage = Stage::Active;
                    s.restored_seq = file.seq;
                    self.out.push(Effect::Restored {
                        activation: activation.clone(),
                        txid: file.txid,
                    });
                    self.built(now, &activation, file);
                }
            }
            Event::Built { activation, file } => self.built(now, &activation, file),
            Event::Handled {
                activation,
                reply,
                seq,
            } => self.handled(&activation, reply, seq),
            Event::Completed(id, response) => self.completed(now, id, response),
            Event::Timer => self.timer(now),
            Event::Closing(a) => {
                if let Some(s) = self.held_mut(&a) {
                    s.closing = true;
                    // The newest file is already a stored snapshot of every commit, so a final one would hold nothing
                    // more, and whoever lists the files would take it for a commit (v2's own patch).
                    if matches!(s.stage, Stage::Active)
                        && !s.final_stored
                        && s.files.is_empty()
                        && s.files_since_snapshot == 0
                        && s.built_seq == s.committed_seq
                    {
                        s.final_stored = true;
                        self.hit(Probe::FinalStored);
                        self.out.push(Effect::FinalStored(a));
                    }
                }
            }
            Event::Evicted(a) => {
                if self.held(&a).is_some() {
                    self.reuse.insert(a.actor.clone(), a.epoch);
                    self.discard(&a.actor);
                }
            }
            Event::Discard(actor) => self.discard(&actor),
            Event::Stopped => {
                self.actors.clear();
                self.pending.clear();
                self.reuse.clear();
            }
        }
        std::mem::take(&mut self.out)
    }

    fn held(&self, a: &Activation) -> Option<&Actor> {
        self.actors.get(&a.actor).filter(|s| s.activation == *a)
    }
    fn held_mut(&mut self, a: &Activation) -> Option<&mut Actor> {
        self.actors.get_mut(&a.actor).filter(|s| s.activation == *a)
    }
    fn discard(&mut self, actor: &str) {
        self.actors.remove(actor);
        self.pending.retain(|_, (_, a, _)| a.actor != actor);
    }
    fn send(&mut self, now: Now, a: &Activation, sending: Sending, operation: Operation) {
        self.next += 1;
        let id = RequestId {
            process: self.process,
            sequence: self.next,
        };
        let deadline = now.mono_ms.saturating_add(request_ms(
            &operation,
            self.config.max_db_bytes,
            self.config.timing.request_ms,
        ));
        self.pending.insert(id, (deadline, a.clone(), sending));
        if let Some(s) = self.held_mut(a) {
            s.in_flight = true;
        }
        self.out.push(Effect::Send(Request { id, operation }));
    }

    // ---- Restore ----

    fn activate(&mut self, now: Now, a: Activation) {
        let reusable = reuses(self.reuse.remove(&a.actor), a.epoch);
        self.discard(&a.actor);
        let stage = if reusable {
            Stage::Installing
        } else {
            Stage::Listing { keys: vec![] }
        };
        self.actors.insert(
            a.actor.clone(),
            Actor {
                activation: a.clone(),
                stage,
                backoff: None,
                attempts: 0,
                in_flight: false,
                built_txid: 0,
                built_seq: 0,
                committed_seq: 0,
                durable_txid: 0,
                durable_seq: None,
                restored_seq: 0,
                files: VecDeque::new(),
                covers: BTreeMap::new(),
                unbound: VecDeque::new(),
                files_since_snapshot: 0,
                bytes_since_snapshot: 0,
                closing: false,
                final_stored: false,
            },
        );
        if reusable {
            self.hit(Probe::ReusedLocalFile);
            self.out.push(Effect::Reuse(a));
        } else {
            self.list(now, &a, None);
        }
    }
    fn list(&mut self, now: Now, a: &Activation, token: Option<String>) {
        self.send(
            now,
            a,
            Sending::List(token.clone()),
            Operation::list(list_prefix(&a.actor), token),
        );
    }
    fn fetch(&mut self, now: Now, a: &Activation) {
        let Some(s) = self.held(a) else { return };
        let Stage::Fetching { plan, objects } = &s.stage else {
            return;
        };
        let key = object_key(&a.actor, plan.objects[objects.len()]);
        self.send(now, a, Sending::Fetch, Operation::get(key));
    }
    fn listed(&mut self, now: Now, a: &Activation, keys: &[String], next: Option<String>) {
        let parsed: Option<Vec<Name>> = keys.iter().map(|k| parse_key(&a.actor, k)).collect();
        let Some(parsed) = parsed else {
            self.hit(Probe::UnknownObjectName);
            self.fail(a, "the actor's folder holds an object with an unknown name");
            return;
        };
        let Some(s) = self.held_mut(a) else { return };
        let Stage::Listing { keys: seen } = &mut s.stage else {
            return;
        };
        seen.extend(parsed);
        if next.is_some() {
            self.hit(Probe::ListingPaged);
            self.list(now, a, next);
            return;
        }
        let listed = std::mem::take(seen);
        match plan_restore(&listed) {
            Some(plan) => {
                s.stage = Stage::Fetching {
                    plan,
                    objects: vec![],
                };
                self.hit(Probe::RestoreFromBucket);
                self.fetch(now, a);
            }
            None => {
                s.stage = Stage::Installing;
                self.hit(Probe::NewActor);
                self.out.push(Effect::Install {
                    activation: a.clone(),
                    plan: None,
                    objects: vec![],
                });
            }
        }
    }
    fn fetched(&mut self, now: Now, a: &Activation, bytes: Vec<u8>) {
        let Some(s) = self.held_mut(a) else { return };
        let Stage::Fetching { plan, objects } = &mut s.stage else {
            return;
        };
        objects.push(bytes);
        if objects.len() < plan.objects.len() {
            self.fetch(now, a);
            return;
        }
        let Stage::Fetching { plan, objects } = std::mem::replace(&mut s.stage, Stage::Installing)
        else {
            unreachable!("matched just above")
        };
        self.out.push(Effect::Install {
            activation: a.clone(),
            plan: Some(plan),
            objects,
        });
    }

    // ---- Uploader. One file at a time, in TXID order. ----

    fn built(&mut self, now: Now, a: &Activation, file: Built) {
        let Some(s) = self.held_mut(a) else { return };
        if file.snapshot {
            s.files_since_snapshot = 0;
            s.bytes_since_snapshot = 0;
        } else {
            s.files_since_snapshot += 1;
            s.bytes_since_snapshot += file.bytes.len() as u64;
        }
        s.built_txid = file.txid;
        s.built_seq = s.built_seq.max(file.seq);
        s.committed_seq = s.committed_seq.max(file.seq);
        s.covers.insert(file.txid, file.seq);
        s.files.push_back(file);
        let idle = !s.in_flight && s.backoff.is_none();
        self.bind(a);
        if idle {
            self.upload(now, a);
        } else {
            self.hit(Probe::FileQueuedBehindUpload);
        }
    }
    fn upload(&mut self, now: Now, a: &Activation) {
        let Some(s) = self.held(a) else { return };
        let Some(file) = s.files.front() else { return };
        let name = Name {
            epoch: a.epoch,
            txid: file.txid,
            snapshot: file.snapshot,
        };
        let operation = Operation::put_checked(
            object_key(&a.actor, name),
            Condition::Absent,
            file.bytes.clone(),
            file.checksum.clone(),
        );
        self.send(now, a, Sending::Upload, operation);
    }
    /// The bucket has the front file. Bytes never change, so this needs no more checks.
    fn stored(&mut self, now: Now, a: &Activation) {
        let Some(s) = self.held_mut(a) else { return };
        let Some(file) = s.files.pop_front() else {
            return;
        };
        s.durable_txid = s.durable_txid.max(file.txid);
        s.durable_seq = Some(s.durable_seq.map_or(file.seq, |d| d.max(file.seq)));
        s.covers.retain(|&t, _| t >= file.txid);
        self.out.push(Effect::Durable {
            activation: a.clone(),
            txid: file.txid,
        });
        let Some(s) = self.held_mut(a) else { return };
        if s.files.is_empty() {
            if s.closing && !s.final_stored {
                s.final_stored = true;
                self.hit(Probe::FinalStored);
                self.out.push(Effect::FinalStored(a.clone()));
            }
        } else {
            self.upload(now, a);
        }
    }
    fn read_back(&mut self, now: Now, a: &Activation) {
        let Some(s) = self.held(a) else { return };
        let Some(file) = s.files.front() else { return };
        let name = Name {
            epoch: a.epoch,
            txid: file.txid,
            snapshot: file.snapshot,
        };
        self.send(
            now,
            a,
            Sending::ReadBack,
            Operation::get(object_key(&a.actor, name)),
        );
    }
    /// A request failed. Wait, then send it again. A file keeps its bytes for good.
    fn back_off(&mut self, now: Now, a: &Activation, sending: Sending) {
        self.hit(match sending {
            Sending::List(_) => Probe::ListRetried,
            Sending::Fetch => Probe::FetchRetried,
            Sending::Upload => Probe::UploadRetried,
            Sending::ReadBack => Probe::ReadBackRetried,
        });
        let (base, most) = (self.config.retry_base_ms, self.config.retry_max_ms);
        let Some(s) = self.held_mut(a) else { return };
        let delay = base.saturating_mul(1 << s.attempts.min(20)).min(most);
        s.attempts += 1;
        s.backoff = Some((sending, now.mono_ms.saturating_add(delay)));
    }
    fn timer(&mut self, now: Now) {
        let expired: Vec<RequestId> = self
            .pending
            .iter()
            .filter(|(_, (at, _, _))| *at <= now.mono_ms)
            .map(|(id, _)| *id)
            .collect();
        for id in expired {
            self.hit(Probe::RequestTimedOut);
            self.completed(now, id, Response::Failed("request timed out".into()));
        }
        let due: Vec<Activation> = self
            .actors
            .values()
            .filter(|s| s.backoff.as_ref().is_some_and(|(_, at)| *at <= now.mono_ms))
            .map(|s| s.activation.clone())
            .collect();
        for a in due {
            let Some(s) = self.held_mut(&a) else { continue };
            match s.backoff.take().map(|(sending, _)| sending) {
                Some(Sending::List(token)) => self.list(now, &a, token),
                Some(Sending::Fetch) => self.fetch(now, &a),
                Some(Sending::Upload) => self.upload(now, &a),
                Some(Sending::ReadBack) => self.read_back(now, &a),
                None => {}
            }
        }
    }
    fn completed(&mut self, now: Now, id: RequestId, response: Response) {
        let response = response.unless_refused();
        let Some((_, a, sending)) = self.pending.remove(&id) else {
            return;
        };
        let Some(s) = self.held_mut(&a) else { return };
        s.in_flight = false;
        if !matches!(response, Response::Failed(_)) {
            s.attempts = 0;
        }
        match (sending, response) {
            (Sending::List(_), Response::Listed { keys, next }) => {
                self.listed(now, &a, &keys, next);
            }
            (Sending::Fetch, Response::Found { bytes, .. }) => self.fetched(now, &a, bytes),
            // A confirmed object stays. Carrying on without it could lose data.
            (Sending::Fetch, Response::Missing) => {
                self.hit(Probe::ListedObjectGone);
                self.fail(&a, "a listed object is gone");
            }
            (Sending::Upload, Response::Stored { .. }) => self.stored(now, &a),
            // An earlier attempt whose response was lost may have stored it. Look.
            (Sending::Upload, Response::Conflict | Response::Contended) => {
                self.hit(Probe::UploadConflict);
                self.read_back(now, &a);
            }
            (Sending::ReadBack, Response::Found { bytes, .. }) => {
                let same = self
                    .held(&a)
                    .and_then(|s| s.files.front())
                    .is_some_and(|f| f.bytes == bytes);
                if same {
                    self.hit(Probe::UploadFoundStored);
                    self.stored(now, &a);
                } else {
                    self.hit(Probe::UploadFoundDifferent);
                    self.fail(&a, "a different file is stored under this TXID");
                }
            }
            (Sending::ReadBack, Response::Missing) => {
                self.hit(Probe::UploadReadBackMissing);
                self.upload(now, &a);
            }
            (sending, _) => self.back_off(now, &a, sending),
        }
    }
    fn fail(&mut self, a: &Activation, reason: &str) {
        self.out.push(Effect::Failed {
            activation: a.clone(),
            reason: reason.into(),
        });
    }

    // ---- Tying replies to files ----

    /// A reply can only be tied to a TXID once a file holds its commits. Until the
    /// capturer has run, the file a commit will land in is not yet known.
    fn handled(&mut self, a: &Activation, reply: u64, seq: u64) {
        let Some(s) = self.held_mut(a) else { return };
        s.committed_seq = s.committed_seq.max(seq);
        s.unbound.push_back((reply, seq));
        self.bind(a);
    }
    fn bind(&mut self, a: &Activation) {
        let Some(s) = self.held_mut(a) else { return };
        let mut bound = vec![];
        let mut to_stored = false;
        while let Some(&(reply, seq)) = s.unbound.front() {
            // The first file that holds this commit. A file already confirmed and
            // forgotten is covered by the newest confirmed one, which is also stored.
            let Some(txid) = s.covers.iter().find(|(_, c)| **c >= seq).map(|(t, _)| *t) else {
                break;
            };
            s.unbound.pop_front();
            to_stored |= txid <= s.durable_txid;
            bound.push((reply, txid));
        }
        if to_stored {
            self.hit(Probe::BoundToStoredFile);
        }
        for (reply, txid) in bound {
            self.out.push(Effect::Bound {
                activation: a.clone(),
                reply,
                txid,
            });
        }
    }
}
