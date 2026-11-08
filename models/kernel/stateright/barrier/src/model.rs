//! The control actor and the barrier: kernel protocol section 4.5 as a small Stateright model
//! (Sesh's ruling of 31 October 2026: one small model per mechanism).
//!
//! Every step of 4.5 is written as the protocol states it: Change, Adopt, Ack (G-DRAIN),
//! BarrierScan, LapseScan (G-REVOKE), Barrier (G-BARRIER), ReadDecide, ReadAnswer (G-LEASE),
//! Renew (G-CATCHUP) and StoreRenew. The rest of the kernel is reduced to what those steps read
//! and what can change it (README.md lists each reduction and its citation): each actor's store
//! epoch, owner and seal; Acquire (G-BUMP, G-SEAL), AcquireAll and Recover (G-LOAD, G-ADOPT,
//! recoverTail); each node's role, epoch, view, in-flight part and outbox per actor; Flush,
//! StoreReceive (G-EPOCH, G-POS), Sync (G-SETTLE), Load; stage (G-CP, G-LEASE); faults, clocks
//! and leases. Each named check is one marked line, so a plant is a one-line change.

use stateright::{Model, Property};
use std::borrow::Cow;

pub type Node = u8;
pub const NA: usize = 4; // the app's actors, in this order: c, b, g, reg
pub const C: usize = 0;
pub const ACTOR: [&str; NA] = ["c", "b", "g", "reg"];

// ------------------------------------------------- 2.2 named choices, and the switches

/// LOG_DESIGN: PerNodeLogSealed | ZoneFollowers | Raft (no v2 default: the log experiment picks it)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogDesign { PerNodeLogSealed, ZoneFollowers, Raft }
/// CHANGE_TAKES_EFFECT: BarrierBeforeAnswer | WithinPollPeriod (DIFF-25)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeTakesEffect { BarrierBeforeAnswer, WithinPollPeriod }
/// FENCE: AtAppend | RecheckOwnerBeforeReply (DIFF-03)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fence { AtAppend, RecheckOwnerBeforeReply }
/// NEW_OWNER_SNAPSHOT: OffAnswerPath | BeforeFirstReply (DIFF-05)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NewOwnerSnapshot { OffAnswerPath, BeforeFirstReply }
/// BATCH: ManyActorsPerWrite | OneActorPerWrite (DIFF-04)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Batch { ManyActorsPerWrite, OneActorPerWrite }
/// CLIENT_RETRY: KeyedRepeatGetsFirstReceipt | UnkeyedErrorMayHaveApplied (DIFF-08)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClientRetry { KeyedRepeatGetsFirstReceipt, UnkeyedErrorMayHaveApplied }
/// TAKEOVER: WhenOwnerLost | WhenNextNeeded (DIFF-28)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Takeover { WhenOwnerLost, WhenNextNeeded }
/// Reading switch F4 (a kernel proof finding), not a named design choice: OnlyDroppedPart (the
/// Verus kernel model's default, not yet protocol text) | AsWritten (the protocol text)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdoptSlot { OnlyDroppedPart, AsWritten }
/// Which check a run makes: safety properties, quiescence (5.3), or L-7 under fairness.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Check { Safety, Quiescence, Fair }

// --------------------------------------------------------- 2.1 constants and check bounds

/// NODES (1 to 3); the first `actors` of c, b, g, reg; CHANGES (1 or 2); the workload (4.10): keys
/// k1..k`keys` for Change requests and at most MOVES other stagings, none at c (GRANT_USES 0);
/// MAX_BATCH (1 or 2); flush false is 4.10's cut for MAX_BATCH 1 (stage sends its own Append);
/// held is 4.10's cut (n0 starts as Holder of every actor, loaded and leased); off0 starts n0's
/// clock at offset 0 and offs starts every clock at the offsets given (cuts of the initial states
/// at SKEW > 0, named); clocks false is the
/// clock-free over-approximation; fix_* are candidate fixes, not protocol text (StoreRenew keeps
/// the later time; ReadDecide checks G-LEASE; Adopt(n, v) drops n's reads decided under w < v;
/// under FENCE's second value the control version is read only from a restore no pending Snap
/// can cut); eager takes Ack, BarrierScan and ReadDecide once enabled, in safety checks.
#[derive(Clone, Debug)]
pub struct Cfg {
    pub size: String,
    pub nodes: usize, pub actors: usize, pub changes: u8, pub keys: u8, pub moves: u8,
    pub max_batch: usize, pub flush: bool, pub skew: i8, pub lease: i8, pub poll: i8, pub max_time: u8,
    pub max_crashes: u8, pub max_steals: u8, pub max_drops: u8, pub max_skews: u8,
    pub held: bool, pub off0: bool, pub offs: Option<Vec<i8>>, pub check: Check,
    pub design: LogDesign, pub cte: ChangeTakesEffect, pub fence: Fence, pub nos: NewOwnerSnapshot,
    pub batch: Batch, pub retry: ClientRetry, pub takeover: Takeover, pub slot: AdoptSlot,
    pub clocks: bool, pub fix_record: bool, pub fix_decide: bool, pub fix_reads: bool, pub fix_stable: bool,
    pub eager: bool,
}

// ------------------------------------------------------------------------------ 3. State

/// A record, reduced to what the barrier's steps and properties read (3.2). Its sender is the
/// epoch's grantee (SC-1(b)), so it is not kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    Move,         // any record but a Change or a Snap: a client move, a fire, a decision, a claim step
    Change(u8),   // a Change, with its client key (a send id under CLIENT_RETRY's second value)
    Snap(u8, u8), // NEW_OWNER_SNAPSHOT's second value; under FENCE's second value, the restore it carries
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Rec { pub epoch: u8, pub cp: u8, pub kind: Kind, pub leased: bool }
/// A stored record with its ghost fields (3.8): `late` bit v-1 is set iff putSeq of the position
/// is after answeredSeq[v]; `put_at` is putAt (true time), kept only under CHANGE_TAKES_EFFECT's
/// second value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Slot { pub r: Rec, pub late: u8, pub put_at: u8 }
/// Under v2 one area (e = 0): the log. Under FENCE's second value one area per epoch (4.9).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Area { pub e: u8, pub recs: Vec<Slot> }
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ActorStore { pub areas: Vec<Area>, pub epoch: u8, pub owner: Option<Node> }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Part { pub a: u8, pub e: u8, pub p: u8, pub r: Rec }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Msg {
    Append(Node, [Option<Part>; 2]),
    AdoptAck(Node, u8, [u8; NA]), // (n, w, H): H[a] is the epoch n holds a under, 0 for none
    RenewReq(Node, i8),           // at the lease record's current version (older ones are removed)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Role { Follower, Recovering, Holder }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Act { pub role: Role, pub epoch: u8, pub view: (u8, u8), pub inflight: Option<(u8, Rec)> }
/// lease is (L, w), w kept as "is the lease record's current version"; counted[v-1] and
/// lapsed[v-1] are bit sets of actors and nodes; reads are decided reads of b, (w, the highest
/// change answered when decided); polled is polledAt (CHANGE_TAKES_EFFECT's second value).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeSt {
    pub up: bool, pub off: i8, pub adopted: u8, pub lease: (i8, bool), pub renewing: Option<(i8, bool)>,
    pub outbox: Vec<Part>, pub counted: [u8; 2], pub lapsed: [u8; 2], pub reads: Vec<(u8, u8)>, pub polled: i8,
    pub acts: [Act; NA],
}
/// lease[n] is store.lease[n] and whether store.leaseVer[n] is still 0; sealed[n] is
/// PerNodeLogSealed's store.sealed[n] (true while n has no stream); the wire is a sorted set.
/// Ghost: the check bounds' counters; reached, CLIENT_RETRY's second value's send ids a node took
/// past Serving; answered, bit v-1 when answeredSeq[v] is set; for witnesses, each actor's epoch
/// when change 1 was answered and the actors whose owner then had not acked it; broken, the
/// properties checked at the step that answers (or, for S-4's last clause, that makes a Holder)
/// and found broken; receipts, under FENCE's second value only, the (key, position) of every
/// change receipt answered, so SC-5(b) is checked in every later state over restore(c).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct St {
    pub store: Vec<ActorStore>, pub lease: Vec<(i8, bool)>, pub sealed: Vec<bool>, pub nodes: Vec<NodeSt>,
    pub wire: Vec<Msg>, pub now: u8,
    pub crashes: u8, pub steals: u8, pub drops: u8, pub skews: u8, pub moves: u8,
    pub reached: u8, pub answered: u8, pub epoch_at1: [u8; NA], pub unacked1: u8, pub broken: u8,
    pub receipts: Vec<(u8, u8)>,
}
/// A lease time every future clock is at or past: for a node's lease G-LEASE fails from now on,
/// for a lease record LapseScan's clock test holds from now on. Exact values below it are merged.
pub const GONE: i8 = -100;
pub const BR0: u8 = 1;
pub const BR1R: u8 = 2;
pub const BR2: u8 = 4;
pub const BR2S: u8 = 8;
pub const SC5B: u8 = 16;
pub const S4: u8 = 32;
/// The broken bits whose state may be pruned: Refuse and ReadAnswer change nothing else (a read
/// only enables its answer), so the state before them has every future of the state after.
const PRUNABLE: u8 = BR1R | BR2 | BR2S;

// ------------------------------------------------------------------------------ 4. Steps

/// Change(n, k) is Request(n, k, Change, who) at c; Flush names the outbox parts it sends as a
/// bit set of their indices; StoreReceive and StoreRenew say whether the reply is delivered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    Tick, Move(usize, usize), Refuse(usize, usize), Change(usize, u8), Flush(usize, u8), StoreReceive(Msg, bool),
    Sync(usize, usize), Load(usize, usize), Acquire(usize, usize), AcquireAll(usize), Recover(usize, usize, Option<Part>),
    Adopt(usize, u8), Ack(usize), BarrierScan(usize, u8, usize), LapseScan(usize, u8, usize), Barrier(usize, u8),
    ReadDecide(usize), ReadAnswer(usize, (u8, u8)), Renew(usize), StoreRenew(Msg, bool), Poll(usize),
    Crash(usize), Restart(usize, i8), Drop(Msg), Skew(usize, i8),
}

pub struct BarrierModel {
    pub c: Cfg,
}

fn insert<T: Ord>(v: &mut Vec<T>, x: T) -> bool {
    match v.binary_search(&x) {
        Ok(_) => false,
        Err(i) => {
            v.insert(i, x);
            true
        }
    }
}
/// Ack b covers ack a: one node, w at least as high, and every live entry of a also in b.
fn covers(b: &Msg, a: &Msg) -> bool {
    match (*b, *a) {
        (Msg::AdoptAck(k, w, h), Msg::AdoptAck(k2, w2, h2)) => b != a && k == k2 && w >= w2 && (0..NA).all(|i| h2[i] == 0 || h[i] == h2[i]),
        _ => false,
    }
}
macro_rules! need {
    ($c:expr) => {
        if !$c {
            return None;
        }
    };
}

impl BarrierModel {
    pub fn clock(&self, s: &St, n: usize) -> i8 {
        s.now as i8 + s.nodes[n].off
    }
    /// Faults and client requests happen only while now <= MAX_TIME (2.1).
    fn faults_ok(&self, s: &St) -> bool {
        !self.c.clocks || s.now <= self.c.max_time
    }
    /// Quiescence checks (5.3): once no fault or request can happen, Renew of a valid lease is off.
    fn quiet(&self, s: &St) -> bool {
        self.c.check == Check::Quiescence && s.now > self.c.max_time
    }
    /// Tick's bound: MAX_TIME + max(LEASE, MSG_BOUND) + 4 * SKEW, with MSG_BOUND none (2.1).
    pub fn tmax(&self) -> u8 {
        (self.c.max_time as i8 + self.c.lease + 4 * self.c.skew) as u8
    }
    pub fn barrier(&self) -> bool {
        self.c.cte == ChangeTakesEffect::BarrierBeforeAnswer
    }
    pub fn recheck(&self) -> bool {
        self.c.fence == Fence::RecheckOwnerBeforeReply
    }
    /// An ack another ack of its node covers is idle in safety checks, where no ack is dropped.
    fn covering(&self) -> bool {
        self.c.check == Check::Safety
    }
    pub fn max_answered(s: &St) -> u8 {
        8 - s.answered.leading_zeros() as u8
    }

    // -------------------------------------------------------- the store's history and views

    fn area<'a>(&self, s: &'a St, a: usize, e: u8) -> &'a [Slot] {
        let e = if self.recheck() { e } else { 0 };
        s.store[a].areas.iter().find(|x| x.e == e).map_or(&[], |x| &x.recs)
    }
    /// The list a view (area, length) stands for: store.log[a][0..length); under FENCE's second
    /// value, the restore the area's Snap carries followed by the area's records after it (4.9).
    pub fn list<'a>(&self, s: &'a St, a: usize, (e, len): (u8, u8)) -> Cow<'a, [Slot]> {
        let all = self.area(s, a, e);
        let recs = &all[..(len as usize).min(all.len())];
        match recs.first().map(|x| x.r.kind) {
            Some(Kind::Snap(fe, fl)) if self.recheck() => {
                let mut v = self.list(s, a, (fe, fl)).into_owned();
                v.extend_from_slice(&recs[1..]);
                Cow::Owned(v)
            }
            _ => Cow::Borrowed(recs),
        }
    }
    /// load(a) (3.3): the log; under FENCE's second value restore(a), from the highest epoch's
    /// area that starts with a Snap.
    pub fn load(&self, s: &St, a: usize) -> (u8, u8) {
        if !self.recheck() {
            return (0, self.area(s, a, 0).len() as u8);
        }
        let snap = |x: &&Area| x.recs.first().is_some_and(|y| matches!(y.r.kind, Kind::Snap(..)));
        s.store[a].areas.iter().rev().find(snap).map_or((0, 0), |x| (x.e, x.recs.len() as u8))
    }
    pub fn hist<'a>(&self, s: &'a St, a: usize) -> Cow<'a, [Slot]> {
        self.list(s, a, self.load(s, a))
    }
    fn changes_in(l: &[Slot]) -> u8 {
        l.iter().filter(|x| matches!(x.r.kind, Kind::Change(_))).count() as u8
    }
    /// fold(load(c)).ver: the number of changes in the control log.
    pub fn ver(&self, s: &St) -> u8 {
        Self::changes_in(&self.hist(s, C))
    }
    pub fn view<'a>(&self, s: &'a St, n: usize, a: usize) -> Cow<'a, [Slot]> {
        self.list(s, a, s.nodes[n].acts[a].view)
    }
    fn view_cp(&self, s: &St, n: usize, a: usize) -> u8 {
        self.view(s, n, a).last().map_or(0, |x| x.r.cp)
    }
    fn view_ver(&self, s: &St, n: usize) -> u8 {
        Self::changes_in(&self.view(s, n, C))
    }
    /// The epoch's Snap is stored (NEW_OWNER_SNAPSHOT's second value).
    fn snapped(&self, s: &St, n: usize, a: usize) -> bool {
        let e = s.nodes[n].acts[a].epoch;
        if self.recheck() {
            return !self.area(s, a, e).is_empty();
        }
        self.view(s, n, a).iter().any(|x| matches!(x.r.kind, Kind::Snap(..)) && x.r.epoch == e)
    }

    // ------------------------------------------------------------------ section 4 shorthands

    pub fn active(&self, s: &St, n: usize, a: usize) -> bool {
        s.nodes[n].up && s.nodes[n].acts[a].role != Role::Follower
    }
    /// Holder(n, a); an actor is loaded whenever its node holds it (Unload and Load are one step).
    pub fn holder(&self, s: &St, n: usize, a: usize) -> bool {
        s.nodes[n].up && s.nodes[n].acts[a].role == Role::Holder
    }
    fn lease_ok(&self, s: &St, n: usize) -> bool {
        !self.c.clocks || self.clock(s, n) < s.nodes[n].lease.0 // G-LEASE
    }
    fn cp_ok(&self, s: &St, n: usize, a: usize) -> bool {
        !self.barrier() || s.nodes[n].adopted >= self.view_cp(s, n, a) // G-CP
    }
    pub fn serving(&self, s: &St, n: usize, a: usize) -> bool {
        self.holder(s, n, a) && s.nodes[n].acts[a].inflight.is_none() && self.cp_ok(s, n, a) && self.lease_ok(s, n)
    }
    fn fresh(&self, s: &St, n: usize, a: usize) -> bool {
        s.store[a].epoch == s.nodes[n].acts[a].epoch && self.hist(s, a).len() == self.view(s, n, a).len() // G-FRESH
    }
    /// The guard of every step that answers Refused (Request, and GotClaim's "as Request would").
    pub fn refuse_ok(&self, s: &St, n: usize, a: usize) -> bool {
        self.holder(s, n, a) && s.nodes[n].acts[a].inflight.is_none() && self.lease_ok(s, n) && self.fresh(s, n, a)
    }
    pub fn read_ok(&self, s: &St, n: usize, a: usize) -> bool {
        self.holder(s, n, a) && self.cp_ok(s, n, a)
    }
    /// Candidate fix FIX_STABLE_VERSION (not protocol text), FENCE's second value only: the control
    /// version is read only from a restore no pending Snap can still cut, that is, while c's
    /// current epoch's area starts with its Snap (or c was never taken).
    fn ver_read_ok(&self, s: &St) -> bool {
        let e = s.store[C].epoch;
        !(self.c.fix_stable && self.recheck()) || e == 0 || self.area(s, C, e).first().is_some_and(|x| matches!(x.r.kind, Kind::Snap(..)))
    }
    fn is_steal(&self, s: &St, a: usize) -> bool {
        s.store[a].owner.is_some_and(|m| self.active(s, m as usize, a))
    }

    /// stage(n, a, r) of section 4: builds one part; false when stage's guard is false.
    fn stage(&self, t: &mut St, n: usize, a: usize, kind: Kind) -> bool {
        let x = t.nodes[n].acts[a];
        if x.inflight.is_some() || !self.cp_ok(t, n, a) || !self.lease_ok(t, n) {
            return false; // stage's guard, with G-CP and G-LEASE
        }
        let p = if self.recheck() && matches!(kind, Kind::Snap(..)) { 0 } else { x.view.1 };
        let leased = !self.c.clocks || self.clock(t, n) < t.nodes[n].lease.0; // ghost, read from state, not from a guard
        let r = Rec { epoch: x.epoch, cp: t.nodes[n].adopted, kind, leased };
        let part = Part { a: a as u8, e: x.epoch, p, r };
        if self.c.flush {
            insert(&mut t.nodes[n].outbox, part);
        } else {
            insert(&mut t.wire, Msg::Append(n as Node, [Some(part), None]));
        }
        t.nodes[n].acts[a].inflight = Some((p, r));
        true
    }

    /// Answers, with the properties that are checked at the step that answers.
    fn answer_refused(&self, t: &mut St, w: u8) {
        if w < Self::max_answered(t) {
            t.broken |= BR1R;
        }
    }
    fn answer_receipt(&self, t: &mut St, v: u8, k: u8, p: usize) {
        if t.answered & (1 << (v - 1)) == 0 {
            t.broken |= BR0;
        }
        if self.hist(t, C).get(p).is_none_or(|x| x.r.kind != Kind::Change(k)) {
            t.broken |= SC5B;
        }
        if self.recheck() {
            insert(&mut t.receipts, (k, p as u8)); // restore(c) can drop a record: checked in every later state
        }
    }
    fn answer_read(&self, t: &mut St, (w, amax): (u8, u8)) {
        if w < Self::max_answered(t) {
            t.broken |= BR2;
        }
        if w < amax {
            t.broken |= BR2S;
        }
    }

    /// A write of a lease record raises its version: every copy of the old version is now old.
    fn bump_lease_version(&self, t: &mut St, m: usize) {
        t.lease[m].1 = false;
        t.nodes[m].lease.1 = false;
        if let Some(r) = t.nodes[m].renewing.as_mut() {
            r.1 = false;
        }
        t.wire.retain(|x| !matches!(x, Msg::RenewReq(k, _) if *k as usize == m));
    }

    fn push(&self, t: &mut St, a: usize, e: u8, r: Rec) {
        let e = if self.recheck() { e } else { 0 };
        let slot = Slot { r, late: t.answered, put_at: if self.barrier() { 0 } else { t.now } };
        match t.store[a].areas.iter_mut().find(|x| x.e == e) {
            Some(x) => x.recs.push(slot),
            None => {
                t.store[a].areas.push(Area { e, recs: vec![slot] });
                t.store[a].areas.sort_by_key(|x| x.e);
            }
        }
    }

    /// Whether a step's guard holds (for witnesses that ask whether a step is enabled).
    pub fn enabled(&self, s: &St, act: Action) -> bool {
        self.step_raw(s, act).is_some()
    }

    /// One atomic step. None when its guard is false.
    pub fn step(&self, s: &St, act: Action) -> Option<St> {
        let mut t = self.step_raw(s, act)?;
        self.normalize(&mut t);
        Some(t)
    }

    fn step_raw(&self, s: &St, act: Action) -> Option<St> {
        use Action::*;
        let c = &self.c;
        let t = match act {
            Tick => {
                need!(c.clocks && s.now < self.tmax());
                // CHANGE_TAKES_EFFECT's second value: every up node polls at least once every POLL.
                need!(self.barrier() || (0..c.nodes).all(|n| !s.nodes[n].up || self.clock(s, n) < s.nodes[n].polled + c.poll));
                let mut t = s.clone();
                t.now += 1;
                t
            }
            Move(n, a) => {
                need!(a != C && s.moves < c.moves && self.serving(s, n, a)); // GRANT_USES 0: c stages only Changes and Snaps
                let mut t = s.clone();
                need!(self.stage(&mut t, n, a, Kind::Move));
                t.moves += 1;
                t
            }
            Refuse(n, a) => {
                need!(self.refuse_ok(s, n, a));
                let mut t = s.clone();
                self.answer_refused(&mut t, s.nodes[n].adopted);
                t
            }
            Change(n, k) => {
                need!(self.faults_ok(s) && self.serving(s, n, C)); // a Request: only while now <= MAX_TIME
                let mut t = s.clone();
                if c.retry == ClientRetry::KeyedRepeatGetsFirstReceipt {
                    // a repeat of a Change gets no answer: Barrier answers it
                    need!(!self.view(s, n, C).iter().any(|x| x.r.kind == Kind::Change(k)));
                } else {
                    need!(s.reached & (1 << k) == 0); // only a send id no node took is repeated
                    t.reached |= 1 << k;
                }
                if self.view_ver(s, n) >= c.changes {
                    need!(self.fresh(s, n, C)); // G-FRESH
                    self.answer_refused(&mut t, s.nodes[n].adopted);
                } else {
                    need!(self.stage(&mut t, n, C, Kind::Change(k)));
                }
                t
            }
            Flush(n, sel) => {
                let ob = &s.nodes[n].outbox;
                let parts: Vec<Part> = (0..ob.len()).filter(|i| sel & (1 << i) != 0).map(|i| ob[i]).collect();
                let most = if c.batch == Batch::OneActorPerWrite { 1 } else { c.max_batch };
                need!(s.nodes[n].up && !parts.is_empty() && parts.len() <= most && (sel as usize) >> ob.len() == 0);
                need!(parts.len() < 2 || parts[0].a != parts[1].a); // at most one part per actor
                let mut t = s.clone();
                insert(&mut t.wire, Msg::Append(n as Node, [Some(parts[0]), parts.get(1).copied()]));
                t.nodes[n].outbox.retain(|x| !parts.contains(x));
                t
            }
            StoreReceive(m, delivered) => {
                let Msg::Append(n, parts) = m else { return None };
                let n = n as usize;
                need!(s.wire.contains(&m));
                need!(delivered || (s.drops < c.max_drops && self.faults_ok(s))); // a lost reply: MAX_DROPS
                need!(c.design != LogDesign::PerNodeLogSealed || self.recheck() || !s.sealed[n]); // a sealed stream
                for q in parts.iter().flatten() {
                    let a = q.a as usize;
                    need!(self.recheck() || q.e == s.store[a].epoch); // G-EPOCH
                    need!(q.p as usize == self.area(s, a, q.e).len()); // G-POS
                }
                let mut t = s.clone();
                for q in parts.iter().flatten() {
                    self.push(&mut t, q.a as usize, q.e, q.r);
                }
                if !delivered {
                    t.drops += 1;
                } else {
                    let up = s.nodes[n].up;
                    for q in parts.iter().flatten() {
                        let x = &mut t.nodes[n].acts[q.a as usize];
                        if up && x.role != Role::Follower && x.epoch == q.e && x.inflight == Some((q.p, q.r)) {
                            x.view = (if self.recheck() { q.e } else { 0 }, q.p + 1);
                            x.inflight = None; // confirmed: a Change gets no answer (Barrier answers it)
                        }
                    }
                }
                t
            }
            Sync(n, a) => {
                need!(self.active(s, n, a));
                let x = s.nodes[n].acts[a];
                let mut t = s.clone();
                t.nodes[n].acts[a].view = self.load(s, a);
                if let Some((p, r)) = x.inflight {
                    let part = Part { a: a as u8, e: x.epoch, p, r };
                    if self.area(s, a, x.epoch).len() > p as usize {
                        t.nodes[n].acts[a].inflight = None; // landed, or lost its place
                    } else if s.store[a].epoch == x.epoch && !s.nodes[n].outbox.contains(&part) {
                        insert(&mut t.wire, Msg::Append(n as Node, [Some(part), None])); // G-SETTLE
                    }
                }
                if s.store[a].epoch != x.epoch {
                    t.nodes[n].acts[a].role = Role::Follower;
                    t.nodes[n].acts[a].inflight = None;
                }
                t
            }
            Load(n, a) => {
                // Unload then Load (4.2) as one step a Holder with nothing in flight may take at any
                // time: the view is loaded again, with no demotion. The unloaded time in between is
                // left out: it only disables steps.
                need!(self.holder(s, n, a) && s.nodes[n].acts[a].inflight.is_none());
                let mut t = s.clone();
                t.nodes[n].acts[a].view = self.load(s, a); // G-LOAD
                t
            }
            Acquire(n, a) => {
                let x = s.nodes[n].acts[a];
                need!(c.design != LogDesign::Raft && s.nodes[n].up && !(x.role != Role::Follower && x.epoch == s.store[a].epoch));
                let steal = self.is_steal(s, a);
                need!(!steal || (s.steals < c.max_steals && self.faults_ok(s))); // MAX_STEALS
                let old = s.store[a].owner;
                let mut t = s.clone();
                t.store[a].epoch += 1; // G-BUMP
                t.store[a].owner = Some(n as Node);
                t.nodes[n].acts[a] = Act { role: Role::Recovering, epoch: t.store[a].epoch, view: x.view, inflight: None };
                if c.design == LogDesign::PerNodeLogSealed && !self.recheck() {
                    if let Some(m) = old {
                        t.sealed[m as usize] = true; // G-SEAL: seal m's stream and fence its other actors
                        for b in (0..c.actors).filter(|&b| b != a && s.store[b].owner == Some(m)) {
                            t.store[b].epoch += 1;
                            t.store[b].owner = None;
                        }
                    }
                    t.sealed[n] = false; // n appends to a new stream if its latest one is sealed
                }
                t.steals += steal as u8;
                t
            }
            AcquireAll(n) => {
                let held = |b: usize| s.nodes[n].acts[b].role != Role::Follower && s.nodes[n].acts[b].epoch == s.store[b].epoch;
                need!(c.design == LogDesign::Raft && s.nodes[n].up && !(0..c.actors).all(held));
                let steal = (0..c.actors).any(|b| self.is_steal(s, b));
                need!(!steal || (s.steals < c.max_steals && self.faults_ok(s))); // MAX_STEALS
                let mut t = s.clone();
                for b in 0..c.actors {
                    t.store[b].epoch += 1; // G-BUMP: an election takes every actor on the Raft log
                    t.store[b].owner = Some(n as Node);
                    let v = s.nodes[n].acts[b].view;
                    t.nodes[n].acts[b] = Act { role: Role::Recovering, epoch: t.store[b].epoch, view: v, inflight: None };
                }
                t.steals += steal as u8;
                t
            }
            Recover(n, a, tail) => {
                let x = s.nodes[n].acts[a];
                need!(s.nodes[n].up && x.role == Role::Recovering && x.inflight.is_none());
                let mut t = s.clone();
                t.nodes[n].acts[a].view = self.load(s, a); // G-LOAD
                if s.store[a].epoch != x.epoch {
                    need!(tail.is_none());
                    t.nodes[n].acts[a].role = Role::Follower;
                } else {
                    let snap_first = c.fix_stable && self.recheck() && a == C && !self.snapped(&t, n, a); // (FIX_STABLE_VERSION: c's Snap first)
                    need!(!self.barrier() || snap_first || (self.ver_read_ok(s) && s.nodes[n].adopted >= self.ver(s))); // G-ADOPT: before anything is staged
                    if c.nos == NewOwnerSnapshot::BeforeFirstReply && !self.snapped(&t, n, a) {
                        let (fe, fl) = if self.recheck() { self.load(s, a) } else { (0, 0) };
                        need!(tail.is_none() && self.stage(&mut t, n, a, Kind::Snap(fe, fl)));
                    } else if let Some(q) = tail {
                        need!(self.tail_ok(s, &t, n, a, q)); // recoverTail: staged as n's own move
                        need!(self.stage(&mut t, n, a, q.r.kind));
                    } else {
                        t.nodes[n].acts[a].role = Role::Holder;
                        if s.nodes[n].adopted < self.ver(s) {
                            t.broken |= S4; // ghost for S-4's last clause, read from state (adopted only grows while up)
                        }
                    }
                }
                t
            }
            Adopt(n, v) => {
                need!(self.barrier() && s.nodes[n].up && s.nodes[n].adopted < v && v <= self.ver(s) && self.ver_read_ok(s));
                let mut t = s.clone();
                t.nodes[n].adopted = v;
                if c.fix_reads {
                    t.nodes[n].reads.retain(|r| r.0 >= v); // candidate fix: decided again under v
                }
                let (gone, kept): (Vec<Part>, Vec<Part>) = s.nodes[n].outbox.iter().partition(|q| q.r.cp < v);
                t.nodes[n].outbox = kept; // not sent yet: decided again under v
                for q in gone {
                    let x = &mut t.nodes[n].acts[q.a as usize];
                    if c.slot == AdoptSlot::AsWritten || x.inflight == Some((q.p, q.r)) {
                        x.inflight = None;
                    }
                }
                t
            }
            Ack(n) => {
                let x = &s.nodes[n];
                need!(self.barrier() && x.up && x.adopted >= 1);
                for (a, y) in x.acts.iter().enumerate() {
                    if let Some((p, r)) = y.inflight {
                        let sent = !x.outbox.contains(&Part { a: a as u8, e: y.epoch, p, r });
                        need!(!sent || r.cp >= x.adopted); // G-DRAIN
                    }
                }
                let mut h = [0; NA];
                for a in (0..c.actors).filter(|&a| x.acts[a].role == Role::Holder && x.acts[a].epoch == s.store[a].epoch) {
                    h[a] = x.acts[a].epoch; // (an entry of a passed epoch never counts: left out)
                }
                let ack = Msg::AdoptAck(n as Node, x.adopted, h);
                need!(s.wire.binary_search(&ack).is_err()); // already in the wire: a stutter
                need!(!self.covering() || !s.wire.iter().any(|y| covers(y, &ack))); // covered: a stutter
                let mut t = s.clone();
                insert(&mut t.wire, ack);
                t
            }
            BarrierScan(n, v, a) => {
                need!(self.barrier() && self.holder(s, n, C) && self.view_ver(s, n) >= v);
                let e = s.store[a].epoch;
                need!(match s.store[a].owner {
                    None => !self.recheck(), // sealed: no node can append for a
                    Some(m) => s.wire.iter().any(|y| matches!(*y, Msg::AdoptAck(k, w, h) if k == m && w >= v && h[a] == e)),
                });
                need!(s.nodes[n].counted[v as usize - 1] & (1 << a) == 0); // counted already: a stutter
                let mut t = s.clone();
                t.nodes[n].counted[v as usize - 1] |= 1 << a;
                t
            }
            LapseScan(n, v, m) => {
                need!(self.barrier() && self.holder(s, n, C) && self.view_ver(s, n) >= v);
                need!(c.clocks && s.lease[m].0 + 2 * c.skew <= self.clock(s, n)); // the read half: assumes SKEW
                let mut t = s.clone();
                self.bump_lease_version(&mut t, m); // G-REVOKE
                t.nodes[n].lapsed[v as usize - 1] |= 1 << m;
                t
            }
            Barrier(n, v) => {
                need!(self.holder(s, n, C));
                // FENCE's second value: an answer only after a Recheck finds the node's epoch current.
                need!(!self.recheck() || s.nodes[n].acts[C].epoch == s.store[C].epoch); // G-RECHECK
                if self.barrier() {
                    need!(s.nodes[n].counted[v as usize - 1] == (1 << c.actors) - 1); // G-BARRIER, moves half: no clock
                    let acked = |m: usize| s.wire.iter().any(|y| matches!(*y, Msg::AdoptAck(k, w, _) if k as usize == m && w >= v));
                    let lapsed = |m: usize| !c.clocks || s.nodes[n].lapsed[v as usize - 1] & (1 << m) != 0;
                    need!((0..c.nodes).all(|m| acked(m) || lapsed(m))); // G-BARRIER, read half
                }
                // F6's reading: the change's key and position come from the control holder's view.
                let view = self.view(s, n, C);
                let changes = view.iter().enumerate().filter_map(|(i, x)| if let Kind::Change(k) = x.r.kind { Some((i, k)) } else { None });
                let Some((p, k)) = changes.clone().nth(v as usize - 1) else { return None };
                let mut t = s.clone();
                if t.answered & (1 << (v - 1)) == 0 {
                    t.answered |= 1 << (v - 1); // answeredSeq[v] := seq
                    for a in (0..c.actors).filter(|_| v == 1) {
                        let (e, o) = (s.store[a].epoch, s.store[a].owner);
                        t.epoch_at1[a] = e;
                        let acked = |m: Node| s.wire.iter().any(|y| matches!(*y, Msg::AdoptAck(k, w, h) if k == m && w >= 1 && h[a] == e));
                        t.unacked1 |= if o.is_some_and(acked) { 0 } else { 1 << a };
                    }
                }
                self.answer_receipt(&mut t, v, k, p); // the change's Receipt and ChangeAnswered(v)
                t
            }
            ReadDecide(n) => {
                // a read of any actor n holds: what the read keeps does not depend on the actor
                need!(c.clocks && (0..c.actors).any(|a| self.read_ok(s, n, a)));
                need!(!c.fix_decide || self.lease_ok(s, n)); // candidate fix: G-LEASE at the decision too
                // A read with w >= CHANGES can never break BR-2 or BR-2s, and a read (w, x) is
                // covered by (w2, x2) with w2 <= w and x2 >= x (w2 = w under FIX_ADOPT_READS, which
                // drops reads by w): reads change nothing but those checks when answered, so only
                // reads no other read covers are kept (README.md).
                let r = (s.nodes[n].adopted, Self::max_answered(s));
                let cov = |q: &(u8, u8), r: &(u8, u8)| q.0 <= r.0 && q.1 >= r.1 && (!c.fix_reads || q.0 == r.0);
                need!(r.0 < c.changes && !s.nodes[n].reads.iter().any(|q| cov(q, &r)));
                let mut t = s.clone();
                t.nodes[n].reads.retain(|q| !cov(&r, q));
                insert(&mut t.nodes[n].reads, r);
                t
            }
            ReadAnswer(n, r) => {
                need!(c.clocks && s.nodes[n].reads.contains(&r));
                need!(self.lease_ok(s, n)); // G-LEASE, on a clock read after the decision
                let mut t = s.clone();
                t.nodes[n].reads.retain(|x| *x != r);
                self.answer_read(&mut t, r);
                t
            }
            Renew(n) => {
                let x = &s.nodes[n];
                need!(c.clocks && x.up);
                if x.lease.1 && self.lease_ok(s, n) {
                    need!(!self.quiet(s)); // quiescence cut (5.3): no renewal of a valid lease
                } else {
                    need!(!self.barrier() || (self.ver_read_ok(s) && x.adopted == self.ver(s))); // G-CATCHUP
                }
                let l = self.clock(s, n) + c.lease;
                let mut t = s.clone();
                t.nodes[n].renewing = Some((l, true));
                insert(&mut t.wire, Msg::RenewReq(n as Node, l));
                t
            }
            StoreRenew(m, delivered) => {
                let Msg::RenewReq(n, l) = m else { return None };
                let n = n as usize;
                need!(c.clocks && s.wire.contains(&m)); // only a request at the current version is in the wire
                need!(delivered || (s.drops < c.max_drops && self.faults_ok(s)));
                let matched = s.nodes[n].up && s.nodes[n].renewing == Some((l, true));
                let mut t = s.clone();
                t.lease[n].0 = if c.fix_record { l.max(s.lease[n].0) } else { l }; // (candidate fix: the later)
                self.bump_lease_version(&mut t, n);
                if !delivered {
                    t.drops += 1;
                } else if matched {
                    t.nodes[n].lease = (l, true);
                    t.nodes[n].renewing = None;
                }
                t
            }
            Poll(n) => {
                need!(!self.barrier() && s.nodes[n].up);
                let mut t = s.clone();
                t.nodes[n].adopted = self.ver(s);
                t.nodes[n].polled = self.clock(s, n);
                t
            }
            Crash(n) => {
                need!(s.nodes[n].up && s.crashes < c.max_crashes && self.faults_ok(s));
                let mut t = s.clone();
                let x = &mut t.nodes[n];
                (x.up, x.adopted, x.lease, x.renewing) = (false, 0, (0, s.lease[n].1), None);
                (x.counted, x.lapsed) = ([0; 2], [0; 2]);
                x.outbox.clear();
                x.reads.clear();
                x.acts = [Act { role: Role::Follower, epoch: 0, view: (0, 0), inflight: None }; NA];
                t.crashes += 1;
                t
            }
            Restart(n, o) => {
                need!(!s.nodes[n].up && self.faults_ok(s));
                let mut t = s.clone();
                (t.nodes[n].up, t.nodes[n].off) = (true, o);
                if !self.barrier() {
                    (t.nodes[n].adopted, t.nodes[n].polled) = (self.ver(s), s.now as i8 + o); // a restart polls once
                }
                t
            }
            Drop(m) => {
                need!(s.wire.contains(&m) && s.drops < c.max_drops && self.faults_ok(s));
                // Safety checks: a lost ack only delays the barrier, so it is not taken (README.md).
                need!(c.check != Check::Safety || !matches!(m, Msg::AdoptAck(..)));
                let mut t = s.clone();
                t.wire.retain(|x| *x != m);
                t.drops += 1;
                t
            }
            Skew(n, o) => {
                need!(c.clocks && s.nodes[n].up && s.nodes[n].off != o && s.skews < c.max_skews && self.faults_ok(s));
                let mut t = s.clone();
                t.nodes[n].off = o;
                t.skews += 1;
                t
            }
        };
        Some(t)
    }

    /// recoverTail (4.9, ZoneFollowers and Raft): a part of an Append in the wire, at the log's
    /// next position under an older epoch, that the step making its kind would stage on n now.
    /// Under FENCE's second value (a reading) the log's next position is the one right after the
    /// list n's own Snap restored, while n's area holds nothing after that Snap: the part is of
    /// that Snap's area, at that list's end.
    fn tail_ok(&self, s: &St, t: &St, n: usize, a: usize, q: Part) -> bool {
        let in_wire = s.wire.iter().any(|m| matches!(m, Msg::Append(_, ps) if ps.contains(&Some(q))));
        let e = t.nodes[n].acts[a].epoch;
        let next = if self.recheck() {
            let own = self.area(t, a, e);
            own.len() == 1 && own[0].r.kind == Kind::Snap(q.e, q.p)
        } else {
            q.p as usize == self.hist(s, a).len()
        };
        let fits = in_wire && q.a as usize == a && next && q.e < e;
        fits && self.c.design != LogDesign::PerNodeLogSealed
            && match q.r.kind {
                Kind::Move => true,
                Kind::Change(k) => {
                    let v = self.view(t, n, C);
                    !v.iter().any(|y| y.r.kind == Kind::Change(k)) && Self::changes_in(&v) < self.c.changes
                }
                Kind::Snap(..) => false, // another epoch's Snap: no step makes it on n now
            }
    }

    /// EAGER, then merges state no step tells apart (each a bisimulation, README.md): a down
    /// node's clock offset; a Follower's or Recovering node's view (Recover and Sync load it first)
    /// and a Follower's epoch; a renewal at an old version; lease times every future clock is past;
    /// ack entries of passed epochs, covered acks where no ack can be dropped (any more); and
    /// Appends that can never be accepted nor found by recoverTail.
    /// EAGER: takes Ack, ReadDecide and BarrierScan while any is enabled; returns those it took.
    fn eager(&self, t: &mut St) -> Vec<Action> {
        let mut fired = vec![];
        let mut changed = self.c.eager && self.c.check == Check::Safety && t.broken == 0;
        while changed {
            changed = false;
            for n in 0..self.c.nodes {
                let mut acts = vec![Action::Ack(n), Action::ReadDecide(n)];
                for v in 1..=self.c.changes {
                    acts.extend((0..self.c.actors).map(|a| Action::BarrierScan(n, v, a)));
                }
                for a in acts {
                    if let Some(u) = self.step_raw(t, a).filter(|u| u != t) {
                        (*t, changed) = (u, true);
                        fired.push(a);
                    }
                }
            }
        }
        fired
    }
    /// The steps EAGER takes right after step a from s (for traces).
    pub fn eager_after(&self, s: &St, a: Action) -> Vec<Action> {
        self.step_raw(s, a).map_or(vec![], |mut t| self.eager(&mut t))
    }

    fn normalize(&self, t: &mut St) {
        self.eager(t);
        let low = t.now as i8 - self.c.skew; // no clock reads less than this from now on
        let gone = |l: i8| if l <= low - 2 * self.c.skew { GONE } else { l };
        for (n, x) in t.nodes.iter_mut().enumerate() {
            if !x.up || !self.c.clocks {
                x.off = 0;
            }
            if x.renewing.is_some_and(|r| !r.1) || !self.c.clocks {
                x.renewing = None; // no reply at an old version can ever match it
            }
            if x.lease.0 <= low || !self.c.clocks {
                x.lease = (GONE, false); // run out for good: G-LEASE and Renew's first test fail
            }
            if let Some(r) = x.renewing.as_mut() {
                r.0 = gone(r.0);
            }
            t.lease[n] = if self.c.clocks { (gone(t.lease[n].0), t.lease[n].1 && low < 0) } else { (GONE, false) };
            for y in x.acts.iter_mut() {
                if y.role != Role::Holder {
                    y.view = (0, 0);
                }
                if y.role == Role::Follower {
                    y.epoch = 0;
                }
            }
        }
        let mut epochs = [0u8; NA];
        for (a, x) in t.store.iter().enumerate() {
            epochs[a] = x.epoch;
        }
        let mut resort = false;
        for m in t.wire.iter_mut() {
            match m {
                Msg::RenewReq(_, l) if gone(*l) != *l => (*l, resort) = (GONE, true),
                Msg::AdoptAck(_, _, h) => {
                    for (a, e) in h.iter_mut().enumerate().filter(|(a, e)| **e != 0 && **e < epochs[*a]) {
                        let _ = a;
                        (*e, resort) = (0, true); // an ack of a passed epoch never counts for that actor again
                    }
                }
                _ => {}
            }
        }
        if resort {
            t.wire.sort();
            t.wire.dedup();
        }
        let idle = self.covering() || t.drops >= self.c.max_drops || t.now > self.c.max_time;
        let tail = self.c.design != LogDesign::PerNodeLogSealed;
        // Under FENCE's second value recoverTail can find a part some stored Snap ends at.
        let snaps: Vec<(u8, Kind)> = (0..self.c.actors)
            .flat_map(|a| t.store[a].areas.iter().filter_map(move |x| x.recs.first().map(|y| (a as u8, y.r.kind))))
            .collect();
        let mut dead = 0u64; // bit i: wire[i] is removed
        for (i, m) in t.wire.iter().enumerate() {
            let gone = match m {
                Msg::Append(_, ps) => {
                    let next = |q: &Part| self.area(t, q.a as usize, q.e).len() as u8;
                    let accept = ps.iter().flatten().all(|q| q.p == next(q) && (self.recheck() || q.e == epochs[q.a as usize]));
                    let found = |q: &Part| {
                        !matches!(q.r.kind, Kind::Snap(..))
                            && (q.p == next(q) || (self.recheck() && snaps.contains(&(q.a, Kind::Snap(q.e, q.p)))))
                    };
                    !(accept || (tail && ps.iter().flatten().any(found)))
                }
                Msg::AdoptAck(..) => idle && t.wire.iter().any(|b| covers(b, m)),
                Msg::RenewReq(..) => false,
            };
            dead |= (gone as u64) << i;
        }
        if dead != 0 {
            let mut i = 0;
            t.wire.retain(|_| {
                i += 1;
                dead & (1 << (i - 1)) == 0
            });
        }
    }

    pub fn is_terminal(&self, s: &St) -> bool {
        let mut acts = Vec::new();
        self.actions(s, &mut acts);
        acts.into_iter().all(|a| self.next_state(s, a).is_none())
    }

    /// ReadDecide's whole guard for actor a, with G-LEASE under FIX_DECIDE_LEASE (for witnesses;
    /// the step keeps its own lines, so a plant on either line does not change this).
    pub fn decide_ok(&self, s: &St, n: usize, a: usize) -> bool {
        self.c.clocks && self.read_ok(s, n, a) && (!self.c.fix_decide || self.lease_ok(s, n))
    }
    /// G-LEASE on n's clock now (for witnesses).
    pub fn leased_now(&self, s: &St, n: usize) -> bool {
        self.lease_ok(s, n)
    }
}

impl Model for BarrierModel {
    type State = St;
    type Action = Action;

    /// 3.9: every log empty at epoch 0 with no owner, every node up and a Follower, lease (0, 0),
    /// any offsets; or, with the held cut, n0 Holder of every actor, loaded, with a lease.
    fn init_states(&self) -> Vec<St> {
        let c = &self.c;
        let act = Act { role: Role::Follower, epoch: 0, view: (0, 0), inflight: None };
        let blank = NodeSt {
            up: true, off: 0, adopted: 0, lease: (0, true), renewing: None, outbox: vec![], counted: [0; 2],
            lapsed: [0; 2], reads: vec![], polled: 0, acts: [act; NA],
        };
        let mut offs: Vec<Vec<i8>> = vec![vec![]];
        for _ in 0..c.nodes {
            offs = offs.into_iter().flat_map(|v| (-c.skew..=c.skew).map(move |o| [v.clone(), vec![o]].concat())).collect();
        }
        let store = (0..c.actors).map(|_| ActorStore { areas: vec![], epoch: 0, owner: None }).collect::<Vec<_>>();
        let st = St {
            store, lease: vec![(0, true); c.nodes], sealed: vec![true; c.nodes], nodes: vec![], wire: vec![], now: 0,
            crashes: 0, steals: 0, drops: 0, skews: 0, moves: 0, reached: 0, answered: 0, epoch_at1: [0; NA], unacked1: 0, broken: 0,
            receipts: vec![],
        };
        let one = |o: Vec<i8>| {
            let mut s = St { nodes: o.iter().map(|&off| NodeSt { off, polled: off, ..blank.clone() }).collect(), ..st.clone() };
            if c.held {
                // n0 acquired (under Raft, won the election for) every actor, recovered it and
                // renewed its lease at time 0: the real initial state reaches this with no fault.
                for a in 0..c.actors {
                    (s.store[a].epoch, s.store[a].owner) = (1, Some(0));
                    let mut view = (0, 0);
                    if c.nos == NewOwnerSnapshot::BeforeFirstReply {
                        let r = Rec { epoch: 1, cp: 0, kind: Kind::Snap(0, 0), leased: true };
                        let e = if self.recheck() { 1 } else { 0 };
                        s.store[a].areas = vec![Area { e, recs: vec![Slot { r, late: 0, put_at: 0 }] }];
                        view = (e, 1);
                    }
                    s.nodes[0].acts[a] = Act { role: Role::Holder, epoch: 1, view, inflight: None };
                }
                (s.nodes[0].lease, s.lease[0], s.sealed[0]) = ((o[0] + c.lease, true), (o[0] + c.lease, false), false);
            }
            s
        };
        offs.into_iter().filter(|o| (!c.off0 || o[0] == 0) && c.offs.as_ref().is_none_or(|x| x == o)).map(one).collect()
    }

    fn actions(&self, s: &St, out: &mut Vec<Action>) {
        use Action::*;
        let c = &self.c;
        if c.check == Check::Safety && s.broken != 0 && s.broken & !PRUNABLE == 0 {
            return; // broken by a Refuse or a ReadAnswer: reported, not explored further
        }
        out.push(Tick);
        for n in 0..c.nodes {
            let x = &s.nodes[n];
            for a in 0..c.actors {
                out.extend([Move(n, a), Refuse(n, a), Sync(n, a), Load(n, a), Acquire(n, a), Recover(n, a, None)]);
                if x.acts[a].role == Role::Recovering {
                    let mut seen = vec![];
                    for m in &s.wire {
                        if let Msg::Append(_, ps) = m {
                            for q in ps.iter().flatten().filter(|q| q.a as usize == a) {
                                if insert(&mut seen, *q) {
                                    out.push(Recover(n, a, Some(*q)));
                                }
                            }
                        }
                    }
                }
            }
            out.push(AcquireAll(n));
            out.extend((1..=c.keys).map(|k| Change(n, k)));
            out.extend((1..(1u8 << x.outbox.len().min(7))).filter(|sel| sel.count_ones() as usize <= c.max_batch).map(|sel| Flush(n, sel)));
            for v in 1..=c.changes {
                out.extend([Adopt(n, v), Barrier(n, v)]);
                out.extend((0..c.actors).map(|a| BarrierScan(n, v, a)));
                out.extend((0..c.nodes).map(|m| LapseScan(n, v, m)));
            }
            out.extend([Ack(n), ReadDecide(n)]);
            out.extend(x.reads.iter().map(|&r| ReadAnswer(n, r)));
            out.extend([Renew(n), Poll(n), Crash(n)]);
            out.extend((-c.skew..=c.skew).flat_map(|o| [Restart(n, o), Skew(n, o)]));
        }
        for &m in &s.wire {
            match m {
                Msg::Append(..) => out.extend([StoreReceive(m, true), StoreReceive(m, false)]),
                Msg::RenewReq(..) => out.extend([StoreRenew(m, true), StoreRenew(m, false)]),
                Msg::AdoptAck(..) => {}
            }
            out.push(Drop(m));
        }
    }

    /// A step that changes nothing is a stutter, so it is not a transition.
    fn next_state(&self, s: &St, a: Action) -> Option<St> {
        self.step(s, a).filter(|t| t != s)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        crate::props::properties(self)
    }
}

/// Symmetry over nodes: they are interchangeable in the protocol, and no property or witness
/// reads a node id, so a state and any renaming of its nodes have the same futures. The
/// representative is the least of all renamings (at most 3! of them), so it is canonical: every
/// renaming of a state has the same one. Used only with --sym (Stateright, in DFS).
pub fn representative(s: &St) -> St {
    const P2: [[u8; 3]; 2] = [[0, 1, 2], [1, 0, 2]];
    const P3: [[u8; 3]; 6] = [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]];
    let perms: &[[u8; 3]] = match s.nodes.len() {
        1 => &P3[..1],
        2 => &P2,
        _ => &P3,
    };
    perms.iter().map(|nm| rename(s, nm)).min().expect("one renaming")
}

/// The state with node old renamed nm[old].
fn rename(s: &St, nm: &[u8]) -> St {
    let n = s.nodes.len();
    let rn = |m: Node| nm[m as usize];
    let mut t = s.clone();
    for (old, x) in s.nodes.iter().enumerate() {
        let k = nm[old] as usize;
        t.nodes[k] = NodeSt { lapsed: x.lapsed.map(|b| (0..n).filter(|&m| b & (1 << m) != 0).fold(0, |acc, m| acc | 1 << nm[m])), ..x.clone() };
        (t.lease[k], t.sealed[k]) = (s.lease[old], s.sealed[old]);
    }
    for st in t.store.iter_mut() {
        st.owner = st.owner.map(rn);
    }
    for m in t.wire.iter_mut() {
        match m {
            Msg::Append(k, _) | Msg::AdoptAck(k, _, _) | Msg::RenewReq(k, _) => *k = rn(*k),
        }
    }
    t.wire.sort();
    t
}
