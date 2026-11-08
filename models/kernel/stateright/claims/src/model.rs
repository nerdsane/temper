//! Claims: unique keys and grant uses (kernel protocol 4.4), one small Stateright model.
//!
//! In full: the registry actor reg, which holds the value u of the unique key; the grant-use
//! claims the control actor c holds; Request's claiming branch; ClaimResend, GrantClaim,
//! GotClaim (with its fallback), AskCheck, AnswerCheck (G-ABANDON), SettleClaim (G-RELEASE);
//! Close and its GiveUp message to reg (Deliver, Receive, ReceiveReply of 4.3); G-CLAIM in
//! valid; G-FRESH and G-LEASE where these steps use them. The rest of the kernel is reduced to
//! what these steps read and what can change it; README.md lists each reduction with its
//! citation. Step and check names are the protocol's; each named check is one marked line.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

pub type Node = u8;

// ------------------------------------------------------------------ 2.2 named choices

/// UNIQUE_KEY: KernelRegistryActor | NotEnforced (DIFF-17)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UniqueKey { KernelRegistryActor, NotEnforced }
/// CLIENT_RETRY: KeyedRepeatGetsFirstReceipt | UnkeyedErrorMayHaveApplied (DIFF-08)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClientRetry { KeyedRepeatGetsFirstReceipt, UnkeyedErrorMayHaveApplied }
/// MSG_SEND: KernelRedeliversFromCommit | AtMostOnce (DIFF-12)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MsgSend { KernelRedeliversFromCommit, AtMostOnce }
/// TAKEOVER: WhenOwnerLost | WhenNextNeeded (DIFF-28)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Takeover { WhenOwnerLost, WhenNextNeeded }
/// LOG_DESIGN: PerNodeLogSealed | ZoneFollowers | Raft (no v2 default: the log experiment picks it)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogDesign { PerNodeLogSealed, ZoneFollowers, Raft }

// ------------------------------------------------------------------ switches that are not 2.2 choices
// Each is a reading of the protocol text or a candidate fix; a result that switches one names it.

/// ADOPT: AsWritten (4.5: Adopt clears inflight whenever it drops a part for a) | F4Default (Verus
/// finding F4's default: only when inflight holds a part it drops)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdoptRule { AsWritten, F4Default }
/// GOTCLAIM_SEEN: Unexpired | ExpiredOrNot, the two readings of GotClaim's "k not in its seen" (4.4)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeenReading { Unexpired, ExpiredOrNot }
/// FIX: Off | Fresh | FreshRepeat, candidate fixes of GotClaim's taken branch (RESULTS.md, finding 1)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fix { Off, Fresh, FreshRepeat }
/// GRANT: AsWritten | WaitWhileClaimed, a candidate fix of finding 3: taken only for a bound slot
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GrantRule { AsWritten, WaitWhileClaimed }
/// ATTEMPT_TAKEN: On (R-21, the protocol since the review of 1 November: a claim request carries its
/// attempt's number t, and GotClaim takes a taken(a2, t) only for its own attempt) | Off (the text before it)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttemptTaken { On, Off }
/// CLAIM_ID: Slot (Verus finding F10, the protocol since 1 November: the claim id also names its holder
/// actor and slot) | NoSlot (the text before it: digest(a, k, epoch, p)). Only a size where one key is
/// sent with two operations (`f10`) can tell them apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClaimId { Slot, NoSlot }

// ------------------------------------------------------------------ 3.1 the app, reduced

/// g holds record P, b holds record B (each actor here has its one record of type T), reg holds
/// T's unique key, c holds the uses of one one-time grant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Actor { G, B, Reg, C }
use Actor::*;
impl Actor {
    pub fn i(self) -> usize { self as usize }
}

/// A slot: the value u at reg, or use i of the grant at c.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Slot { U, Use(u8) }
impl Slot {
    pub fn holder(self) -> Actor { if self == Slot::U { Reg } else { C } }
    pub fn idx(self) -> usize { match self { Slot::U => 0, Slot::Use(i) => i as usize } }
}

/// A claim id: digest(a, k, h, s, epoch, p) of the claiming attempt (4.1 Request); the holder actor
/// h is the slot's. Under CLAIM_ID = NoSlot, s is always U: digest(a, k, epoch, p).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Ck { pub a: Actor, pub k: u8, pub e: u8, pub p: u8, pub s: Slot }

/// A client operation on the actor's own record: Create(gives u?), Close, Spend(use).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ReqOp { Create(bool), Close, Spend(u8) }

/// The GiveUp(x, u) message of actor from's Close, whose client key is k.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Mid { pub from: Actor, pub k: u8 }

// ------------------------------------------------------------------ 3.2 records

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Op {
    Client(ReqOp, Option<Ck>), // a client move, with the claim it carries
    Claim(Ck, Slot),
    Bind(Ck),
    Release(Ck),
    Abandon(Ck),
    Apply(Mid),   // reg decides GiveUp m; allowed(GiveUp) is true, so every decision is Apply
    Outcome(Mid), // the sender journals m's outcome, applied
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Key { K(u8), Claim(Ck), Abandon(Ck), Bind(Ck), Release(Ck), Decide(Mid), Outcome(Mid) }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Rec {
    pub epoch: u8,
    pub key: Key,
    pub op: Op,
    pub at: i8,       // the holder's clock (0 unless WINDOW is set)
    pub leased: bool, // ghost, for LS-1
}
impl Rec {
    pub fn fp(&self) -> Option<ReqOp> { if let Op::Client(o, _) = self.op { Some(o) } else { None } }
    pub fn carries(&self) -> Option<(Ck, Slot)> {
        match self.op {
            Op::Client(ReqOp::Create(_), Some(ck)) => Some((ck, Slot::U)),
            Op::Client(ReqOp::Spend(s), Some(ck)) => Some((ck, Slot::Use(s))),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum RecSt { Absent, Open(bool, Option<Ck>), Closed } // Open(gives u, the claim its create carries)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Hold { Free, Claimed(Ck), Bound(Ck) }
impl Hold {
    pub fn ck(self) -> Option<Ck> { match self { Hold::Free => None, Hold::Claimed(c) | Hold::Bound(c) => Some(c) } }
}

/// fold(L) (3.2), the parts the claim steps read.
#[derive(Clone, Debug)]
pub struct Fold {
    pub rec: RecSt,
    pub seen: Vec<(Key, u8, Option<ReqOp>, i8)>, // the dedup index: key -> (position, fp, at)
    pub out: Option<(Mid, bool)>,                // the GiveUp of this actor's Close, pending?
    pub carried: Vec<Ck>,
    pub abandoned: Vec<Ck>,
    pub hold: [Hold; 2], // reg: [u]; c: the uses
}

// ------------------------------------------------------------------ 3.3 to 3.5 state

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub enum Role { #[default] Follower, Recovering, Holder }

/// A node's per-actor state. The view is a length: by S-3 and SC-6 (both proven in Verus) the
/// state it folds to is that of store.log[a][0..len), whatever snapshot it was loaded from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct Na {
    pub role: Role,
    pub epoch: u8,
    pub len: u8,
    pub inflight: Option<(u8, Rec)>,
    pub pend: Option<(Ck, u8)>, // the claim and the workload item waiting for it
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct NodeSt { pub up: bool, pub leased: bool, pub off: i8, pub a: [Na; 4] }

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct Ast { pub log: Vec<Rec>, pub epoch: u8, pub owner: Option<Node> }

/// The attempt number t of R-21 (`asked[n][a]`, 3.4) is kept as one bit: true while t is the number of
/// the latest attempt with its claim id. GotClaim only tests t2 = t against `pend`, whose attempt is
/// the latest with its claim id, and the attempts with one claim id are made one after another by the
/// one node that holds its epoch (SC-1(a), proven in Verus); so the bit loses nothing. Under
/// ATTEMPT_TAKEN = Off it is always true.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Res { Granted, Taken(Actor, bool), Released }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum W {
    Append(Node, Actor, u8, u8, Rec), // (n, a, e, p, r): one part; MAX_BATCH = 1
    ClaimReq(Ck, Slot, bool), // bool: its t is the latest attempt's (R-21)
    ClaimAns(Ck, Res),
    Check(Ck),
    CheckAns(Ck, bool), // true: bound, false: abandoned
    Msg(Mid),
    MsgReply(Mid), // applied
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Why { Different, Exists, HeldBy(Actor) }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Ans {
    Receipt(Actor, u8, ReqOp, u8),
    Conflict(Actor, u8, ReqOp, Why),
    Refused(Actor, u8, ReqOp, u8, i8), // (a, k, op, L, the clock it was decided at)
}

/// A set kept as a sorted Vec.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Set<T>(pub Vec<T>);
impl<T> Default for Set<T> {
    fn default() -> Self { Set(Vec::new()) }
}
impl<T: Ord + Copy> Set<T> {
    pub fn contains(&self, x: &T) -> bool { self.0.binary_search(x).is_ok() }
    pub fn insert(&mut self, x: T) { if let Err(i) = self.0.binary_search(&x) { self.0.insert(i, x) } }
    pub fn remove(&mut self, x: &T) { if let Ok(i) = self.0.binary_search(x) { self.0.remove(i); } }
    pub fn iter(&self) -> std::slice::Iter<'_, T> { self.0.iter() }
}

// Ghost bits, each set by the step at which a property's condition is read (props.rs).
pub const BAD_U3: u8 = 1; // a record carrying ck landed while its holder actor's log had no Claim(ck)
pub const BAD_S2D: u8 = 2; // a ClaimAns(ck, taken(a2)) was sent that S-2(d) does not allow
pub const BAD_HELD_SELF: u8 = 4; // diagnostic: a Conflict(held by a) answered to a key whose move is in a's log
pub const BAD_SC5: u8 = 8; // a granted, abandoned or message reply was sent that names no accepted record
pub const BAD_S2D_R: u8 = 16; // diagnostic: as BAD_S2D, for finding 2's restatement of S-2(d)

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct St {
    pub st: Vec<Ast>, // indexed by Actor
    pub nodes: Vec<NodeSt>,
    pub wire: Set<W>,
    pub now: u8,
    pub answers: Set<Ans>,
    pub pending: u8,    // liveness: workload items still retried (bit i)
    pub excused: u8,    // liveness: creates answered in a way that breaks L-8's premise (bit i)
    pub again: [Option<u8>; 3], // ROUNDS 2: reg's log length when item i's client began its second round
    pub sends: [u8; 6], // CLIENT_RETRY's second value: send ids used per item
    pub counts: [u8; 7], // crashes, steals, drops, lapses, adopts, reloads, skews
    pub bad: u8,
    pub lost_reply: bool, // ghost, for M-3's witness: a GiveUp's reply was lost
}
pub const CRASHES: usize = 0;
pub const STEALS: usize = 1;
pub const DROPS: usize = 2;
pub const LAPSES: usize = 3;
pub const ADOPTS: usize = 4;
pub const RELOADS: usize = 5;
pub const SKEWS: usize = 6;

// ------------------------------------------------------------------ constants

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Check { Safety, Quiescence, Fair }

#[derive(Clone, Debug)]
pub struct Cfg {
    pub size: String,
    pub nodes: u8,
    pub actors: Vec<Actor>,
    pub uses: u8,                      // GRANT_USES
    pub work: Vec<(Actor, u8, ReqOp)>, // the fixed workload: (actor, key, op)
    pub open: bool,                    // P and B start open
    pub held: bool,                    // start with every actor held at epoch 1 (README, reduction 12)
    pub window: Option<i8>,            // WINDOW (none: keys never expire, and there is no time)
    pub skew: i8,
    pub max_time: u8,
    pub max: [u8; 7],                  // bounds, indexed as St.counts
    pub max_log: u8,                   // most records in one actor's log (a check bound; safety only)
    pub max_sends: u8,
    pub unique: UniqueKey,
    pub retry: ClientRetry,
    pub msg_send: MsgSend,
    pub takeover: Takeover,
    pub design: LogDesign,
    pub adopt: AdoptRule,
    pub seen: SeenReading,
    pub fix: Fix,
    pub grant: GrantRule,
    pub attempt: AttemptTaken,
    pub claim_id: ClaimId,
    pub rounds: u8, // liveness: rounds of retries per request (1, or 2: a client may send again after an answer)
    pub check: Check,
}

pub struct CM { pub c: Cfg }

// ------------------------------------------------------------------ step witnesses

pub const FLAGS: [&str; 11] = ["W-SC3", "W-M1", "W-REGTAKE", "W-FB", "W-FB-RECEIPT", "W-FB-NONE", "W-HELD-SELF", "W-S2d", "W-LS1", "W-RELOAD", "W-F4"];
const W_SC3: usize = 0;
const W_M1: usize = 1;
const W_REGTAKE: usize = 2;
const W_FB: usize = 3;
const W_FB_RECEIPT: usize = 4;
const W_FB_NONE: usize = 5;
const W_HELD_SELF: usize = 6;
const W_S2D: usize = 7;
const W_LS1: usize = 8;
const W_RELOAD: usize = 9;
const W_F4: usize = 10;
static FLAG: [AtomicBool; 11] = [const { AtomicBool::new(false) }; 11];
fn flag(i: usize) { FLAG[i].store(true, Relaxed) }
pub fn flagged(id: &str) -> bool { FLAGS.iter().position(|&f| f == id).is_some_and(|i| FLAG[i].load(Relaxed)) }

// ------------------------------------------------------------------ 4. steps

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    Request(Node, u8),
    StoreReceive(W, bool), // bool: the reply is delivered
    Sync(Node, Actor),
    Acquire(Node, Actor),
    AcquireAll(Node),
    Recover(Node, Actor, Option<W>), // Some: recoverTail stages that part again
    ClaimResend(Node, Actor),
    GrantClaim(Node, W),
    GotClaim(Node, W),
    AskCheck(Node, Slot),
    AnswerCheck(Node, W),
    SettleClaim(Node, Slot, W),
    Deliver(Node, Actor),
    Receive(Node, W),
    ReceiveReply(Node, W),
    Crash(Node),
    Restart(Node, i8),
    Drop(W),
    Lapse(Node),
    Renew(Node),
    Adopt(Node, Actor, bool), // bool: the part in flight was already sent (F4)
    Reload(Node, Actor),
    Tick,
    Skew(Node, i8),
    Retry(u8), // ROUNDS 2: item i's client, answered with no receipt, sends again: a second round
}

impl CM {
    fn keyed(&self) -> bool { self.c.retry == ClientRetry::KeyedRepeatGetsFirstReceipt }
    fn enforced(&self) -> bool { self.c.unique == UniqueKey::KernelRegistryActor }
    pub fn live(&self) -> bool { self.c.check != Check::Safety }
    pub fn clock(&self, s: &St, n: Node) -> i8 {
        if self.c.window.is_some() { s.now as i8 + s.nodes[n as usize].off } else { 0 }
    }
    fn unexpired(&self, at: i8, t: i8) -> bool { self.c.window.is_none_or(|w| at as i16 + w as i16 > t as i16) }
    pub fn slots(&self) -> Vec<Slot> {
        let mut v = vec![];
        if self.c.actors.contains(&Reg) { v.push(Slot::U) }
        if self.c.actors.contains(&C) { v.extend((0..self.c.uses).map(Slot::Use)) }
        v
    }
    pub fn na(&self, s: &St, n: Node, a: Actor) -> Na { s.nodes[n as usize].a[a.i()] }

    pub fn fold(&self, a: Actor, log: &[Rec]) -> Fold {
        let mut f = Fold { rec: RecSt::Absent, seen: vec![], out: None, carried: vec![], abandoned: vec![], hold: [Hold::Free; 2] };
        for (i, r) in log.iter().enumerate() {
            match f.seen.iter_mut().find(|e| e.0 == r.key) {
                None => f.seen.push((r.key, i as u8, r.fp(), r.at)),
                Some(e) if !self.unexpired(e.3, r.at) => *e = (r.key, i as u8, r.fp(), r.at),
                Some(_) => {}
            }
            if let Some((ck, _)) = r.carries() { f.carried.push(ck) }
            match r.op {
                Op::Client(ReqOp::Create(u), ck) => f.rec = RecSt::Open(u, ck),
                Op::Client(ReqOp::Close, _) => {
                    let gave = matches!(f.rec, RecSt::Open(true, _)) && self.enforced(); // NotEnforced: no GiveUp
                    f.rec = RecSt::Closed;
                    if let (true, Key::K(k)) = (gave, r.key) { f.out = Some((Mid { from: a, k }, true)) }
                }
                Op::Client(ReqOp::Spend(_), _) => {}
                Op::Claim(ck, sl) => f.hold[sl.idx()] = Hold::Claimed(ck),
                Op::Bind(ck) => f.hold.iter_mut().filter(|h| **h == Hold::Claimed(ck)).for_each(|h| *h = Hold::Bound(ck)),
                Op::Release(ck) => f.hold.iter_mut().filter(|h| **h == Hold::Claimed(ck)).for_each(|h| *h = Hold::Free),
                Op::Abandon(ck) => f.abandoned.push(ck),
                Op::Apply(m) => {
                    if f.hold[0].ck().is_some_and(|c| c.a == m.from) { f.hold[0] = Hold::Free } // GiveUp frees a matching hold
                }
                Op::Outcome(m) => {
                    if let Some((m2, p)) = &mut f.out && *m2 == m { *p = false }
                }
            }
        }
        f
    }
    pub fn view(&self, s: &St, n: Node, a: Actor) -> Fold {
        self.fold(a, &s.st[a.i()].log[..self.na(s, n, a).len as usize])
    }
    fn seen_unexpired(&self, f: &Fold, k: Key, t: i8) -> Option<(u8, Option<ReqOp>)> {
        f.seen.iter().find(|e| e.0 == k && self.unexpired(e.3, t)).map(|e| (e.1, e.2))
    }

    /// allowed(S, op, v) (3.2) for the client operations; the claim part is G-CLAIM.
    pub fn allowed(&self, f: &Fold, op: ReqOp, ck: Option<Ck>, ignore_claim: bool) -> bool {
        let named = |c: Ck| self.c.claim_id == ClaimId::NoSlot || Some(c.s) == self.needs_claim(op);
        let claim = ignore_claim || ck.is_some_and(|c| !f.abandoned.contains(&c) && named(c)); // G-CLAIM: names its slot
        match op {
            ReqOp::Create(u) => f.rec == RecSt::Absent && (!u || !self.enforced() || claim),
            ReqOp::Close => matches!(f.rec, RecSt::Open(..)),
            ReqOp::Spend(_) => matches!(f.rec, RecSt::Open(..)) && claim,
        }
    }
    /// valid(S, r) (3.2).
    pub fn valid(&self, f: &Fold, r: &Rec) -> bool {
        let client = matches!(r.op, Op::Client(..));
        if (!client || self.keyed()) && self.seen_unexpired(f, r.key, r.at).is_some() { return false } // G-DEDUP
        match r.op {
            Op::Client(op, ck) => self.allowed(f, op, ck, false),
            Op::Apply(_) => true,
            Op::Outcome(m) => f.out == Some((m, true)),
            Op::Abandon(ck) => !f.abandoned.contains(&ck) && !f.carried.contains(&ck), // G-ABANDON
            Op::Claim(ck, sl) => !f.seen.iter().any(|e| e.0 == Key::Claim(ck)) && f.hold[sl.idx()] == Hold::Free,
            Op::Bind(ck) | Op::Release(ck) => f.hold.contains(&Hold::Claimed(ck)), // G-RELEASE
        }
    }
    fn needs_claim(&self, op: ReqOp) -> Option<Slot> {
        match op {
            ReqOp::Create(true) if self.enforced() => Some(Slot::U),
            ReqOp::Spend(i) => Some(Slot::Use(i)),
            _ => None,
        }
    }
    fn holder(&self, s: &St, n: Node, a: Actor) -> bool {
        s.nodes[n as usize].up && self.na(s, n, a).role == Role::Holder
    }
    fn serving(&self, s: &St, n: Node, a: Actor) -> bool {
        let x = self.na(s, n, a);
        self.holder(s, n, a) && x.inflight.is_none() && x.pend.is_none()
            && s.nodes[n as usize].leased // G-LEASE
    }
    fn fresh(&self, s: &St, n: Node, a: Actor) -> bool {
        let x = self.na(s, n, a);
        s.st[a.i()].epoch == x.epoch && s.st[a.i()].log.len() == x.len as usize // G-FRESH
    }
    pub fn is_steal(&self, s: &St, a: Actor) -> bool {
        s.st[a.i()].owner.is_some_and(|o| {
            let x = self.na(s, o, a);
            s.nodes[o as usize].up && x.role != Role::Follower && x.epoch == s.st[a.i()].epoch
        })
    }
    pub fn item(&self, a: Actor, k: u8, op: ReqOp) -> Option<usize> {
        if self.keyed() { self.c.work.iter().position(|&w| w == (a, k, op)) } else { Some((k % 8) as usize) }
    }
    fn answer(&self, t: &mut St, x: Ans) {
        let (Ans::Receipt(a, k, op, _) | Ans::Conflict(a, k, op, _) | Ans::Refused(a, k, op, _, _)) = x;
        if let Some(i) = self.item(a, k, op) {
            t.pending &= !(1 << i);
            // L-8's premise is false for this create: its record exists, or another actor claimed u during
            // this round of retries (the first round starts with reg's log empty; a second, at length `from`)
            if let (true, Ans::Conflict(_, _, ReqOp::Create(true), why)) = (self.live(), x) {
                let reg = &t.st[Reg.i()].log;
                let from = t.again.get(i).copied().flatten().map_or(0, |f| f as usize);
                let start = self.fold(Reg, &reg[..from]).hold[0];
                let other = |a2: Actor| start.ck().is_some_and(|c| c.a == a2)
                    || reg[from..].iter().any(|r| matches!(r.op, Op::Claim(c2, Slot::U) if c2.a == a2));
                if why == Why::Exists || matches!(why, Why::HeldBy(a2) if a2 != a && other(a2)) { t.excused |= 1 << i }
            }
        }
        if !matches!(x, Ans::Conflict(_, _, _, Why::HeldBy(_))) { t.answers.insert(x) } // no property reads a held-by conflict
    }
    /// Puts a reply on the wire, and records for SC-5(b), when it is sent, whether it names an accepted record.
    fn send(&self, t: &mut St, w: W) {
        let log = |a: Actor| &t.st[a.i()].log;
        let named = match w {
            W::MsgReply(m) => log(Reg).iter().any(|r| r.key == Key::Decide(m)),
            W::ClaimAns(ck, Res::Granted) => self.slots().iter().any(|&sl| log(sl.holder()).iter().any(|r| r.op == Op::Claim(ck, sl))),
            W::CheckAns(ck, false) => log(ck.a).iter().any(|r| r.op == Op::Abandon(ck)),
            _ => true,
        };
        if !named { t.bad |= BAD_SC5 }
        t.wire.insert(w);
    }

    /// stage(n, a, r) (4): when inflight none, valid at the view, and G-LEASE. Under the cut of
    /// 4.10 (MAX_BATCH = 1) the part goes on the wire as its own Append.
    fn stage(&self, t: &mut St, n: Node, a: Actor, key: Key, op: Op) -> bool {
        let x = self.na(t, n, a);
        let leased = t.nodes[n as usize].leased;
        if x.inflight.is_some() || !leased { return false } // G-LEASE
        if !self.live() && x.len >= self.c.max_log { return false } // check bound
        let r = Rec { epoch: x.epoch, key, op, at: self.clock(t, n), leased };
        if !self.valid(&self.view(t, n, a), &r) { return false }
        t.nodes[n as usize].a[a.i()].inflight = Some((x.len, r));
        t.wire.insert(W::Append(n, a, x.epoch, x.len, r));
        true
    }
    /// confirmed(n, a, p, r) (4.1).
    fn confirmed(&self, t: &mut St, a: Actor, p: u8, r: Rec) {
        match r.op {
            Op::Client(op, _) => if let Key::K(k) = r.key {
                self.answer(t, Ans::Receipt(a, k, op, p)); // G-ACK
                if op == ReqOp::Close && self.c.msg_send == MsgSend::AtMostOnce // the kernel sends it once, now
                    && let Some((m, true)) = self.fold(a, &t.st[a.i()].log[..=p as usize]).out { t.wire.insert(W::Msg(m)) }
            },
            Op::Apply(m) => self.send(t, W::MsgReply(m)),
            Op::Claim(ck, _) => self.send(t, W::ClaimAns(ck, Res::Granted)),
            Op::Abandon(ck) => self.send(t, W::CheckAns(ck, false)),
            _ => {}
        }
    }
    fn grant(&self, t: &mut St, a: Actor, to: Option<Node>) {
        let x = &mut t.st[a.i()];
        x.epoch += 1; // G-BUMP
        x.owner = to;
        if let Some(n) = to {
            let e = x.epoch;
            t.nodes[n as usize].a[a.i()] = Na { role: Role::Recovering, epoch: e, ..Na::default() };
        }
    }
    fn load(&self, t: &mut St, n: Node, a: Actor) {
        t.nodes[n as usize].a[a.i()].len = t.st[a.i()].log.len() as u8; // G-LOAD: from the store, never the disk alone
    }

    pub fn step(&self, s: &St, act: Action) -> Option<St> {
        let c = &self.c;
        let mut t = s.clone();
        match act {
            // ------------------------------------------------ 4.1, with 4.4's claiming branch
            Action::Request(n, i) => {
                let (a, k0, op) = c.work[i as usize];
                if self.live() && s.pending & (1 << i) == 0 { return None }
                if !self.serving(s, n, a) { return None }
                let k = if self.keyed() { k0 } else {
                    if s.sends[i as usize] >= c.max_sends { return None }
                    t.sends[i as usize] += 1;
                    i + 8 * s.sends[i as usize] // a fresh send id
                };
                let (x, f, now) = (self.na(s, n, a), self.view(s, n, a), self.clock(s, n));
                let rep = if self.keyed() { self.seen_unexpired(&f, Key::K(k), now) } else { None };
                if let Some((pos, f0)) = rep { // a repeat
                    if f0 != Some(op) { self.answer(&mut t, Ans::Conflict(a, k, op, Why::Different)) }
                    else {
                        self.answer(&mut t, Ans::Receipt(a, k, op, pos)); // G-FP: the first receipt
                        if x.epoch > s.st[a.i()].log[pos as usize].epoch { flag(W_SC3) }
                    }
                } else if matches!(op, ReqOp::Create(_)) && f.rec != RecSt::Absent {
                    if !self.fresh(s, n, a) { return None } // G-FRESH
                    self.answer(&mut t, Ans::Conflict(a, k, op, Why::Exists));
                } else if !self.allowed(&f, op, None, true) {
                    if !self.fresh(s, n, a) { return None } // G-FRESH
                    self.answer(&mut t, Ans::Refused(a, k, op, x.len, now));
                } else if let Some(sl) = self.needs_claim(op) {
                    let ck = Ck { a, k, e: x.epoch, p: x.len, s: if c.claim_id == ClaimId::Slot { sl } else { Slot::U } }; // F10: names its slot
                    if c.attempt == AttemptTaken::On { // asked[n][a] + 1: every earlier attempt's t is now older
                        t.wire = Set(t.wire.0.iter().map(|&w| match w {
                            W::ClaimReq(c2, s2, true) if c2 == ck => W::ClaimReq(c2, s2, false),
                            W::ClaimAns(c2, Res::Taken(a2, true)) if c2 == ck => W::ClaimAns(c2, Res::Taken(a2, false)),
                            w => w,
                        }).collect());
                        t.wire.0.sort();
                        t.wire.0.dedup();
                    }
                    t.nodes[n as usize].a[a.i()].pend = Some((ck, i));
                    t.wire.insert(W::ClaimReq(ck, sl, true));
                } else if !self.stage(&mut t, n, a, Key::K(k), Op::Client(op, None)) { return None }
            }
            Action::StoreReceive(w, delivered) => {
                let W::Append(n, a, e, p, r) = w else { return None };
                if !s.wire.contains(&w) { return None }
                if e != s.st[a.i()].epoch { return None } // G-EPOCH
                if p as usize != s.st[a.i()].log.len() { return None } // G-POS
                if !delivered {
                    if s.counts[DROPS] >= c.max[DROPS] { return None }
                    t.counts[DROPS] += 1;
                    if matches!(r.op, Op::Apply(_)) { t.lost_reply = true }
                }
                if let Some((ck, sl)) = r.carries()
                    && !s.st[sl.holder().i()].log.iter().any(|x| x.op == Op::Claim(ck, sl)) { t.bad |= BAD_U3 }
                t.st[a.i()].log.push(r);
                let x = self.na(&t, n, a);
                if delivered && t.nodes[n as usize].up && x.role != Role::Follower && x.epoch == e && x.inflight == Some((p, r)) {
                    let y = &mut t.nodes[n as usize].a[a.i()];
                    y.len += 1;
                    y.inflight = None;
                    self.confirmed(&mut t, a, p, r);
                }
            }
            Action::Sync(n, a) => {
                let x = self.na(s, n, a);
                if !(s.nodes[n as usize].up && x.role != Role::Follower) { return None }
                self.load(&mut t, n, a);
                if let Some((p, r)) = x.inflight {
                    let log = &s.st[a.i()].log;
                    if log.len() > p as usize {
                        if log[p as usize] == r { self.confirmed(&mut t, a, p, r) } // G-ACK: it landed
                        t.nodes[n as usize].a[a.i()].inflight = None;
                    } else if s.st[a.i()].epoch == x.epoch {
                        t.wire.insert(W::Append(n, a, x.epoch, p, r)); // G-SETTLE: send the same part again
                    }
                }
                if s.st[a.i()].epoch != x.epoch { t.nodes[n as usize].a[a.i()] = Na::default() }
            }
            Action::Acquire(n, a) => {
                let x = self.na(s, n, a);
                if c.design == LogDesign::Raft || !s.nodes[n as usize].up { return None }
                if x.role != Role::Follower && x.epoch == s.st[a.i()].epoch { return None }
                let steal = self.is_steal(s, a);
                if steal && s.counts[STEALS] >= c.max[STEALS] { return None }
                t.counts[STEALS] += steal as u8;
                if a == Reg && self.fold(Reg, &s.st[Reg.i()].log).hold.iter().any(|h| matches!(h, Hold::Claimed(_))) { flag(W_REGTAKE) }
                let old = s.st[a.i()].owner;
                self.grant(&mut t, a, Some(n));
                if let (LogDesign::PerNodeLogSealed, Some(m)) = (c.design, old) { // G-SEAL
                    for &b in &c.actors {
                        if b != a && t.st[b.i()].owner == Some(m) { self.grant(&mut t, b, None) }
                    }
                }
            }
            Action::AcquireAll(n) => {
                if c.design != LogDesign::Raft || !s.nodes[n as usize].up { return None }
                if c.actors.iter().all(|&b| { let x = self.na(s, n, b); x.role != Role::Follower && x.epoch == s.st[b.i()].epoch }) { return None }
                let steal = c.actors.iter().any(|&b| self.is_steal(s, b));
                if steal && s.counts[STEALS] >= c.max[STEALS] { return None }
                t.counts[STEALS] += steal as u8;
                if self.fold(Reg, &s.st[Reg.i()].log).hold.iter().any(|h| matches!(h, Hold::Claimed(_))) && c.actors.contains(&Reg) { flag(W_REGTAKE) }
                for &b in &c.actors { self.grant(&mut t, b, Some(n)) }
            }
            Action::Recover(n, a, tail) => {
                let x = self.na(s, n, a);
                if !(s.nodes[n as usize].up && x.role == Role::Recovering && x.inflight.is_none()) { return None }
                self.load(&mut t, n, a);
                if s.st[a.i()].epoch != x.epoch {
                    if tail.is_some() { return None }
                    t.nodes[n as usize].a[a.i()] = Na::default();
                    return Some(t);
                }
                match tail {
                    None => t.nodes[n as usize].a[a.i()].role = Role::Holder,
                    Some(w) => { // recoverTail (4.9): ZoneFollowers and Raft
                        let W::Append(_, a2, e2, p, r) = w else { return None };
                        if c.design == LogDesign::PerNodeLogSealed || a2 != a || !s.wire.contains(&w) { return None }
                        if p as usize != s.st[a.i()].log.len() || e2 >= x.epoch { return None }
                        let ok = match r.op { // the guard of the step that makes it, beyond valid
                            Op::Client(..) | Op::Apply(_) => true,
                            Op::Claim(ck, sl) => s.wire.contains(&W::ClaimReq(ck, sl, true)) || s.wire.contains(&W::ClaimReq(ck, sl, false)),
                            Op::Bind(ck) => s.wire.contains(&W::CheckAns(ck, true)),
                            Op::Release(ck) => s.wire.contains(&W::CheckAns(ck, false)),
                            Op::Abandon(ck) => s.wire.contains(&W::Check(ck)),
                            Op::Outcome(m) => s.wire.contains(&W::MsgReply(m)),
                        };
                        if !ok || !self.stage(&mut t, n, a, r.key, r.op) { return None }
                    }
                }
            }
            // ------------------------------------------------ 4.4 claims
            Action::ClaimResend(n, a) => {
                let Some((ck, i)) = self.na(s, n, a).pend else { return None };
                let sl = self.needs_claim(c.work[i as usize].2)?;
                if !self.holder(s, n, a) || s.wire.contains(&W::ClaimReq(ck, sl, true)) { return None }
                t.wire.insert(W::ClaimReq(ck, sl, true));
            }
            Action::GrantClaim(n, w) => {
                let W::ClaimReq(ck, sl, tt) = w else { return None };
                let h = sl.holder();
                if !s.wire.contains(&w) || !self.serving(s, n, h) { return None }
                let f = self.view(s, n, h);
                let hold = f.hold[sl.idx()];
                if f.seen.iter().any(|e| e.0 == Key::Claim(ck)) {
                    self.send(&mut t, W::ClaimAns(ck, if hold.ck() == Some(ck) { Res::Granted } else { Res::Released }));
                } else if hold == Hold::Free {
                    if !self.stage(&mut t, n, h, Key::Claim(ck), Op::Claim(ck, sl)) { return None } // answered on confirm
                } else if matches!(hold, Hold::Claimed(c2) if c2.a == ck.a) {
                    return None; // a's own earlier claim: its Check settles it first
                } else if matches!(hold, Hold::Claimed(_)) && c.grant == GrantRule::WaitWhileClaimed {
                    return None; // candidate fix of finding 3 only
                } else {
                    if !self.fresh(s, n, h) { return None } // G-FRESH
                    let a2 = hold.ck()?.a;
                    let stored = self.fold(h, &s.st[h.i()].log).hold[sl.idx()];
                    let logged = stored.ck().is_some_and(|x| x.a == a2);
                    if !(logged && a2 != ck.a) { t.bad |= BAD_S2D }
                    if !(logged && (a2 != ck.a || matches!(stored, Hold::Bound(_)))) { t.bad |= BAD_S2D_R }
                    flag(W_S2D);
                    t.wire.insert(W::ClaimAns(ck, Res::Taken(a2, tt))); // taken(a2, t): the request's own t
                }
            }
            Action::GotClaim(n, w) => {
                let W::ClaimAns(ck, res) = w else { return None };
                let (a, x) = (ck.a, self.na(s, n, ck.a));
                if !s.wire.contains(&w) || !self.holder(s, n, a) || x.inflight.is_some() { return None }
                let Some((pck, i)) = x.pend else { return None };
                if pck != ck || !s.nodes[n as usize].leased { return None } // G-LEASE
                let (op, k, f, now) = (c.work[i as usize].2, ck.k, self.view(s, n, a), self.clock(s, n));
                t.nodes[n as usize].a[a.i()].pend = None;
                let rep = if self.keyed() { self.seen_unexpired(&f, Key::K(k), now) } else { None }; // Request's repeat test
                match res {
                    Res::Granted => {
                        let in_seen = match c.seen { // "k not in its seen"
                            SeenReading::Unexpired => rep.is_some(),
                            SeenReading::ExpiredOrNot => self.keyed() && f.seen.iter().any(|e| e.0 == Key::K(k)),
                        };
                        if self.allowed(&f, op, Some(ck), false) && !in_seen {
                            if !self.stage(&mut t, n, a, Key::K(k), Op::Client(op, Some(ck))) { return None } // G-CLAIM: carries ck
                        } else { // answer as Request would, after G-FRESH; the claim waits for Check
                            if !self.fresh(s, n, a) { return None } // G-FRESH
                            flag(W_FB);
                            if let Some((pos, f0)) = rep {
                                if f0 != Some(op) { self.answer(&mut t, Ans::Conflict(a, k, op, Why::Different)) }
                                else { flag(W_FB_RECEIPT); self.answer(&mut t, Ans::Receipt(a, k, op, pos)) }
                            } else if matches!(op, ReqOp::Create(_)) && f.rec != RecSt::Absent {
                                self.answer(&mut t, Ans::Conflict(a, k, op, Why::Exists));
                            } else if !self.allowed(&f, op, None, true) {
                                self.answer(&mut t, Ans::Refused(a, k, op, x.len, now));
                            } else { flag(W_FB_NONE) } // Request would claim again: no answer
                        }
                    }
                    Res::Taken(a2, tt) => {
                        if c.attempt == AttemptTaken::On && !tt { return None } // when t2 = t: only this attempt's own answer (R-21)
                        if c.fix != Fix::Off && !self.fresh(s, n, a) { return None } // candidate fix only: G-FRESH
                        if let (Fix::FreshRepeat, Some((pos, f0))) = (c.fix, rep) { // candidate fix only: a repeat
                            self.answer(&mut t, if f0 == Some(op) { Ans::Receipt(a, k, op, pos) } else { Ans::Conflict(a, k, op, Why::Different) });
                            return Some(t);
                        }
                        // diagnostic: a Conflict(held by a) to a repeat, within the window, of a move in a's log
                        let done = self.seen_unexpired(&self.fold(a, &s.st[a.i()].log), Key::K(k), now);
                        if a2 == a && done.is_some_and(|d| d.1 == Some(op)) { flag(W_HELD_SELF); t.bad |= BAD_HELD_SELF }
                        self.answer(&mut t, Ans::Conflict(a, k, op, Why::HeldBy(a2)))
                    }
                    Res::Released => {} // the client's retry starts a new attempt
                }
            }
            Action::AskCheck(n, sl) => {
                let h = sl.holder();
                if !self.holder(s, n, h) { return None }
                let Hold::Claimed(ck) = self.view(s, n, h).hold[sl.idx()] else { return None };
                if s.wire.contains(&W::Check(ck)) { return None }
                t.wire.insert(W::Check(ck));
            }
            Action::AnswerCheck(n, w) => {
                let W::Check(ck) = w else { return None };
                let x = self.na(s, n, ck.a);
                if !s.wire.contains(&w) || !self.holder(s, n, ck.a) || x.inflight.is_some() { return None }
                if x.pend.is_some_and(|p| p.0 == ck) || !s.nodes[n as usize].leased { return None } // a live attempt first; G-LEASE
                let f = self.view(s, n, ck.a);
                if f.abandoned.contains(&ck) { self.send(&mut t, W::CheckAns(ck, false)) }
                else if f.carried.contains(&ck) { t.wire.insert(W::CheckAns(ck, true)) }
                else if !self.stage(&mut t, n, ck.a, Key::Abandon(ck), Op::Abandon(ck)) { return None } // G-ABANDON
            }
            Action::SettleClaim(n, sl, w) => {
                let W::CheckAns(ck, bound) = w else { return None };
                let h = sl.holder();
                if !s.wire.contains(&w) || !self.serving(s, n, h) { return None }
                if self.view(s, n, h).hold[sl.idx()] != Hold::Claimed(ck) { return None }
                let (key, op) = if bound { (Key::Bind(ck), Op::Bind(ck)) } else { (Key::Release(ck), Op::Release(ck)) }; // G-RELEASE
                if !self.stage(&mut t, n, h, key, op) { return None }
            }
            // ------------------------------------------------ 4.3, for the GiveUp message
            Action::Deliver(n, a) => {
                if c.msg_send == MsgSend::AtMostOnce || !self.holder(s, n, a) { return None } // AtMostOnce: sent at confirm
                let Some((m, true)) = self.view(s, n, a).out else { return None }; // G-CONFIRMED
                if s.wire.contains(&W::Msg(m)) { return None }
                t.wire.insert(W::Msg(m));
            }
            Action::Receive(n, w) => {
                let W::Msg(m) = w else { return None };
                if !s.wire.contains(&w) || !self.serving(s, n, Reg) { return None }
                if self.seen_unexpired(&self.view(s, n, Reg), Key::Decide(m), self.clock(s, n)).is_some() {
                    self.send(&mut t, W::MsgReply(m)); // G-MDEDUP: the first decision again (always applied)
                    flag(W_M1);
                } else if !self.stage(&mut t, n, Reg, Key::Decide(m), Op::Apply(m)) { return None }
            }
            Action::ReceiveReply(n, w) => {
                let W::MsgReply(m) = w else { return None };
                if !s.wire.contains(&w) || !self.serving(s, n, m.from) { return None }
                if !self.stage(&mut t, n, m.from, Key::Outcome(m), Op::Outcome(m)) { return None }
            }
            // ------------------------------------------------ 4.8 faults, and the reduced rest
            Action::Crash(n) => {
                if !s.nodes[n as usize].up || s.counts[CRASHES] >= c.max[CRASHES] { return None }
                t.counts[CRASHES] += 1;
                t.nodes[n as usize] = NodeSt { up: false, leased: false, off: 0, a: [Na::default(); 4] };
            }
            Action::Restart(n, o) => {
                if s.nodes[n as usize].up { return None }
                t.nodes[n as usize].up = true;
                t.nodes[n as usize].off = o;
            }
            Action::Drop(w) => {
                if !s.wire.contains(&w) || s.counts[DROPS] >= c.max[DROPS] { return None }
                t.counts[DROPS] += 1;
                if matches!(w, W::MsgReply(_)) { t.lost_reply = true }
                t.wire.remove(&w);
            }
            Action::Lapse(n) => { // the lease runs out, or is revoked: G-LEASE now fails
                if !(s.nodes[n as usize].up && s.nodes[n as usize].leased) || s.counts[LAPSES] >= c.max[LAPSES] { return None }
                if c.actors.iter().any(|&a| self.holder(s, n, a)) { flag(W_LS1) }
                t.counts[LAPSES] += 1;
                t.nodes[n as usize].leased = false;
            }
            Action::Renew(n) => { // a renewal lands and its reply is delivered
                if !s.nodes[n as usize].up || s.nodes[n as usize].leased { return None }
                t.nodes[n as usize].leased = true;
            }
            Action::Adopt(n, a, sent) => { // Adopt (4.5) clears inflight[n][a]
                let x = self.na(s, n, a);
                let Some((p, r)) = x.inflight else { return None };
                if !s.nodes[n as usize].up || s.counts[ADOPTS] >= c.max[ADOPTS] { return None }
                if sent { // F4: an older part is dropped; the slot held a newer part, already sent, which may still land
                    if c.adopt == AdoptRule::F4Default { return None }
                    flag(W_F4);
                } else { // the part in the slot was not sent yet: it is dropped and never lands
                    let w = W::Append(n, a, x.epoch, p, r);
                    if !s.wire.contains(&w) { return None }
                    t.wire.remove(&w);
                }
                t.counts[ADOPTS] += 1;
                t.nodes[n as usize].a[a.i()].inflight = None;
            }
            Action::Reload(n, a) => { // Unload (4.2), then Load, which reads the store with no epoch check
                // Unload's Serving, less G-LEASE: the lease may have run out between Unload and Load
                let x = self.na(s, n, a);
                if !self.holder(s, n, a) || x.inflight.is_some() || x.pend.is_some() || s.counts[RELOADS] >= c.max[RELOADS] { return None }
                let f = self.view(s, n, a);
                if f.out.is_some_and(|o| o.1) || f.hold.iter().any(|h| matches!(h, Hold::Claimed(_))) { return None } // idle
                let log = &s.st[a.i()].log;
                if x.len as usize == log.len() { return None } // a Load that changes nothing is a stutter
                if log.iter().any(|r| r.epoch > x.epoch) { flag(W_RELOAD) }
                t.counts[RELOADS] += 1;
                self.load(&mut t, n, a);
            }
            Action::Tick => {
                if c.window.is_none() || s.now >= c.max_time { return None }
                t.now += 1;
            }
            Action::Skew(n, o) => {
                if c.window.is_none() || s.nodes[n as usize].off == o || s.counts[SKEWS] >= c.max[SKEWS] { return None }
                t.counts[SKEWS] += 1;
                t.nodes[n as usize].off = o;
            }
            Action::Retry(i) => { // repeats are unbounded (2.1): after an answer the client may send again
                let iu = i as usize;
                if !self.live() || c.rounds < 2 || !self.keyed() || s.again[iu].is_some() || s.pending & (1 << i) != 0 || s.now > c.max_time { return None }
                let (a, k, op) = c.work[iu];
                if s.answers.iter().any(|x| matches!(*x, Ans::Receipt(b, k2, o, _) if (b, k2, o) == (a, k, op))) { return None }
                t.pending |= 1 << i; // a new round of retries until answered, judged on its own by L-2 and L-8
                t.excused &= !(1 << i);
                t.again[iu] = Some(s.st[Reg.i()].log.len() as u8);
            }
        }
        Some(t)
    }

    /// Reductions, each argued in README.md: a part whose position is filled, or (with no
    /// recoverTail) whose epoch is passed, can never land or be staged again; a ClaimAns whose
    /// attempt's epoch no node holds can never meet its pend; a ClaimReq already decided in the
    /// holder actor's log, for such an attempt, only brings such a ClaimAns; a Check or CheckAns for
    /// a claim the holder actor's log has settled, and a GiveUp's Msg or MsgReply once its sender's
    /// log has its outcome, can lead only to a refused append by a node whose epoch has passed; a
    /// Follower's or a down node's unread fields are cleared.
    pub fn normalize(&self, t: &mut St) {
        let sealed = self.c.design == LogDesign::PerNodeLogSealed;
        // an attempt ck can still meet a ClaimAns: some node of its epoch has it in pend, or is still at
        // its position, where Request makes the same ck again
        let live = |t: &St, ck: Ck| t.nodes.iter().any(|x| {
            let y = x.a[ck.a.i()];
            x.up && y.role != Role::Follower && y.epoch == ck.e && (y.pend.is_some_and(|p| p.0 == ck) || y.len == ck.p)
        });
        let holds = |t: &St, h: Actor, k: Key| t.st[h.i()].log.iter().any(|r| r.key == k);
        let held: Vec<(Slot, Hold)> = self.slots().iter().map(|&sl| (sl, self.fold(sl.holder(), &t.st[sl.holder().i()].log).hold[sl.idx()])).collect();
        // settled: the claim's own slot, in its holder actor's log, no longer holds it as claimed
        let settled = |t: &St, ck: Ck| held.iter().any(|&(sl, h)| h != Hold::Claimed(ck)
            && t.st[sl.holder().i()].log.iter().any(|r| r.op == Op::Claim(ck, sl)));
        let ended = |t: &St, m: Mid| holds(t, m.from, Key::Outcome(m));
        let needs = self.c.takeover == Takeover::WhenNextNeeded; // a Msg, ClaimReq or Check makes Acquire fair
        let keep: Vec<bool> = t.wire.iter().map(|w| match *w {
            W::Append(_, a, e, p, _) => p as usize == t.st[a.i()].log.len() && !(sealed && e < t.st[a.i()].epoch),
            W::ClaimAns(_, Res::Taken(_, false)) => false, // an older attempt's taken answer: no GotClaim takes it (R-21)
            W::ClaimAns(ck, _) => live(t, ck),
            W::ClaimReq(ck, sl, _) => needs || live(t, ck) || !holds(t, sl.holder(), Key::Claim(ck)),
            W::Check(ck) => needs || !settled(t, ck),
            W::CheckAns(ck, _) => !settled(t, ck),
            W::Msg(m) => needs || !ended(t, m),
            W::MsgReply(m) => !ended(t, m),
        }).collect();
        let mut k = keep.iter();
        t.wire.0.retain(|_| *k.next().unwrap());
        for x in t.nodes.iter_mut() {
            if !x.up { x.off = 0 }
            for y in x.a.iter_mut() { if y.role == Role::Follower { *y = Na::default() } }
        }
    }

    pub fn offsets(&self) -> Vec<i8> { if self.c.window.is_some() { (-self.c.skew..=self.c.skew).collect() } else { vec![0] } }

    pub fn init(&self) -> Vec<St> {
        let c = &self.c;
        let blank = St {
            st: vec![Ast::default(); 4],
            nodes: vec![NodeSt { up: true, leased: true, off: 0, a: [Na::default(); 4] }; c.nodes as usize],
            wire: Set::default(),
            now: 0,
            answers: Set::default(),
            pending: if self.live() { ((1u16 << c.work.len()) - 1) as u8 } else { 0 },
            excused: 0,
            again: [None; 3],
            sends: [0; 6],
            counts: [0; 7],
            bad: 0,
            lost_reply: false,
        };
        // Every assignment of actors to holders at epoch 1 (Raft: one leader for all of them).
        let mut starts = vec![blank.clone()];
        if c.held {
            starts = vec![];
            let na = c.actors.len() as u32;
            let combos = if c.design == LogDesign::Raft { c.nodes as u32 } else { (c.nodes as u32).pow(na) };
            for code in 0..combos {
                let mut s = blank.clone();
                for (j, &a) in c.actors.iter().enumerate() {
                    let n = if c.design == LogDesign::Raft { code } else { (code / (c.nodes as u32).pow(j as u32)) % c.nodes as u32 } as Node;
                    let x = &mut s.st[a.i()];
                    x.epoch = 1;
                    x.owner = Some(n);
                    if c.open && matches!(a, G | B) {
                        x.log.push(Rec { epoch: 1, key: Key::K(255), op: Op::Client(ReqOp::Create(false), None), at: 0, leased: true });
                    }
                    s.nodes[n as usize].a[a.i()] = Na { role: Role::Holder, epoch: 1, len: x.log.len() as u8, ..Na::default() };
                }
                starts.push(s);
            }
        }
        let mut out = vec![];
        for s in starts {
            let mut offs: Vec<Vec<i8>> = vec![vec![]];
            for _ in 0..c.nodes {
                offs = offs.into_iter().flat_map(|v| self.offsets().into_iter().map(move |o| { let mut w = v.clone(); w.push(o); w })).collect();
            }
            for o in offs {
                let mut t = s.clone();
                for (n, &off) in o.iter().enumerate() { t.nodes[n].off = off }
                out.push(t);
            }
        }
        out
    }

    pub fn actions(&self, s: &St, out: &mut Vec<Action>) {
        let c = &self.c;
        for n in 0..c.nodes {
            for i in 0..c.work.len() as u8 { out.push(Action::Request(n, i)) }
            for &a in &c.actors {
                out.extend([Action::Sync(n, a), Action::Acquire(n, a), Action::Recover(n, a, None), Action::ClaimResend(n, a), Action::Deliver(n, a),
                    Action::Adopt(n, a, false), Action::Adopt(n, a, true), Action::Reload(n, a)]);
                if c.design != LogDesign::PerNodeLogSealed {
                    for &w in s.wire.iter() {
                        if matches!(w, W::Append(_, a2, ..) if a2 == a) { out.push(Action::Recover(n, a, Some(w))) }
                    }
                }
            }
            out.push(Action::AcquireAll(n));
            for sl in self.slots() { out.push(Action::AskCheck(n, sl)) }
            out.extend([Action::Crash(n), Action::Lapse(n), Action::Renew(n)]);
            for o in self.offsets() { out.extend([Action::Restart(n, o), Action::Skew(n, o)]) }
            for &w in s.wire.iter() {
                match w {
                    W::ClaimReq(..) => out.push(Action::GrantClaim(n, w)),
                    W::ClaimAns(..) => out.push(Action::GotClaim(n, w)),
                    W::Check(_) => out.push(Action::AnswerCheck(n, w)),
                    W::CheckAns(..) => for sl in self.slots() { out.push(Action::SettleClaim(n, sl, w)) },
                    W::Msg(_) => out.push(Action::Receive(n, w)),
                    W::MsgReply(_) => out.push(Action::ReceiveReply(n, w)),
                    W::Append(..) => {}
                }
            }
        }
        for &w in s.wire.iter() {
            if matches!(w, W::Append(..)) { out.extend([Action::StoreReceive(w, true), Action::StoreReceive(w, false)]) }
            out.push(Action::Drop(w));
        }
        out.push(Action::Tick);
        if c.rounds > 1 { for i in 0..c.work.len() as u8 { out.push(Action::Retry(i)) } }
    }

    pub fn next(&self, s: &St, a: Action) -> Option<St> {
        let mut t = self.step(s, a)?;
        self.normalize(&mut t);
        (t != *s).then_some(t)
    }

    /// No step is enabled but, perhaps, a client's second round (Retry): the client need not send again,
    /// so such a state ends a run too, and the first round is judged there.
    pub fn terminal(&self, s: &St) -> bool {
        let mut acts = Vec::new();
        self.actions(s, &mut acts);
        acts.into_iter().all(|a| matches!(a, Action::Retry(_)) || self.next(s, a).is_none())
    }
}

/// Symmetry over nodes: nodes are renamed in an order read off their own state.
pub fn representative(s: &St) -> St {
    let n = s.nodes.len();
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by_key(|&i| (s.nodes[i].up, s.nodes[i].leased, s.nodes[i].off, s.nodes[i].a.map(|x| (x.role, x.epoch, x.len, x.inflight.map(|y| (y.0, y.1.epoch, y.1.key, y.1.op)), x.pend))));
    let mut nm = vec![0u8; n];
    for (new, &old) in order.iter().enumerate() { nm[old] = new as u8 }
    let mut t = s.clone();
    for (i, x) in s.nodes.iter().enumerate() { t.nodes[nm[i] as usize] = x.clone() }
    for x in t.st.iter_mut() { x.owner = x.owner.map(|o| nm[o as usize]) }
    let mut w: Vec<W> = s.wire.iter().map(|&w| match w { W::Append(m, a, e, p, r) => W::Append(nm[m as usize], a, e, p, r), w => w }).collect();
    w.sort();
    t.wire = Set(w);
    t
}

impl stateright::Model for CM {
    type State = St;
    type Action = Action;
    fn init_states(&self) -> Vec<St> { self.init() }
    fn actions(&self, s: &St, out: &mut Vec<Action>) { CM::actions(self, s, out) }
    fn next_state(&self, s: &St, a: Action) -> Option<St> { self.next(s, a) }
    fn properties(&self) -> Vec<stateright::Property<Self>> { crate::props::stateright_props(self) }
}
