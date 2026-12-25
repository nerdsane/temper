//! Ownership decisions for the execution core.
//!
//! [`Ownership::step`] takes a clock sample and an event and returns effects.
//! It performs no I/O, reads no clock and spawns nothing. An executor runs the
//! returned requests, feeds back their responses and calls [`Now::sample`],
//! which reads time through the determinism SDK.
mod actor;
pub mod boot;
mod invariants;
mod lease;
pub mod probe;
mod seam;
pub mod store;

pub use seam::{APP_MARK, LeaseState, STATED_SKEW_MS, adoption_key, control_of};

use probe::Probe;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};
use std::time::UNIX_EPOCH;
use store::{Operation, Response};
use temper_sdk::determinism::time;
use temperd_probe::Reached;

pub const LEASE_MS: u64 = 10_000;
pub const RENEW_MS: u64 = 3_300;
/// A request still unanswered after this long has an unknown outcome.
pub const REQUEST_MS: u64 = 2_000;
/// Delay before repeating a renewal or check whose result was unknown.
pub const RETRY_MS: u64 = 250;

/// The core's timeouts. Production uses [`Timing::default`], which is the constants above.
/// A simulator varies them per run, because many lease bugs depend on how these compare
/// with each other and with clock skew.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Timing {
    pub lease_ms: u64,
    pub renew_ms: u64,
    pub request_ms: u64,
    pub retry_ms: u64,
}
impl Default for Timing {
    fn default() -> Self {
        Self {
            lease_ms: LEASE_MS,
            renew_ms: RENEW_MS,
            request_ms: REQUEST_MS,
            retry_ms: RETRY_MS,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Process {
    pub node: u64,
    /// The executor must allocate a fresh boot identity on every restart: see [`boot::Raise`].
    pub boot: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Now {
    pub wall_ms: u64,
    pub mono_ms: u64,
}

impl Now {
    /// Read both clocks once. Sample again after waking or resuming.
    #[must_use]
    pub fn sample() -> Self {
        let wall = time::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        Self {
            wall_ms: u64::try_from(wall.as_millis()).unwrap_or(u64::MAX),
            mono_ms: u64::try_from(time::monotonic().as_millis()).unwrap_or(u64::MAX),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Activation {
    pub actor: String,
    pub holder: Process,
    pub epoch: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct RequestId {
    pub process: Process,
    pub sequence: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub id: RequestId,
    pub operation: Operation,
}

/// `actors/<actor>/owner.json`. No holder means the actor was handed off.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Owner {
    pub holder: Option<Process>,
    pub epoch: u64,
}

/// `nodes/<node>.json`
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lease {
    pub address: String,
    pub loaded_actors: usize,
    pub holder: Process,
    pub revision: u64,
    pub expires_ms: u64,
    /// It was taken away, so this node can reply for nothing until it has adopted what it missed.
    #[serde(default)]
    pub revoked: bool,
    /// The actor types this node runs. Empty means it does not say, as a lease from an older library reads, and it is
    /// left out of the record then, so that node's lease is the same bytes as before.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actor_types: Vec<String>,
}

/// Storage and execution callbacks carry the activation they belong to.
/// How a write of a record to name no owner ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GiveUpResult {
    Stored,
    /// The record changed, or this node has the actor again.
    Changed,
    /// The write may have landed and a read could not tell, or this process has stopped.
    Unknown,
}

/// A read of an actor's owner record that a claim may start from instead of reading it again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OwnerRead {
    /// No record exists.
    Absent,
}

#[derive(Clone, Debug)]
pub enum Event {
    /// Start the node. `nonce` is drawn at random for this start alone, and its startup check writes it beside each
    /// step, so a read after a lost answer tells this start's own write from any other start's.
    Start {
        nonce: u128,
    },
    Timer,
    /// Claim an actor. `known` is a read of its owner record made elsewhere on this node, such as
    /// Messaging's lookup, for the claim to start from; `None` reads the record first. The claim's
    /// write is conditional either way, so a read gone stale conflicts and the claim reads again.
    Claim {
        actor: String,
        known: Option<OwnerRead>,
    },
    Restored {
        activation: Activation,
        txid: u64,
    },
    /// The handler has finished. Reply IDs are unique within an activation.
    Handled {
        activation: Activation,
        reply: u64,
        observed_txid: u64,
    },
    /// The epoch snapshot and all changes through txid are confirmed durable.
    Durable {
        activation: Activation,
        txid: u64,
    },
    /// Execution has stopped admission and saved the final snapshot.
    Handoff(Activation),
    /// Like `Handoff`, but this node stays the owner and reclaims at the next epoch.
    /// Ignored unless the activation is [`Ownership::idle`], so an actor holding a
    /// reply is never evicted.
    Evict(Activation),
    /// A full node refuses a message for an actor it does not hold, and the record still names
    /// it, so it writes the record to name no owner. `etag` and `epoch` are what a read found.
    /// The caller checks that Execution has no slot for the actor.
    GiveUp {
        actor: String,
        etag: String,
        epoch: u64,
    },
    StorageFailed(Activation),
    Completed(RequestId, Response),
    /// The start hook: read the owner record again, and whether the app has a control actor.
    Recheck(Activation),
    /// The machine here has adopted this change for this app.
    Adopt {
        app: String,
        change: u64,
    },
    /// Take this node's lease away.
    Revoke(u64),
    /// This node's lease was taken away, as whoever did it says.
    Revoked,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    Send(Request),
    LeaseReady,
    /// The process has stopped. Fail everything it holds.
    Stopped(String),
    Restore(Activation),
    Route {
        actor: String,
        node: u64,
        address: String,
    },
    /// These replies passed the ownership check `check`.
    Release {
        check: RequestId,
        activation: Activation,
        replies: Vec<u64>,
    },
    /// Discard this activation and fail its held replies, or fail the pending claim.
    Unload {
        actor: String,
        reason: String,
    },
    HandedOff(Activation),
    /// The actor is unloaded and the owner record still names this node.
    Evicted(Activation),
    GaveUp {
        actor: String,
        result: GiveUpResult,
    },
    /// What the start hook's recheck found. `control` is the app's control actor, if it has one.
    Rechecked {
        activation: Activation,
        still_owner: bool,
        control: Option<String>,
    },
    /// This process held this actor under this epoch and no longer does.
    Lost(Activation),
    /// The startup check asks a store request again: `step` names it and `failure` says what came back. Told for
    /// each retry, so a start the store holds up shows in the node's log rather than as a hang.
    CheckAskedAgain {
        step: &'static str,
        failure: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Mode {
    New,
    Starting,
    Live,
    Stopped,
}

#[derive(Debug)]
struct LiveLease {
    record: Lease,
    etag: String,
    expires_mono: u64,
    renew_at: u64,
}

#[derive(Debug)]
struct Actor {
    activation: Activation,
    etag: String,
    restored: bool,
    durable: Option<u64>,
    last_txid: u64,
    /// Handled replies in order, with the TXID each one observed.
    waiting: VecDeque<(u64, u64)>,
    checking: bool,
    /// Do not submit another check before this monotonic time.
    retry_at: Option<u64>,
    draining: bool,
    /// The start hook waits to hear from the owner record.
    rechecking: bool,
}

#[derive(Debug)]
enum Slot {
    Claiming,
    Held(Actor),
}

#[derive(Debug)]
enum Pending {
    Probe(lease::Probe),
    LeaseRead,
    LeaseWrite(lease::Proposal),
    LeaseResolve(lease::Proposal, u8),
    OwnerRead(String),
    PeerRead {
        actor: String,
        old: Owner,
        etag: String,
    },
    OwnerWrite(actor::Change),
    OwnerResolve(actor::Change, u8),
    GiveUpWrite {
        actor: String,
        target: Owner,
    },
    GiveUpResolve {
        actor: String,
        target: Owner,
        tries: u8,
    },
    Check {
        activation: Activation,
        batch: Vec<u64>,
        /// The durable TXID when this batch froze. Every member is at or below it.
        ready_txid: u64,
    },
    /// A check's read of this node's own lease record, before its read of the owner record.
    CheckLease {
        activation: Activation,
        batch: Vec<u64>,
        ready_txid: u64,
    },
    Recheck(Activation),
    ControlRead {
        activation: Activation,
        control: String,
    },
    RevokeRead {
        node: u64,
        tries: u8,
    },
    RevokeWrite {
        node: u64,
        tries: u8,
    },
    AdoptWrite {
        app: String,
        change: u64,
    },
    SweepList(seam::Sweep),
    SweepAdopted {
        sweep: seam::Sweep,
        node: u64,
    },
    SweepLease {
        sweep: seam::Sweep,
        node: u64,
    },
}

/// What a pending owner-record GET is deciding. For observers only.
#[derive(Debug)]
pub enum OwnerLookup<'a> {
    Claim,
    ReadBack,
    Check(&'a Activation, &'a [u64]),
}

#[derive(Debug)]
pub struct Ownership {
    address: String,
    actor_types: Vec<String>,
    process: Process,
    mode: Mode,
    lease: Option<LiveLease>,
    lease_busy: bool,
    actors: BTreeMap<String, Slot>,
    next: u64,
    pending: BTreeMap<RequestId, (u64, Pending)>,
    out: Vec<Effect>,
    reached: Reached<Probe>,
    timing: Timing,
    /// What the actor machine's seam asks of a node is on. See [`Ownership::with_seam`].
    seam: bool,
    /// This node's lease was taken away. It replies for nothing and claims nothing until it adopts.
    revoked: bool,
    /// The machine here has adopted what it missed, so this process may take a revoked lease up again.
    has_adopted: bool,
    to_adopt: Vec<(String, u64)>,
    /// Changes this node has adopted that some node may not have.
    watches: BTreeMap<(String, u64), seam::Watch>,
    /// What this start's startup check writes beside each step: the start's nonce.
    probe_mark: u128,
    /// A store request of the startup check was told it failed, so a refusal may be of its own write.
    probe_lost: bool,
    /// A lease write of this start had its answer lost, so the lease it reads next may be its own.
    lease_write_lost: bool,
    /// The startup check's request to ask again, and when.
    check_again_at: Option<(u64, lease::Again)>,
}

impl Ownership {
    pub fn new(process: Process, address: impl Into<String>) -> Self {
        Self::with_timing(process, address, Timing::default())
    }
    /// The actor types this node's leases list from now on.
    pub fn set_actor_types(&mut self, types: Vec<String>) {
        self.actor_types = types;
    }
    pub fn with_timing(process: Process, address: impl Into<String>, timing: Timing) -> Self {
        Self {
            timing,
            address: address.into(),
            actor_types: vec![],
            process,
            mode: Mode::New,
            lease: None,
            lease_busy: false,
            actors: BTreeMap::new(),
            next: 0,
            pending: BTreeMap::new(),
            out: vec![],
            reached: Reached::default(),
            seam: false,
            revoked: false,
            has_adopted: false,
            to_adopt: vec![],
            watches: BTreeMap::new(),
            probe_mark: 0,
            probe_lost: false,
            lease_write_lost: false,
            check_again_at: None,
        }
    }
    /// The probes this process has taken. See [`probe`].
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
    pub const fn process(&self) -> Process {
        self.process
    }
    #[must_use]
    pub fn owner_lookup(&self, id: RequestId) -> Option<OwnerLookup<'_>> {
        match &self.pending.get(&id)?.1 {
            Pending::OwnerRead(_) => Some(OwnerLookup::Claim),
            Pending::OwnerResolve(..) => Some(OwnerLookup::ReadBack),
            Pending::Check {
                activation, batch, ..
            } => Some(OwnerLookup::Check(activation, batch)),
            _ => None,
        }
    }
    #[must_use]
    pub fn is_live(&self) -> bool {
        self.mode == Mode::Live
    }
    /// This process has stopped for good, and only a new one can serve.
    #[must_use]
    pub fn has_stopped(&self) -> bool {
        self.mode == Mode::Stopped
    }
    /// This process is claiming `actor` or holds it, whatever stage its claim is at. For observers only.
    #[must_use]
    pub fn claims(&self, actor: &str) -> bool {
        self.actors.contains_key(actor)
    }
    #[must_use]
    pub fn may_handle(&self, a: &Activation) -> bool {
        matches!(self.actors.get(&a.actor), Some(Slot::Held(s)) if s.activation == *a && s.restored && !s.draining)
    }
    /// Restored, holding no reply, running no check and not handing off.
    #[must_use]
    pub fn idle(&self, a: &Activation) -> bool {
        matches!(self.actors.get(&a.actor), Some(Slot::Held(s)) if s.activation == *a && s.restored
            && s.waiting.is_empty() && !s.checking && !s.draining)
    }
    /// Delay until the next timer. Sample both clocks again after waking or resuming.
    #[must_use]
    pub fn next_wakeup_ms(&self, now: Now) -> Option<u64> {
        let requests = self
            .pending
            .values()
            .map(|(t, _)| t.saturating_sub(now.mono_ms));
        let retries = self.actors.values().filter_map(|slot| match slot {
            Slot::Held(a) => a.retry_at.map(|t| t.saturating_sub(now.mono_ms)),
            Slot::Claiming => None,
        });
        let again = self
            .check_again_at
            .as_ref()
            .map(|(at, _)| at.saturating_sub(now.mono_ms));
        let mut delay = requests
            .chain(retries)
            .chain(again)
            .chain(self.next_sweep_ms(now))
            .min();
        if let Some(l) = self.lease.as_ref().filter(|_| !self.revoked) {
            let renewing_a_lapsed_lease = self.seam && self.lease_expired(now);
            if renewing_a_lapsed_lease {
                if !self.lease_busy {
                    delay = Some(0);
                }
            } else {
                let mut d = l
                    .record
                    .expires_ms
                    .saturating_sub(now.wall_ms)
                    .min(l.expires_mono.saturating_sub(now.mono_ms));
                if !self.lease_busy {
                    d = d.min(l.renew_at.saturating_sub(now.mono_ms));
                }
                delay = Some(delay.map_or(d, |x| x.min(d)));
            }
        }
        delay
    }
    pub fn step(&mut self, now: Now, event: Event) -> Vec<Effect> {
        match event {
            Event::Start { nonce } if self.mode == Mode::New => self.start(now, nonce),
            Event::Timer => self.timer(now),
            Event::Completed(id, result) => self.complete(now, id, result),
            Event::Claim { actor, known } => self.claim(now, actor, known),
            Event::Restored { activation, txid } => {
                if let Some(a) = self.held_mut(&activation)
                    && !a.restored
                {
                    a.last_txid = txid;
                    a.restored = true;
                }
            }
            Event::Durable { activation, txid } => {
                if let Some(a) = self.held_mut(&activation)
                    && a.restored
                {
                    a.durable = Some(a.durable.map_or(txid, |old| old.max(txid)));
                    self.progress(now, &activation);
                }
            }
            Event::Handled {
                activation,
                reply,
                observed_txid,
            } => {
                if let Some(a) = self.held_mut(&activation)
                    && a.restored
                    && !a.draining
                {
                    if observed_txid < a.last_txid {
                        self.hit(Probe::RegressingTxid);
                        self.unload(activation.actor, "handler observed a regressing TXID");
                    } else {
                        a.last_txid = observed_txid;
                        a.waiting.push_back((reply, observed_txid));
                        self.progress(now, &activation);
                    }
                }
            }
            Event::StorageFailed(a) => {
                if self.held_mut(&a).is_some() {
                    self.unload(a.actor, "storage failed");
                }
            }
            Event::Handoff(activation) => {
                if let Some(a) = self.held_mut(&activation)
                    && a.restored
                    && !a.draining
                {
                    a.draining = true;
                    self.progress(now, &activation);
                }
            }
            Event::Evict(activation) => {
                if self.idle(&activation) {
                    self.actors.remove(&activation.actor);
                    self.out.push(Effect::Evicted(activation));
                } else {
                    self.hit(Probe::EvictRefused);
                }
            }
            Event::GiveUp { actor, etag, epoch } => self.give_up(now, actor, etag, epoch),
            Event::Start { .. } => {}
            Event::Recheck(activation) => self.recheck(now, &activation),
            Event::Adopt { app, change } => self.adopt(now, app, change),
            Event::Revoke(node) => self.revoke(now, node, seam::TRIES),
            Event::Revoked => self.heard_revoked(),
        }
        std::mem::take(&mut self.out)
    }
    fn claim(&mut self, now: Now, actor: String, known: Option<OwnerRead>) {
        if self.stops_at_expiry(now) {
            self.hit(Probe::LeaseExpiredAtClaim);
            self.stop("lease expired");
        }
        if !self.is_live() || self.revoked {
            self.hit(Probe::ClaimWhileNotServing);
            self.out.push(Effect::Unload {
                actor,
                reason: "this node is not accepting messages".into(),
            });
        } else if !self.actors.contains_key(&actor) {
            self.actors.insert(actor.clone(), Slot::Claiming);
            match known {
                // What `owner_read` (actor.rs) does with a read that found no record.
                Some(OwnerRead::Absent) => {
                    self.propose_owner(now, actor, 0, store::Condition::Absent);
                }
                None => self.send(
                    now,
                    Operation::get(owner_key(&actor)),
                    Pending::OwnerRead(actor),
                ),
            }
        }
    }
    fn held_mut(&mut self, a: &Activation) -> Option<&mut Actor> {
        match self.actors.get_mut(&a.actor) {
            Some(Slot::Held(s)) if s.activation == *a => Some(s),
            _ => None,
        }
    }
    fn send(&mut self, now: Now, operation: Operation, pending: Pending) {
        self.next = self
            .next
            .checked_add(1)
            .expect("request sequence exhausted");
        let id = RequestId {
            process: self.process,
            sequence: self.next,
        };
        let mut timeout = self.timing.request_ms;
        if matches!(&pending, Pending::LeaseWrite(_))
            && let Some(l) = &self.lease
        {
            let remaining = l
                .expires_mono
                .saturating_sub(now.mono_ms)
                .min(l.record.expires_ms.saturating_sub(now.wall_ms));
            if remaining / 2 < timeout {
                self.reached.hit(Probe::RenewalDeadlineShortened);
            }
            // At least 1 ms, so a lease with almost nothing left never sends a renewal
            // that is due at once. The next timer then finds the lease expired.
            if !self.seam || remaining > 0 {
                timeout = timeout.min(remaining / 2).max(1);
            }
        }
        self.pending
            .insert(id, (now.mono_ms.saturating_add(timeout), pending));
        self.out.push(Effect::Send(Request { id, operation }));
    }
    fn complete(&mut self, now: Now, id: RequestId, r: Response) {
        let Some((_, p)) = self.pending.remove(&id) else {
            return;
        };
        // A store that refuses a request of the start for good can't pass its check, so the start stops with what it
        // said rather than ask again forever. To everything else a refusal is one more failure.
        let of_the_start = self.mode == Mode::Starting
            && matches!(
                p,
                Pending::Probe(_)
                    | Pending::LeaseRead
                    | Pending::LeaseWrite(_)
                    | Pending::LeaseResolve(..)
            );
        let r = match r {
            Response::Refused(e) if of_the_start => {
                self.hit(Probe::StartupStoreRefused);
                self.stop(format!("the store refused the startup check for good: {e}"));
                return;
            }
            r => r.unless_refused(),
        };
        match p {
            Pending::Probe(p) => self.probe_result(now, p, r),
            Pending::LeaseRead => self.lease_read(now, r),
            Pending::LeaseWrite(p) => self.lease_write(now, p, r),
            Pending::LeaseResolve(p, tries) => self.lease_resolve(now, p, tries, r),
            Pending::OwnerRead(a) => self.owner_read(now, a, r),
            Pending::PeerRead { actor, old, etag } => self.peer_read(now, actor, old, etag, r),
            Pending::OwnerWrite(c) => self.owner_write(now, c, r),
            Pending::OwnerResolve(c, tries) => self.owner_resolve(now, c, tries, r),
            Pending::GiveUpWrite { actor, target } => self.give_up_write(now, actor, target, r),
            Pending::GiveUpResolve {
                actor,
                target,
                tries,
            } => self.give_up_resolve(now, actor, target, tries, r),
            Pending::Check {
                activation,
                batch,
                ready_txid,
            } => self.check_result(now, id, &activation, batch, ready_txid, r),
            Pending::CheckLease {
                activation,
                batch,
                ready_txid,
            } => self.check_lease_result(now, &activation, batch, ready_txid, r),
            Pending::Recheck(activation) => self.recheck_result(now, &activation, r),
            Pending::ControlRead {
                activation,
                control,
            } => self.control_result(now, &activation, control, r),
            Pending::RevokeRead { node, tries } => self.revoke_read(now, node, tries, r),
            Pending::RevokeWrite { node, tries } => self.revoke_written(now, node, tries, &r),
            Pending::AdoptWrite { app, change } => self.adopt_written(app, change, &r),
            Pending::SweepList(sweep) => self.sweep_listed(now, sweep, r),
            Pending::SweepAdopted { sweep, node } => self.sweep_adopted(now, sweep, node, &r),
            Pending::SweepLease { sweep, node } => self.sweep_lease(now, sweep, node, r),
        }
    }
    fn stop(&mut self, reason: impl Into<String>) {
        self.mode = Mode::Stopped;
        self.lease = None;
        // A retry of the startup check runs only while the node starts, so a stopped node owes none.
        self.check_again_at = None;
        // Whoever asked for a give-up is still waiting, and this process will not finish it.
        for (_, p) in std::mem::take(&mut self.pending).into_values() {
            if let Pending::GiveUpWrite { actor, .. } | Pending::GiveUpResolve { actor, .. } = p {
                self.out.push(Effect::GaveUp {
                    actor,
                    result: GiveUpResult::Unknown,
                });
            }
        }
        if self.seam {
            for slot in std::mem::take(&mut self.actors).into_values() {
                if let Slot::Held(a) = slot {
                    self.out.push(Effect::Lost(a.activation));
                }
            }
        }
        self.actors.clear();
        self.watches.clear();
        self.out.push(Effect::Stopped(reason.into()));
    }
    fn unload(&mut self, actor: String, reason: impl Into<String>) {
        if let Some(Slot::Held(a)) = self.actors.remove(&actor)
            && self.seam
        {
            self.out.push(Effect::Lost(a.activation));
        }
        self.pending.retain(|_, (_, p)| match p {
            Pending::OwnerRead(a) | Pending::PeerRead { actor: a, .. } => a != &actor,
            Pending::OwnerWrite(c) | Pending::OwnerResolve(c, _) => c.actor != actor,
            Pending::Check { activation, .. }
            | Pending::CheckLease { activation, .. }
            | Pending::Recheck(activation)
            | Pending::ControlRead { activation, .. } => activation.actor != actor,
            _ => true,
        });
        self.out.push(Effect::Unload {
            actor,
            reason: reason.into(),
        });
    }
}

/// A stable, reversible path segment for arbitrary application actor keys.
#[must_use]
pub fn actor_segment(actor: &str) -> String {
    use std::fmt::Write;
    let mut s = String::new();
    for b in actor.bytes() {
        if b.is_ascii_alphanumeric() || b == b'-' || b == b'_' {
            s.push(char::from(b));
        } else {
            write!(s, "%{b:02X}").expect("writing to a String cannot fail");
        }
    }
    s
}

/// The longest key S3 holds, in bytes of its UTF-8.
pub const KEY_MOST: usize = 1024;
/// The most a bucket key holds around an actor's segment: a timer's entry, `wake/<day>/<hour>/<minute>/` before it
/// and `/<epoch>-<sequence>` after, each number up to twenty digits. A stored file holds at most 59 around it,
/// `actors/` and `/e<epoch>/<txid>.snapshot`, and the owner record 18.
const AROUND_A_SEGMENT: usize = 64;
/// The longest segment a bucket key names an actor by, so that no key of any actor passes [`KEY_MOST`].
pub const SEGMENT_MOST: usize = KEY_MOST - AROUND_A_SEGMENT;
/// What a shortened segment keeps of the whole, so that a listing by the start of a name, an app's, still finds it,
/// with room after it for `~` and a SHA-256 in hex.
const SEGMENT_KEPT: usize = SEGMENT_MOST - 65;
/// What stands between what a shortened segment keeps and its digest. [`actor_segment`] writes it `%7E`, so no
/// segment that is not shortened holds it.
const SHORTENED: char = '~';

/// The part of every bucket key this actor's objects are under: its [`actor_segment`], unless that is longer than
/// [`SEGMENT_MOST`], when it is the first [`SEGMENT_KEPT`] bytes of it, `~` and the lowercase hex of SHA-256 of the
/// actor's name. S3 refuses a key past 1,024 bytes, and an actor's name holds its record's id, so without this an id
/// near its limit could never be stored (DST findings 59). Every segment that fits is kept as it was, so no actor
/// stored before moves. Two shortened segments meet only on a SHA-256 collision, and a shortened one never meets one
/// that is not. A shortened segment can't be turned back into the name, so the owner record holds the name
/// ([`owner_write`], [`named_in`]) and a timer's entry its body.
#[must_use]
pub fn bucket_segment(actor: &str) -> String {
    use sha2::{Digest, Sha256};
    use std::fmt::Write;
    let segment = actor_segment(actor);
    if segment.len() <= SEGMENT_MOST {
        return segment;
    }
    // The segment is ASCII, so any length of it is whole characters.
    let mut short = segment.get(..SEGMENT_KEPT).unwrap_or_default().to_owned();
    short.push(SHORTENED);
    for byte in Sha256::digest(actor.as_bytes()) {
        write!(short, "{byte:02x}").expect("writing to a String cannot fail");
    }
    short
}
/// Whether a bucket key's segment is a shortened one, which names its actor only by a digest.
#[must_use]
pub fn is_shortened(segment: &str) -> bool {
    segment.contains(SHORTENED)
}
#[must_use]
pub fn actor_prefix(actor: &str) -> String {
    format!("actors/{}", bucket_segment(actor))
}
#[must_use]
pub fn owner_key(actor: &str) -> String {
    format!("{}/owner.json", actor_prefix(actor))
}

/// An owner record as it is written: the [`Owner`], and the actor's name when its segment is shortened. Read as an
/// [`Owner`] it is one, and for any other actor its bytes are the [`Owner`]'s alone, as they always were.
#[derive(Serialize)]
struct OwnerRecord<'a> {
    holder: &'a Option<Process>,
    epoch: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    named: Option<&'a str>,
}

/// What an owner record holds of its actor's name.
#[derive(Deserialize)]
struct Named {
    #[serde(default)]
    named: Option<String>,
}

/// The write of this actor's owner record.
#[must_use]
pub fn owner_write(actor: &str, condition: store::Condition, owner: &Owner) -> Operation {
    let shortened = is_shortened(&bucket_segment(actor));
    let record = OwnerRecord {
        holder: &owner.holder,
        epoch: owner.epoch,
        named: shortened.then_some(actor),
    };
    Operation::json(owner_key(actor), condition, &record)
}

/// The actor whose owner record is under this segment: the segment itself, as a listing of keys gives it and as the
/// names of actors have always been read back, or for a shortened one, the name its record holds.
#[must_use]
pub fn named_in(segment: &str, record: &[u8]) -> Option<String> {
    if !is_shortened(segment) {
        return Some(segment.to_owned());
    }
    let named = serde_json::from_slice::<Named>(record).ok()?.named?;
    (bucket_segment(&named) == segment).then_some(named)
}
#[must_use]
pub fn lease_key(node: u64) -> String {
    format!("nodes/{node}.json")
}
