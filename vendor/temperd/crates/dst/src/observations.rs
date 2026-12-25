//! Record facts from a fresh execution of a scheduler trace. Model expectations
//! never enter this path. One actor and two nodes are in scope.
use super::exec::SimActor;
use super::replay::{apply, parse_file_key, read_image, rebuild_state};
use super::{Call, Cluster, Effect, IoId, Operation, Response, Step, owns};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use temperd_ownership::{LEASE_MS, Owner, OwnerLookup, actor_prefix, owner_key};
use temperd_storage::names::{Name, Plan, object_key, parse_key, plan_restore};

#[derive(Debug, Serialize)]
pub struct Journal {
    format: &'static str,
    actor: String,
    steps: usize,
    observations: Vec<Record>,
    /// A restore in progress on each node.
    #[serde(skip)]
    restores: BTreeMap<u64, Restoring>,
    /// Every file sent, by epoch and TXID, and what the last one sent and the last one
    /// stored in each epoch rebuilt to. A file that adds nothing is not a model action.
    #[serde(skip)]
    sent: BTreeMap<u64, BTreeMap<u64, Vec<u8>>>,
    #[serde(skip)]
    announced: BTreeMap<u64, Vec<u64>>,
    #[serde(skip)]
    landed: BTreeMap<u64, Vec<u64>>,
}
#[derive(Debug, Default)]
struct Restoring {
    listed: Vec<Name>,
    /// The plan, once the listing has finished.
    plan: Option<Plan>,
    /// Each of the plan's objects that has come, by its place in the plan: a restore asks for several at once, and
    /// they may come in any order (v2's own patch, t-v2-large-actor-read).
    fetched: BTreeMap<usize, Vec<u8>>,
}
#[derive(Debug, Serialize)]
struct Record {
    step: usize,
    node: u64,
    #[serde(flatten)]
    fact: Fact,
}
#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Fact {
    Start,
    Tick,
    Pause,
    Resume,
    Crash,
    ReadClaim {
        owner: u64,
        epoch: u64,
    },
    RetryClaim,
    ResolveRead {
        owner: u64,
        epoch: u64,
    },
    ResolvedKnown {
        epoch: u64,
    },
    Claim {
        owner: u64,
        epoch: u64,
    },
    Handoff {
        epoch: u64,
    },
    ClaimKnown {
        epoch: u64,
    },
    Restore {
        epoch: u64,
        view: Vec<u64>,
    },
    Installed {
        epoch: u64,
        view: Vec<u64>,
    },
    InitialUpload {
        epoch: u64,
        view: Vec<u64>,
    },
    Upload {
        epoch: u64,
        view: Vec<u64>,
    },
    Stored {
        epoch: u64,
        view: Vec<u64>,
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
    Route {
        owner: u64,
    },
}
type Result<T> = std::result::Result<T, String>;

impl Journal {
    fn add(&mut self, node: u64, fact: Fact) {
        self.observations.push(Record {
            step: self.steps,
            node,
            fact,
        });
    }
    pub(super) fn new(actor: &str) -> Self {
        Self {
            format: "temperd-observations-v1",
            actor: actor.into(),
            steps: 0,
            observations: vec![],
            restores: BTreeMap::new(),
            sent: BTreeMap::new(),
            announced: BTreeMap::new(),
            landed: BTreeMap::new(),
        }
    }
    pub(super) fn record_step<A: SimActor>(
        &mut self,
        c: &mut Cluster<A>,
        step: &Step,
    ) -> Result<()> {
        self.steps = c.trace.len() + 1;
        self.run_step(c, step)
            .map_err(|e| format!("step {} {step:?}: {e}", self.steps))
    }
    fn in_projection<A: SimActor>(&self, c: &Cluster<A>, step: &Step) -> Result<()> {
        let node = match step {
            Step::Boot(n)
            | Step::Crash(n)
            | Step::Pause(n)
            | Step::Resume(n)
            | Step::Claim(n, _)
            | Step::Handoff(n, _)
            | Step::Capture(n, _, _)
            | Step::Close(n, _)
            | Step::Invoke { node: n, .. } => Some(*n),
            Step::Apply(id) | Step::Deliver(id) | Step::Lose(id) => Some(id.process().node),
            _ => None,
        };
        if node.is_some_and(|n| !(1..=2).contains(&n)) {
            return Err("only nodes 1 and 2 are modeled".into());
        }
        match step {
            Step::Claim(_, actor)
            | Step::Handoff(_, actor)
            | Step::Capture(_, actor, _)
            | Step::Close(_, actor)
            | Step::Invoke { actor, .. }
                if actor != &self.actor =>
            {
                return Err("multiple actors are outside this projection".into());
            }
            Step::SkewWall(..) | Step::Timer(_) | Step::Drop(_) => {
                return Err(
                    "clock skew, local deadlines and dropped requests are outside this projection"
                        .into(),
                );
            }
            Step::Configure(_)
            | Step::Begin(_)
            | Step::Spill(_)
            | Step::Abort(_)
            | Step::CaptureRelease(..)
            | Step::CaptureAcquire(..)
            | Step::CapturePass(..)
            | Step::Checkpoint(..)
            | Step::PowerLoss(..)
            | Step::Evict(..)
            | Step::Corrupt(_)
            | Step::Timeout(_)
            | Step::ApplyHiding(..) => {
                return Err("what happens inside a node is outside this projection".into());
            }
            Step::Advance(ms) if ![LEASE_MS / 2, LEASE_MS, LEASE_MS + 1].contains(ms) => {
                return Err("time advance cannot be mapped to model lease ticks".into());
            }
            Step::Lose(id) => {
                let landed_claim = c.io.get(id).is_some_and(|f| {
                    matches!(
                        (&f.op, &f.result),
                        (Operation::Put { key, bytes, .. }, Some(Response::Stored { .. }))
                            if key == &owner_key(&self.actor)
                                && serde_json::from_slice::<Owner>(bytes)
                                    .is_ok_and(|o| o.holder == Some(id.process()))
                    )
                });
                if !landed_claim {
                    return Err("only loss of a successful claim CAS response is modeled".into());
                }
            }
            _ => {}
        }
        Ok(())
    }
    fn run_step<A: SimActor>(&mut self, c: &mut Cluster<A>, step: &Step) -> Result<()> {
        self.in_projection(c, step)?;
        let mut readback = false;
        let mut check_callback = false;
        let existing: BTreeSet<_> = c.io.keys().copied().collect();
        let before = c.notices.len();
        // Observe the callback before effects generated by that callback. A
        // response delivered to a crashed or restarted process has no recipient.
        if let Step::Deliver(id) = step {
            let f = c.io.get(id).ok_or("unknown delivery")?;
            if let IoId::Core(req) = *id
                && let Some(host) = c.nodes.get(&req.process.node)
                && host.node.process() == req.process
            {
                let lookup = host.node.ownership().owner_lookup(req);
                readback = matches!(lookup, Some(OwnerLookup::ReadBack));
                check_callback = matches!(lookup, Some(OwnerLookup::Check(..)));
                if check_callback {
                    self.add(req.process.node, Fact::CheckResponse { seq: req.sequence });
                } else if matches!(
                    (&f.op, &f.result),
                    (Operation::Put { key, .. }, Some(Response::Conflict | Response::Contended))
                        if key == &owner_key(&self.actor)
                ) {
                    self.add(req.process.node, Fact::RetryClaim);
                }
            }
        }
        c.apply_step(step.clone())?;
        match step {
            Step::Pause(n) => self.add(*n, Fact::Pause),
            Step::Resume(n) => self.add(*n, Fact::Resume),
            Step::Crash(n) => self.add(*n, Fact::Crash),
            Step::Advance(ms) => {
                for _ in 0..ms / (LEASE_MS / 2) {
                    self.add(0, Fact::Tick);
                }
            }
            Step::Invoke { id, .. } => {
                let call = c.audit.call(*id).ok_or("missing client invocation")?;
                self.add(
                    call.node,
                    Fact::Invoke {
                        op: *id,
                        write: call.write,
                    },
                );
            }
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
            Step::Apply(id) => self.applied(c, *id)?,
            _ => {}
        }
        self.effects(c, before, readback, check_callback)?;
        self.submissions(c, &existing)
    }
    fn effects<A: SimActor>(
        &mut self,
        c: &Cluster<A>,
        before: usize,
        readback: bool,
        check_callback: bool,
    ) -> Result<()> {
        for (n, e) in &c.notices[before..] {
            match e {
                Effect::LeaseReady => self.add(*n, Fact::Start),
                Effect::Restore(a) if readback => {
                    self.add(*n, Fact::ResolvedKnown { epoch: a.epoch });
                }
                Effect::Restore(a) => self.add(*n, Fact::ClaimKnown { epoch: a.epoch }),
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
                Effect::Route { node, .. } => self.add(*n, Fact::Route { owner: *node }),
                Effect::Unload { .. } if check_callback || readback => self.add(*n, Fact::Fence),
                Effect::Unload { reason, .. } => {
                    return Err(format!("unload outside projection: {reason}"));
                }
                Effect::Stopped(err) => return Err(format!("node stop outside projection: {err}")),
                Effect::HandedOff(_)
                | Effect::Evicted(_)
                | Effect::GaveUp { .. }
                | Effect::Rechecked { .. }
                | Effect::CheckAskedAgain { .. }
                | Effect::Lost(_) => {}
                Effect::Send(_) => return Err("I/O is recorded at submission".into()),
            }
        }
        Ok(())
    }
    fn submissions<A: SimActor>(
        &mut self,
        c: &Cluster<A>,
        existing: &BTreeSet<IoId>,
    ) -> Result<()> {
        for (&id, f) in &c.io {
            if existing.contains(&id) {
                continue;
            }
            let n = id.process().node;
            match id {
                IoId::Core(req) => {
                    if let Some(OwnerLookup::Check(a, batch)) = c
                        .nodes
                        .get(&n)
                        .and_then(|h| h.node.ownership().owner_lookup(req))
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
                IoId::Timers(_) => {}
                IoId::Storage(_) => {
                    if let Operation::Put { key, bytes, .. } = &f.op {
                        self.file_sent(c, n, key, bytes)?;
                    }
                }
                // A lookup is one read, with no effect on what ownership does, and so is an actor listing.
                IoId::Messaging(_) | IoId::Listing(_) => {}
            }
        }
        Ok(())
    }
    /// The model's upload names the whole history, so a fact gives what the file makes it.
    fn file_sent<A: SimActor>(
        &mut self,
        c: &Cluster<A>,
        n: u64,
        key: &str,
        bytes: &[u8],
    ) -> Result<()> {
        let file = self.my_file(key)?;
        let files = self.sent.entry(file.epoch).or_default();
        files.insert(file.txid, bytes.to_vec());
        let view = rebuild_state(files)?
            .ok_or("a file was sent with no TXID 1 before it")?
            .log;
        if self.announced.get(&file.epoch) == Some(&view) {
            return Ok(());
        }
        self.announced.insert(file.epoch, view.clone());
        if file.txid == 1 {
            let local = c
                .nodes
                .get(&n)
                .and_then(|h| h.views.get(&self.actor))
                .ok_or("TXID 1 was sent with no local database")?
                .clone();
            self.add(
                n,
                Fact::Installed {
                    epoch: file.epoch,
                    view: local,
                },
            );
            self.add(
                n,
                Fact::InitialUpload {
                    epoch: file.epoch,
                    view,
                },
            );
        } else {
            self.add(
                n,
                Fact::Upload {
                    epoch: file.epoch,
                    view,
                },
            );
        }
        Ok(())
    }
    fn my_file(&self, key: &str) -> Result<super::replay::FileKey> {
        parse_file_key(key)
            .filter(|f| f.actor_prefix == actor_prefix(&self.actor))
            .ok_or_else(|| format!("an upload outside this actor: {key}"))
    }
    /// A restore is one atomic read in the model, placed at the request that finishes it:
    /// the listing's last page for a new actor, otherwise the last GET.
    fn restore_progress<A: SimActor>(
        &mut self,
        c: &Cluster<A>,
        id: IoId,
        r: &Response,
    ) -> Result<()> {
        let IoId::Storage(req) = id else {
            return Ok(());
        };
        let n = req.process.node;
        // A dead process's response is discarded, so its restore never finishes.
        let Some(a) = c
            .nodes
            .get(&n)
            .filter(|h| h.node.process() == req.process)
            .and_then(|h| h.node.storage().request_owner(req))
        else {
            return Ok(());
        };
        let epoch = a.epoch;
        let finished = match (r, &c.io[&id].op) {
            (Response::Listed { keys, next }, Operation::List { prefix, .. }) => {
                let restoring = self.restores.entry(n).or_default();
                let names = keys.iter().filter_map(|k| parse_key(&a.actor, k));
                restoring.listed.extend(names);
                if next.is_some() {
                    false
                } else if !prefix.ends_with("/e") && !restoring.listed.iter().any(|n| n.txid == 1) {
                    // One epoch's folder with no TXID 1: the restore goes on to list every epoch.
                    restoring.listed.clear();
                    false
                } else {
                    restoring.plan = plan_restore(&restoring.listed);
                    restoring.plan.is_none()
                }
            }
            (Response::Found { bytes, .. }, Operation::Get { key }) => {
                let Some(restoring) = self.restores.get_mut(&n) else {
                    return Ok(());
                };
                let Some(plan) = &restoring.plan else {
                    return Ok(());
                };
                let Some(place) = plan
                    .objects
                    .iter()
                    .position(|name| object_key(&a.actor, *name) == *key)
                else {
                    return Ok(());
                };
                restoring.fetched.insert(place, bytes.clone());
                restoring.fetched.len() == plan.objects.len()
            }
            _ => false,
        };
        if finished {
            let done = self.restores.remove(&n).unwrap_or_default();
            let view = if done.fetched.is_empty() {
                vec![]
            } else {
                let image = apply(done.fetched.values().map(Vec::as_slice))?;
                read_image(image)?.log
            };
            self.add(n, Fact::Restore { epoch, view });
        }
        Ok(())
    }
    fn applied<A: SimActor>(&mut self, c: &Cluster<A>, id: IoId) -> Result<()> {
        let f = &c.io[&id];
        let r = f.result.as_ref().ok_or("missing store result")?;
        let n = id.process().node;
        match (id, &f.op, r) {
            (IoId::Core(req), Operation::Get { key }, _) if key == &owner_key(&self.actor) => {
                // A late GET for a dead node is read-only and its response is discarded.
                let Some(host) = c.nodes.get(&n).filter(|h| h.node.process() == req.process) else {
                    return Ok(());
                };
                let owner = r.clone().object::<Owner>()?.map(|(o, _)| o);
                let epoch = owner.as_ref().map_or(0, |o| o.epoch);
                let holder = owner.and_then(|o| o.holder).map_or(0, |p| p.node);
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
                    Some(OwnerLookup::ReadBack) => {
                        self.add(
                            n,
                            Fact::ResolveRead {
                                epoch,
                                owner: holder,
                            },
                        );
                        // The same read also drives the claim table when another node won.
                        if holder != 0 && holder != n {
                            self.add(
                                n,
                                Fact::ReadClaim {
                                    epoch,
                                    owner: holder,
                                },
                            );
                        }
                    }
                    Some(OwnerLookup::Claim) => self.add(
                        n,
                        Fact::ReadClaim {
                            epoch,
                            owner: holder,
                        },
                    ),
                    None => return Err("unclassified ownership GET in a live process".into()),
                }
            }
            (IoId::Core(_), Operation::Put { key, bytes, .. }, Response::Stored { .. })
                if key == &owner_key(&self.actor) =>
            {
                let o: Owner = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
                if let Some(p) = o.holder {
                    self.add(
                        n,
                        Fact::Claim {
                            owner: p.node,
                            epoch: o.epoch,
                        },
                    );
                } else {
                    self.add(n, Fact::Handoff { epoch: o.epoch });
                }
            }
            (IoId::Storage(_), Operation::Put { key, .. }, Response::Stored { .. }) => {
                let file = self.my_file(key)?;
                let files = self.sent.get(&file.epoch).ok_or("stored an unsent file")?;
                let through: BTreeMap<u64, Vec<u8>> = files
                    .range(..=file.txid)
                    .map(|(t, b)| (*t, b.clone()))
                    .collect();
                let view = rebuild_state(&through)?
                    .ok_or("stored a file with no TXID 1 before it")?
                    .log;
                if self.landed.get(&file.epoch) != Some(&view) {
                    self.landed.insert(file.epoch, view.clone());
                    self.add(
                        n,
                        Fact::Stored {
                            epoch: file.epoch,
                            view,
                        },
                    );
                }
            }
            (IoId::Storage(_), Operation::List { .. } | Operation::Get { .. }, _) => {
                self.restore_progress(c, id, r)?;
            }
            _ => {}
        }
        Ok(())
    }
}
