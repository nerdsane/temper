//! Messages between actors: kernel protocol 4.3 (kernel-protocol.md, 30 October 2026).
//!
//! Deliver, Receive, ReceiveReply and EndUnknown are modelled as 4.3 states them, each named
//! check (G-CONFIRMED, G-ORDER, G-MDEDUP, G-STALE, G-SCHEMA, G-CP) on one marked line. The
//! rest of the kernel is reduced to what those steps read and what can change it: the
//! senders' and receivers' logs, holders and takeovers with Recover and recoverTail, the
//! control actor's version, snapshots and compaction, and the faults. README.md lists every
//! reduction (R1 to R17) with the guarantee it rests on.

use std::hash::{Hash, Hasher};

pub type Node = u8;
pub type T = i16; // true time, clocks and record times

macro_rules! req {
    ($c:expr) => {
        if !($c) {
            return None;
        }
    };
}

// ------------------------------------------------------------ named choices (2.2)

macro_rules! choice {
    ($(#[$doc:meta])* $ty:ident, $name:literal, $v2:ident, $other:ident) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
        pub enum $ty { #[default] $v2, $other }
        impl $ty {
            pub const NAME: &'static str = $name;
            pub fn parse(v: &str) -> Option<Self> {
                match v { stringify!($v2) => Some($ty::$v2), stringify!($other) => Some($ty::$other), _ => None }
            }
            pub fn v2(self) -> bool { self == $ty::$v2 }
        }
    };
}

choice!(
    /// MSG_SEND: KernelRedeliversFromCommit | AtMostOnce (DIFF-12)
    MsgSend, "MSG_SEND", KernelRedeliversFromCommit, AtMostOnce
);
choice!(
    /// MSG_ORDER: SenderLogOrder | Unordered (DIFF-13)
    MsgOrder, "MSG_ORDER", SenderLogOrder, Unordered
);
choice!(
    /// DEDUP_MEMORY: WindowWithResendBound | KeptForever (DIFF-14)
    DedupMemory, "DEDUP_MEMORY", WindowWithResendBound, KeptForever
);
choice!(
    /// REJECTION: AlwaysJournaled | DroppedIfUndeclared (DIFF-15)
    Rejection, "REJECTION", AlwaysJournaled, DroppedIfUndeclared
);
choice!(
    /// MSG_REFUSAL: RefusalCommitted | AppliedIdsOnly (needs a new row in the differences list)
    MsgRefusal, "MSG_REFUSAL", RefusalCommitted, AppliedIdsOnly
);
choice!(
    /// CHANGE_TAKES_EFFECT: BarrierBeforeAnswer | WithinPollPeriod (DIFF-25)
    ChangeTakesEffect, "CHANGE_TAKES_EFFECT", BarrierBeforeAnswer, WithinPollPeriod
);
choice!(
    /// TAKEOVER: WhenOwnerLost | WhenNextNeeded (DIFF-28)
    Takeover, "TAKEOVER", WhenOwnerLost, WhenNextNeeded
);

/// LOG_DESIGN: PerNodeLogSealed | ZoneFollowers | Raft
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum LogDesign { #[default] PerNodeLogSealed, ZoneFollowers, Raft }

/// The reading F5 of the safety-core proof, not a choice of 2.2: what the dedup index keeps
/// of a message decision. KindInIndex, the recommended default, records applied or refused;
/// ProtocolText is 4.3 as written, where the reply reads the decision's record.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum F5 { #[default] KindInIndex, ProtocolText }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Choices {
    pub msg_send: MsgSend,
    pub msg_order: MsgOrder,
    pub dedup_memory: DedupMemory,
    pub rejection: Rejection,
    pub msg_refusal: MsgRefusal,
    pub cte: ChangeTakesEffect,
    pub takeover: Takeover,
    pub design: LogDesign,
    pub f5: F5,
}

// ------------------------------------------------------------ the app (3.1) and records (3.2)

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Actor { B, G, O }

/// One client operation of the workload, one per client key k (its index).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Work {
    SendC,   // Send(C, Arm(C, 1)) on b: a message to g, rejection path Bounced
    SendO,   // Send(O, Ping) on b: a message to the other app's o, no rejection path
    SendB,   // Send(B, Arm(B, 1)) on b: an intent from b to b itself, no rejection path
    Spawn,   // Spawn(1) on P: creates C, at g
    CreateB, // Create(B), at b
}

impl Work {
    pub fn actor(self) -> Actor {
        if self == Work::Spawn { Actor::G } else { Actor::B }
    }
    /// The receiver of the message a Send stores.
    pub fn to(self) -> Option<Actor> {
        match self { Work::SendC => Some(Actor::G), Work::SendO => Some(Actor::O), Work::SendB => Some(Actor::B), _ => None }
    }
}

/// A message stored in b's Send commit: its id (the digest of the commit's key and step, here
/// the index of that key) and the commit's cp and at. Its receiver, operation and declared
/// rejection path follow from the Send (Work::to; Bounced for SendC only).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Msg { pub id: u8, pub cp: u8, pub at: T }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Res { Applied, Refused, Unknown, Ended }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Key {
    K(u8),       // a client key
    Decide(u8),  // digest(m)
    Outcome(u8), // digest(m, outcome)
    Fire(u8),    // fk(b, j)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Op {
    Client(u8), // the workload operation of key k
    Apply(Msg),
    Reject(Msg),
    Outcome(u8, Res),
    Fire(u8, bool), // MSG_SEND = AtMostOnce: the resend arming at position j, applied or refused
}

/// A record (3.2) without its epoch and by fields (R4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Rec { pub key: Key, pub op: Op, pub at: T, pub cp: u8 }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Rs { #[default] Absent, Open }

/// fold(L) (3.2), the parts this mechanism reads.
#[derive(Clone, Debug, Default)]
pub struct Folded {
    pub c: Rs,                                 // record C at g
    pub b: Rs,                                 // record B at b
    pub bounced: bool,                         // B's field
    pub out: Vec<(Msg, u8, Option<Res>)>,      // message, position of its commit, outcome (None: pending)
    pub seen: Vec<(Key, u8, T, Option<bool>)>, // dedup index: position, at, and for a decision applied or refused (F5)
    pub cp: u8,
    pub applied: Vec<(u8, T)>,  // MSG_SEND = AtMostOnce: the receiver app's applied message ids
    pub live: Vec<(u8, T, u8)>, // MSG_SEND = AtMostOnce: resend armings (position, due, message id)
}

impl Folded {
    pub fn out(&self, id: u8) -> Option<&(Msg, u8, Option<Res>)> {
        self.out.iter().find(|o| o.0.id == id)
    }
    pub fn pending(&self, id: u8) -> Option<(Msg, u8)> {
        self.out(id).filter(|o| o.2.is_none()).map(|o| (o.0, o.1))
    }
    pub fn seen(&self, k: Key) -> Option<&(Key, u8, T, Option<bool>)> {
        self.seen.iter().find(|e| e.0 == k)
    }
}

// ------------------------------------------------------------ state (3.3 to 3.8)

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Role { Follower, Recovering, Holder }

/// One node's state for one actor. A view is (j0, len): the snapshot position it loaded and
/// its length; its records are store.log[a][j0..len) (R3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Act { pub role: Role, pub epoch: u8, pub j0: u8, pub len: u8, pub inflight: Option<(u8, Rec)> }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Nd { pub up: bool, pub off: T, pub adopted: u8, pub polled: T, pub acts: [Act; 3] }

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct Sto {
    pub log: Vec<Rec>,
    pub epoch: u8,
    pub owner: Option<Node>,
    pub snap: u8, // store.snapPos; store.snapState is fold(log[0..snap)) (R3)
    pub base: u8,
    pub put: Vec<T>, // ghost putAt, kept only under CHANGE_TAKES_EFFECT = WithinPollPeriod
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum W {
    Append(Node, Actor, u8, u8, Rec), // Append(n, [(a, e, p, r)]): one part per append (R10)
    Msg(Msg),
    Reply(Msg, Res),
}

/// R13's in-flight part that can never be confirmed: Sync only drops it.
pub const DEAD: (u8, Rec) = (u8::MAX, Rec { key: Key::K(0), op: Op::Client(0), at: 0, cp: 0 });

/// Ghost state only witnesses read. It is left out of state identity (unless WITNESS=exact),
/// so it can only make a witness look unreached, never reached when it was not.
#[derive(Clone, Debug, Default)]
pub struct Wit {
    pub ev: u16,
    pub lost: u8,         // per message: a reply of its decision was lost
    pub delivered: u8,    // per message: Deliver has sent it
    pub granted: [u8; 3], // grantedAt of each actor's current epoch
    pub raw: [u8; 3],     // each actor's epoch before R12's relabelling
}
pub const EV_MDEDUP: u16 = 1; // a copy of a decided message answered from the index
pub const EV_SNAP: u16 = 2; // ... by a holder whose view's snapshot is past the decision
pub const EV_TAKEN: u16 = 4; // ... by a holder under a later epoch than the decision's
pub const EV_RESEND: u16 = 8; // a message sent a second time
pub const EV_DEPLOY: u16 = 16; // a DeployOther while a Ping was committed and not decided
pub const EV_TAIL: u16 = 32; // recoverTail staged a found part
pub const EV_STALE_SEND: u16 = 64; // Deliver by a holder whose epoch was replaced

/// Ghost flags set by the step that broke a property over the wire, before R11 drops what
/// it added (MM::ghost); in state identity, and set only on a violation.
pub const BAD_REPLY: u8 = 1; // a MsgReply that names no first decision of its kind (S-2m)
pub const BAD_MSG: u8 = 2; // a Msg from no commit in b's log (M-4)

#[derive(Clone, Debug)]
pub struct St {
    pub now: T,
    pub ver: u8,    // fold(load(c)).ver: changes c has committed (CHANGES 1)
    pub creq: bool, // the Change was requested by MAX_TIME and its commit has not landed (R5)
    pub ver2: u8,   // the other app's version
    pub st: [Sto; 3],
    pub nodes: Vec<Nd>,
    pub wire: Vec<W>, // a set, kept sorted
    pub crashes: u8,
    pub steals: u8,
    pub drops: u8,
    pub skews: u8,
    pub deploys: u8,
    pub sends: [u8; 4], // ghost: kernel sends per message (MSG_SEND = AtMostOnce)
    pub change_at: T,   // ghost: true time of the change's confirm (WithinPollPeriod)
    pub bad: u8,        // ghost: BAD_REPLY, BAD_MSG
    pub w: Wit,
    pub exact: bool,  // WITNESS=exact: the witness ghost is part of state identity
    pub epochs: bool, // WITNESS=epochs (size e4): the real epoch counts are part of it
}

impl St {
    fn key(&self) -> impl Eq + Hash + '_ {
        let g = (self.crashes, self.steals, self.drops, self.skews, self.deploys, self.sends, self.change_at, self.creq, self.bad);
        let raw = if self.exact || self.epochs { self.w.raw } else { [0; 3] };
        // granted too: EV_TAKEN reads it, so with ev in identity it must be (or counts vary)
        let w = if self.exact { (self.w.ev, self.w.lost, self.w.delivered, self.w.granted) } else { (0, 0, 0, [0; 3]) };
        (self.now, self.ver, self.ver2, &self.st, &self.nodes, &self.wire, g, w, raw)
    }
    pub fn has(&self, w: &W) -> bool {
        self.wire.binary_search(w).is_ok()
    }
    pub fn put(&mut self, w: W) {
        if let Err(i) = self.wire.binary_search(&w) {
            self.wire.insert(i, w);
        }
    }
    pub fn clock(&self, n: Node) -> T {
        self.now + self.nodes[n as usize].off
    }
    pub fn act(&self, n: Node, a: Actor) -> &Act {
        &self.nodes[n as usize].acts[a as usize]
    }
    pub fn actm(&mut self, n: Node, a: Actor) -> &mut Act {
        &mut self.nodes[n as usize].acts[a as usize]
    }
    pub fn log(&self, a: Actor) -> &[Rec] {
        &self.st[a as usize].log
    }
    /// An epoch move: store.epoch + 1, and the ghost bookkeeping witnesses read.
    fn bump(&mut self, a: Actor, owner: Option<Node>) {
        let sa = &mut self.st[a as usize];
        sa.epoch += 1; // G-BUMP (and G-SEAL's moves)
        sa.owner = owner;
        self.w.raw[a as usize] += 1;
        self.w.granted[a as usize] = sa.log.len() as u8;
    }
}
impl PartialEq for St {
    fn eq(&self, o: &Self) -> bool {
        self.key() == o.key()
    }
}
impl Eq for St {}
impl Hash for St {
    fn hash<H: Hasher>(&self, h: &mut H) {
        self.key().hash(h)
    }
}

// ------------------------------------------------------------ constants (2.1)

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Check { Safety, Quiescence, Fair }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TickTo {
    Auto,     // MAX_TIME + max(1, MSG_BOUND) + 4 * SKEW, and on while a stored message waits on a clock
    Protocol, // the formula of 2.1, MAX_TIME + max(LEASE, MSG_BOUND) + 4 * SKEW, LEASE taken as 1
}

#[derive(Clone, Debug)]
pub struct Cfg {
    pub size: String,
    pub nodes: u8,
    pub work: Vec<Work>, // client key k is work[k]
    pub change: bool,    // a Change on c (CHANGES 1)
    pub skew: T,
    pub window: Option<T>,
    pub bound: Option<T>, // MSG_BOUND
    pub poll: T,
    pub max_time: T,
    pub tick_to: TickTo,
    pub max_crashes: u8,
    pub max_steals: u8,
    pub max_drops: u8,
    pub max_skews: u8,
    pub max_deploys: u8,
    pub snapshots: bool,
    pub start_held: bool,
    pub retry: u8, // RETRY: 1, a client retries past MAX_TIME until its key commits (A-3); 2, at any time
    pub app_send: bool, // APP_SEND=app: the app's own rule for Send, v < 1 (3.2), in place of R6
    pub exact: bool,    // WITNESS=exact: witness ghost in state identity
    pub epochs: bool,   // WITNESS=epochs: the real epoch counts in state identity (W-E4)
    pub ch: Choices,
    pub check: Check,
}

impl Cfg {
    pub fn actors(&self) -> Vec<Actor> {
        let mut v = vec![Actor::B];
        if self.work.iter().any(|w| w.actor() == Actor::G || w.to() == Some(Actor::G)) {
            v.push(Actor::G);
        }
        if self.work.contains(&Work::SendO) {
            v.push(Actor::O);
        }
        v
    }
    pub fn msgs(&self) -> Vec<u8> {
        (0..self.work.len() as u8).filter(|&k| self.work[k as usize].to().is_some()).collect()
    }
    pub fn to(&self, id: u8) -> Actor {
        self.work[id as usize].to().expect("a message id names a Send")
    }
    pub fn bounced(&self, id: u8) -> bool {
        self.work[id as usize] == Work::SendC
    }
    /// Clocks and record times are read only by WINDOW, MSG_BOUND, AtMostOnce's resend
    /// armings and WithinPollPeriod's polls (R14).
    pub fn timed(&self) -> bool {
        self.window.is_some() || self.bound.is_some() || !self.ch.msg_send.v2() || !self.ch.cte.v2()
    }
    /// Some key can commit a second time after its window (R14). Requests come only while
    /// now <= MAX_TIME (2.1), so on a clock at most MAX_TIME + SKEW, and a record's at is at
    /// least -SKEW (3.7, 4.8): a client key expires before requests stop only if WINDOW <=
    /// MAX_TIME + 2 * SKEW. recoverTail stages a found client part only under Request's rule
    /// (4.9), and an outcome only for a pending message (3.2 valid), which a second commit of
    /// its Send needs. RETRY lets requests come later.
    pub fn rekey(&self) -> bool {
        self.retry > 0 || self.window.is_some_and(|w| w <= self.max_time + 2 * self.skew)
    }
}

// ------------------------------------------------------------ the model

pub struct MM {
    pub c: Cfg,
    pub actors: Vec<Actor>,
    pub receivers: Vec<Actor>, // the actors snapshots and compaction run on (R9)
    /// Run on each step's result before R11 drops dead wire entries, so that a property over
    /// the wire also sees what a step added and R11 removed at once (main sets props::wire_bad).
    pub ghost: fn(&MM, &St) -> u8,
}

impl MM {
    pub fn new(c: Cfg) -> Self {
        let actors = c.actors();
        let mut receivers = vec![];
        for a in c.msgs().into_iter().map(|id| c.to(id)) {
            if !receivers.contains(&a) {
                receivers.push(a);
            }
        }
        MM { c, actors, receivers, ghost: |_, _| 0 }
    }

    pub fn unexpired(&self, at: T, now: T) -> bool {
        self.c.window.is_none_or(|w| at + w > now)
    }

    pub fn fold(&self, l: &[Rec]) -> Folded {
        let mut f = Folded::default();
        let amo = !self.c.ch.msg_send.v2();
        for (i, r) in l.iter().enumerate() {
            let i = i as u8;
            let kind = match r.op { Op::Apply(_) => Some(true), Op::Reject(_) => Some(false), _ => None };
            match f.seen.iter().position(|e| e.0 == r.key) {
                None => f.seen.push((r.key, i, r.at, kind)),
                Some(j) if !self.unexpired(f.seen[j].2, r.at) => f.seen[j] = (r.key, i, r.at, kind),
                _ => {}
            }
            f.cp = r.cp;
            match r.op {
                Op::Client(k) => match self.c.work[k as usize] {
                    Work::Spawn => f.c = Rs::Open,
                    Work::CreateB => f.b = Rs::Open,
                    _ => {
                        f.out.retain(|o| o.0.id != k);
                        f.out.push((Msg { id: k, cp: r.cp, at: r.at }, i, None));
                        if amo {
                            f.live.push((i, r.at + 1, k));
                        }
                    }
                },
                // the operation itself (an Arm at g or b, a Ping at o) changes nothing read here (R16)
                Op::Apply(m) if amo => {
                    f.applied.retain(|x| x.0 != m.id);
                    f.applied.push((m.id, r.at));
                }
                Op::Apply(_) | Op::Reject(_) => {}
                Op::Outcome(id, res) => {
                    if let Some(o) = f.out.iter_mut().find(|o| o.0.id == id) {
                        o.2 = Some(res);
                    }
                    if res == Res::Refused && self.c.bounced(id) {
                        f.bounced = true; // the declared rejection path, in the Outcome record
                    }
                }
                Op::Fire(j, ok) => {
                    let id = f.live.iter().find(|x| x.0 == j).map(|x| x.2);
                    f.live.retain(|x| x.0 != j);
                    if let (true, Some(id)) = (ok, id) {
                        f.live.push((i, r.at + 1, id)); // the resend arms again at its own at + 1
                    }
                }
            }
        }
        f
    }

    pub fn view(&self, s: &St, n: Node, a: Actor) -> Folded {
        self.fold(&s.log(a)[..s.act(n, a).len as usize])
    }

    /// The app's rule (3.2) for a client operation under version v.
    fn allowed_client(&self, f: &Folded, k: u8, v: u8) -> bool {
        match self.c.work[k as usize] {
            Work::Spawn => f.c == Rs::Absent,
            Work::CreateB => f.b == Rs::Absent,
            _ => !self.c.app_send || v < 1, // a Send under any version (R6), or the app's v < 1
        }
    }

    fn allowed_msg(&self, f: &Folded, m: &Msg) -> bool {
        match self.c.to(m.id) {
            Actor::G => f.c == Rs::Open, // Arm(C, 1)
            Actor::B => f.b == Rs::Open, // Arm(B, 1)
            Actor::O => true,            // Ping
        }
    }

    /// Receive's decision for m at a on state f: None if G-SCHEMA refuses it, else whether
    /// the receiver's rule allows it.
    fn decide(&self, s: &St, a: Actor, f: &Folded, m: &Msg) -> Option<bool> {
        if a == Actor::O && s.ver2 > 0 {
            return None; // G-SCHEMA: checked at delivery (accepts(w, Ping) only for w = 0)
        }
        Some(self.allowed_msg(f, m))
    }

    /// valid(S, r) (3.2), for the records this model makes.
    pub fn valid(&self, f: &Folded, r: &Rec) -> bool {
        if self.c.ch.cte.v2() && r.cp < f.cp {
            return false; // G-CP: never back
        }
        let keyed = match r.op { Op::Fire(..) => false, Op::Apply(_) | Op::Reject(_) => self.c.ch.msg_send.v2(), _ => true };
        if keyed && f.seen(r.key).is_some_and(|e| self.unexpired(e.2, r.at)) {
            return false; // G-DEDUP and G-MDEDUP
        }
        match r.op {
            Op::Client(k) => self.allowed_client(f, k, r.cp),
            Op::Apply(m) => self.allowed_msg(f, &m),
            Op::Reject(_) => true,
            Op::Outcome(id, _) => f.pending(id).is_some(),
            Op::Fire(j, _) => f.live.iter().any(|x| x.0 == j), // G-LIVE
        }
    }

    /// A record's at, kept only where a step reads it (R14): a Send's (m.at), a decision's
    /// (its dedup entry's window), a resend fire's (its next due time), and every record's
    /// when some key can commit again after its window (Cfg::rekey).
    fn time(&self, clock: T, op: &Op) -> T {
        let read = match op {
            Op::Client(k) => self.c.rekey() || self.c.work[*k as usize].to().is_some(),
            Op::Apply(_) | Op::Reject(_) | Op::Fire(..) => true,
            Op::Outcome(..) => self.c.rekey(),
        };
        if self.c.timed() && read { clock } else { 0 }
    }

    pub fn holder(&self, s: &St, n: Node, a: Actor) -> bool {
        s.nodes[n as usize].up && s.act(n, a).role == Role::Holder
    }

    /// Serving (4); G-LEASE is always true here (R1), and a Holder is loaded (Reload, R8).
    pub fn serving(&self, s: &St, n: Node, a: Actor) -> bool {
        self.holder(s, n, a)
            && s.act(n, a).inflight.is_none()
            && (a == Actor::O || !self.c.ch.cte.v2() || s.nodes[n as usize].adopted >= self.view(s, n, a).cp) // G-CP
    }

    /// stage(n, a, r) (4): build one part and send it as its own append (R10).
    fn stage(&self, t: &mut St, n: Node, a: Actor, key: Key, op: Op) -> bool {
        let x = *t.act(n, a);
        let sa = &t.st[a as usize];
        if x.inflight.is_some() {
            return false;
        }
        if x.epoch != sa.epoch && (self.c.ch.design == LogDesign::PerNodeLogSealed || x.len as usize != sa.log.len()) {
            return false; // R15: a part that can never land nor be found only blocks its node
        }
        let f = self.view(t, n, a);
        let adopted = t.nodes[n as usize].adopted;
        if a != Actor::O && self.c.ch.cte.v2() && adopted < f.cp {
            return false; // G-CP
        }
        let cp = if a == Actor::O { t.ver2 } else { adopted };
        let r = Rec { key, op, at: self.time(t.clock(n), &op), cp };
        if !self.valid(&f, &r) {
            return false;
        }
        t.put(W::Append(n, a, x.epoch, x.len, r));
        t.actm(n, a).inflight = Some((x.len, r));
        true
    }

    /// confirmed(n, a, p, r) (4.1), for the records this model makes.
    fn confirmed(&self, t: &mut St, p: u8, a: Actor, r: &Rec) {
        let amo = !self.c.ch.msg_send.v2();
        match r.op {
            Op::Apply(m) => t.put(W::Reply(m, Res::Applied)),
            Op::Reject(m) => t.put(W::Reply(m, Res::Refused)),
            Op::Client(k) if amo && self.c.work[k as usize].to().is_some() => {
                t.put(W::Msg(Msg { id: k, cp: r.cp, at: r.at })); // the kernel sends it once
                t.sends[k as usize] += 1;
            }
            Op::Fire(j, true) if amo => {
                let f = self.fold(&t.log(a)[..p as usize]);
                if let Some(&(_, _, id)) = f.live.iter().find(|x| x.0 == j)
                    && let Some(o) = f.out(id)
                {
                    t.put(W::Msg(o.0)); // the app's resend
                    t.w.ev |= EV_RESEND;
                }
            }
            _ => {}
        }
    }

    pub fn is_steal(&self, s: &St, a: Actor) -> bool {
        let sa = &s.st[a as usize];
        sa.owner.is_some_and(|o| {
            let x = s.act(o, a);
            s.nodes[o as usize].up && x.role != Role::Follower && x.epoch == sa.epoch
        })
    }

    /// The last true time Tick may reach (2.1; TICK_TO). Auto also runs on while a message
    /// pending in b's stored log waits for EndUnknown's clock, or for an older outcome entry
    /// under its id to leave the window (a second Send with one id, F-M4).
    pub fn tick_to(&self, s: &St) -> T {
        let c = &self.c;
        let floor = c.max_time + c.bound.unwrap_or(0).max(1) + 4 * c.skew + if c.ch.msg_send.v2() { 0 } else { 2 };
        match (c.tick_to, c.bound) {
            (TickTo::Auto, Some(b)) => {
                let f = self.fold(s.log(Actor::B));
                let old = |id: u8| match (f.seen(Key::Outcome(id)), c.window) {
                    (Some(e), Some(w)) => e.2 + w + c.skew,
                    _ => floor,
                };
                f.out.iter().filter(|o| o.2.is_none()).map(|o| (o.0.at + b + 3 * c.skew).max(old(o.0.id))).fold(floor, T::max)
            }
            _ => floor,
        }
    }

    /// Some step can still read a clock after MAX_TIME (R14): a message pending in b's stored
    /// log, a copy on the wire, a live resend arming, a retried request, or (under
    /// ZoneFollowers and Raft) a part on the wire that recoverTail may stage with its clock.
    fn needs_time(&self, s: &St) -> bool {
        let f = self.fold(s.log(Actor::B));
        let tail = self.c.ch.design != LogDesign::PerNodeLogSealed;
        self.c.retry > 0
            || f.out.iter().any(|o| o.2.is_none())
            || !f.live.is_empty()
            || s.wire.iter().any(|w| matches!(w, W::Msg(_)) || (tail && matches!(w, W::Append(..))))
    }

    /// Canonical form (R11 to R14): drops or merges what no step reads.
    fn normalize(&self, t: &mut St) {
        let c = &self.c;
        let sealed = c.ch.design == LogDesign::PerNodeLogSealed;
        let st = t.st.clone();
        let ended: Vec<u8> = self.fold(&st[0].log).out.iter().filter(|o| o.2.is_some()).map(|o| o.0.id).collect();
        let now = t.now;
        t.wire.retain(|w| match *w {
            // R11: a part no step can use: its position is filled, or it is fenced and nothing finds it
            W::Append(_, a, e, p, _) => p as usize >= st[a as usize].log.len() && !(sealed && e < st[a as usize].epoch),
            // R11: no clock can come back under the bound, so neither Receive nor Deliver reads it
            W::Msg(m) => c.bound.is_none_or(|b| now - c.skew < m.at + b),
            // R11: its message ended in the store, so no ReceiveReply can stage from it
            W::Reply(m, _) => c.retry > 0 || !ended.contains(&m.id),
        });
        // R12: epochs meet only in = and <, and only the current one can land, so each
        // actor's epochs are kept as stale (1) or current (2).
        for a in 0..3 {
            let (cur, len) = (t.st[a].epoch, t.st[a].log.len());
            if cur == 0 {
                continue;
            }
            let rl = |e: u8| if e == cur { 2 } else { 1 };
            t.st[a].epoch = 2;
            for x in t.nodes.iter_mut().map(|nd| &mut nd.acts[a]).filter(|x| x.role != Role::Follower) {
                x.epoch = rl(x.epoch);
                // R13: a stale holder's part that had not landed when its epoch moved never
                // will, and no record of a later epoch is it, so Sync can only drop it.
                if x.epoch == 1 && x.inflight.is_some_and(|(p, _)| p as usize >= len) {
                    x.inflight = Some(DEAD);
                }
            }
            for w in t.wire.iter_mut() {
                if let W::Append(_, b, e, _, _) = w
                    && *b as usize == a
                {
                    *e = rl(*e);
                }
            }
        }
        t.wire.sort();
        t.wire.dedup();
        let untimed = !c.timed();
        for nd in t.nodes.iter_mut() {
            if !nd.up || untimed {
                (nd.off, nd.polled) = (0, 0); // R14
            }
            for x in nd.acts.iter_mut().filter(|x| x.role == Role::Follower) {
                *x = Act { role: Role::Follower, epoch: 0, j0: 0, len: 0, inflight: None }; // R2
            }
        }
    }

    fn fault_ok(&self, s: &St) -> bool {
        s.now <= self.c.max_time
    }
}

// ------------------------------------------------------------ 4. steps

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    Request(Node, u8),
    ChangeReq,
    Change,
    Adopt(Node),
    Poll(Node),
    Store(W, bool), // StoreReceive; bool: the reply is delivered
    Sync(Node, Actor),
    Acquire(Node, Actor),
    AcquireAll(Node),
    Recover(Node, Actor, Option<W>), // the part recoverTail stages, or none
    Reload(Node, Actor),             // Unload then Load (4.2), as one step (R8)
    Deliver(Node, u8),
    Receive(Node, Actor, Msg),
    ReceiveReply(Node, Msg, Res),
    EndUnknown(Node, u8),
    StartFire(Node, u8),
    Snapshot(Node, Actor, u8),
    Compact(Actor),
    Tick,
    Crash(Node),
    Restart(Node, T),
    Drop(W),
    Skew(Node, T),
    DeployOther,
}

impl MM {
    pub fn step(&self, s: &St, a: Action) -> Option<St> {
        use Action::*;
        let c = &self.c;
        let mut t = s.clone();
        let quiet = c.check != Check::Safety && s.now > c.max_time;
        match a {
            // ------------------------------------------ 4.1 the log of each actor
            Request(n, k) => {
                let a = c.work[k as usize].actor();
                let late = c.retry == 2 || (c.retry == 1 && !s.log(a).iter().any(|r| r.key == Key::K(k)));
                req!((late || self.fault_ok(s)) && self.serving(s, n, a)); // only while now <= MAX_TIME (2.1), or RETRY
                let f = self.view(s, n, a);
                req!(!f.seen(Key::K(k)).is_some_and(|e| self.unexpired(e.2, s.clock(n)))); // a repeat: answered, nothing staged
                req!(self.allowed_client(&f, k, s.nodes[n as usize].adopted)); // a conflict or a refusal: answered
                req!(self.stage(&mut t, n, a, Key::K(k), Op::Client(k)));
            }
            Store(w, delivered) => {
                let W::Append(n, a, e, p, r) = w else { return None };
                let sa = &s.st[a as usize];
                req!(s.has(&w) && e == sa.epoch && p as usize == sa.log.len()); // G-EPOCH and G-POS
                let x = *s.act(n, a);
                let reads = s.nodes[n as usize].up && x.role != Role::Follower && x.epoch == e && x.inflight == Some((p, r));
                req!(delivered || (s.drops < c.max_drops && self.fault_ok(s) && reads)); // R15: a lost reply nobody reads is not taken
                t.st[a as usize].log.push(r);
                if c.ch.cte == ChangeTakesEffect::WithinPollPeriod {
                    t.st[a as usize].put.push(s.now);
                }
                if !delivered {
                    t.drops += 1;
                    if let Op::Apply(m) | Op::Reject(m) = r.op {
                        t.w.lost |= 1 << m.id;
                    }
                } else if reads {
                    (t.actm(n, a).len, t.actm(n, a).inflight) = (p + 1, None);
                    self.confirmed(&mut t, p, a, &r);
                }
            }
            Sync(n, a) => {
                let x = *s.act(n, a);
                req!(s.nodes[n as usize].up && x.role != Role::Follower);
                let sa = &s.st[a as usize];
                (t.actm(n, a).j0, t.actm(n, a).len) = (sa.snap, sa.log.len() as u8); // G-LOAD
                if let Some((p, r)) = x.inflight {
                    if sa.log.len() > p as usize {
                        if sa.log[p as usize] == r {
                            self.confirmed(&mut t, p, a, &r); // G-ACK: it landed (W-BB: maybe below store.base)
                        }
                        t.actm(n, a).inflight = None;
                    } else if sa.epoch == x.epoch {
                        t.put(W::Append(n, a, x.epoch, p, r)); // G-SETTLE: send the same part again
                    }
                }
                if sa.epoch != x.epoch {
                    t.actm(n, a).role = Role::Follower;
                }
            }
            Acquire(n, a) => {
                let x = *s.act(n, a);
                let sa = &s.st[a as usize];
                req!(c.ch.design != LogDesign::Raft && s.nodes[n as usize].up && !(x.role != Role::Follower && x.epoch == sa.epoch));
                let steal = self.is_steal(s, a);
                req!(!steal || (s.steals < c.max_steals && self.fault_ok(s)));
                t.steals += steal as u8;
                t.bump(a, Some(n));
                *t.actm(n, a) = Act { role: Role::Recovering, epoch: t.st[a as usize].epoch, j0: 0, len: 0, inflight: None };
                if let (LogDesign::PerNodeLogSealed, Some(m)) = (c.ch.design, sa.owner) {
                    for &b in self.actors.iter().filter(|&&b| b != a && s.st[b as usize].owner == Some(m)) {
                        t.bump(b, None); // G-SEAL: m's stream is sealed (R7)
                    }
                }
            }
            AcquireAll(n) => {
                req!(c.ch.design == LogDesign::Raft && s.nodes[n as usize].up);
                req!(!self.actors.iter().all(|&a| s.act(n, a).role != Role::Follower && s.act(n, a).epoch == s.st[a as usize].epoch));
                let steal = self.actors.iter().any(|&a| self.is_steal(s, a));
                req!(!steal || (s.steals < c.max_steals && self.fault_ok(s)));
                t.steals += steal as u8;
                for &a in &self.actors {
                    t.bump(a, Some(n));
                    *t.actm(n, a) = Act { role: Role::Recovering, epoch: t.st[a as usize].epoch, j0: 0, len: 0, inflight: None };
                }
            }
            Recover(n, a, found) => {
                let x = *s.act(n, a);
                req!(s.nodes[n as usize].up && x.role == Role::Recovering && x.inflight.is_none());
                let sa = &s.st[a as usize];
                (t.actm(n, a).j0, t.actm(n, a).len) = (sa.snap, sa.log.len() as u8); // G-LOAD: from the store
                if sa.epoch != x.epoch {
                    req!(found.is_none());
                    t.actm(n, a).role = Role::Follower;
                } else {
                    req!(a == Actor::O || !c.ch.cte.v2() || s.nodes[n as usize].adopted >= s.ver); // G-ADOPT: Adopt first
                    match found {
                        None => t.actm(n, a).role = Role::Holder,
                        Some(w) => {
                            // recoverTail (4.9): a part stored on some copies, never confirmed
                            let W::Append(_, a2, e2, p, r) = w else { return None };
                            req!(c.ch.design != LogDesign::PerNodeLogSealed && a2 == a && s.has(&w) && p as usize == sa.log.len() && e2 < x.epoch);
                            let f = self.view(&t, n, a);
                            req!(self.remake(&t, n, a, &f, &r) && self.stage(&mut t, n, a, r.key, r.op));
                            t.w.ev |= EV_TAIL; // stays Recovering: the next run finds it settled
                        }
                    }
                }
            }
            Reload(n, a) => {
                // Unload's guard (Serving, no pending message) and Load's effect (4.2): the holder
                // stays Holder under its own epoch, also one a takeover replaced, since Load has no
                // epoch test. Off once faults stop in liveness checks, as Unload is (5.3).
                req!(!quiet && self.serving(s, n, a) && self.view(s, n, a).out.iter().all(|o| o.2.is_some()));
                let sa = &s.st[a as usize];
                (t.actm(n, a).j0, t.actm(n, a).len) = (sa.snap, sa.log.len() as u8); // G-LOAD
            }
            Tick => {
                if !c.timed() {
                    // R14: no step reads time but the fault bound: one Tick past MAX_TIME, in liveness checks
                    req!(c.check != Check::Safety && s.now <= c.max_time);
                    t.now = c.max_time + 1;
                    return self.next(t);
                }
                req!(s.now < self.tick_to(s));
                req!(s.now <= c.max_time || !c.ch.cte.v2() || self.needs_time(s)); // R14: no step reads a clock any more
                req!(
                    c.ch.cte.v2()
                        || (0..c.nodes).all(|n| !s.nodes[n as usize].up || s.clock(n) < s.nodes[n as usize].polled + c.poll)
                ); // WithinPollPeriod: every up node polls at least once every POLL on its own clock
                t.now += 1;
            }

            // ------------------------------------------ 4.3 messages between actors
            Deliver(n, id) => {
                req!(c.ch.msg_send.v2() && self.holder(s, n, Actor::B));
                let f = self.view(s, n, Actor::B);
                let (m, pos) = f.pending(id)?; // G-CONFIRMED: only from the confirmed view
                req!(!s.has(&W::Msg(m))); // a resend only after a loss
                req!(!c.ch.msg_order.v2() || !f.out.iter().any(|o| o.2.is_none() && c.to(o.0.id) == c.to(id) && o.1 < pos)); // G-ORDER
                req!(c.bound.is_none_or(|b| s.clock(n) < m.at + b)); // the resend bound
                t.put(W::Msg(m));
                if s.w.delivered & (1 << id) != 0 {
                    t.w.ev |= EV_RESEND;
                }
                if s.act(n, Actor::B).epoch != s.st[Actor::B as usize].epoch {
                    t.w.ev |= EV_STALE_SEND;
                }
                t.w.delivered |= 1 << id;
            }
            Receive(n, a, m) => {
                req!(c.to(m.id) == a && s.has(&W::Msg(m)) && self.serving(s, n, a));
                req!(a == Actor::O || !c.ch.cte.v2() || s.nodes[n as usize].adopted >= m.cp); // G-CP: at or after the sender's position
                req!(c.bound.is_none_or(|b| s.clock(n) < m.at + b)); // G-STALE: a copy past the bound is dropped
                let f = self.view(s, n, a);
                let x = *s.act(n, a);
                if c.ch.msg_send.v2() {
                    if let Some(&(_, pos, _, kind)) = f.seen(Key::Decide(m.id)).filter(|e| self.unexpired(e.2, s.clock(n))) {
                        // G-MDEDUP: the first decision again
                        let applied = match c.ch.f5 {
                            F5::KindInIndex => kind?,
                            F5::ProtocolText if pos < x.j0 => return None, // the record is not in the view
                            F5::ProtocolText => matches!(s.log(a)[pos as usize].op, Op::Apply(_)),
                        };
                        t.put(W::Reply(m, if applied { Res::Applied } else { Res::Refused }));
                        t.w.ev |= EV_MDEDUP | if pos < x.j0 { EV_SNAP } else { 0 };
                        if x.epoch == s.st[a as usize].epoch && pos < s.w.granted[a as usize] {
                            t.w.ev |= EV_TAKEN;
                        }
                        return self.next(t);
                    }
                } else if f.applied.iter().any(|&(id, at)| id == m.id && self.unexpired(at, s.clock(n))) {
                    t.put(W::Reply(m, Res::Applied)); // AtMostOnce: the receiver's app answers from its applied ids
                    t.w.ev |= EV_MDEDUP;
                    return self.next(t);
                }
                let rule = self.decide(s, a, &f, &m); // G-SCHEMA in decide
                if rule == Some(false) && !c.ch.msg_refusal.v2() {
                    t.put(W::Reply(m, Res::Refused)); // MSG_REFUSAL = AppliedIdsOnly: the last branch commits nothing
                    return self.next(t);
                }
                req!(self.stage(&mut t, n, a, Key::Decide(m.id), if rule == Some(true) { Op::Apply(m) } else { Op::Reject(m) }));
            }
            ReceiveReply(n, m, res) => {
                req!(s.has(&W::Reply(m, res)) && self.serving(s, n, Actor::B));
                self.view(s, n, Actor::B).pending(m.id)?;
                let ended = c.ch.rejection == Rejection::DroppedIfUndeclared && res == Res::Refused && !c.bounced(m.id);
                let res = if ended { Res::Ended } else { res }; // REJECTION = DroppedIfUndeclared: no declared path
                req!(self.stage(&mut t, n, Actor::B, Key::Outcome(m.id), Op::Outcome(m.id, res)));
            }
            EndUnknown(n, id) => {
                let b = c.bound?;
                req!(self.serving(s, n, Actor::B));
                let (m, _) = self.view(s, n, Actor::B).pending(id)?;
                req!(s.clock(n) >= m.at + b + 2 * c.skew);
                req!(self.stage(&mut t, n, Actor::B, Key::Outcome(id), Op::Outcome(id, Res::Unknown)));
            }
            StartFire(n, j) => {
                // MSG_SEND = AtMostOnce: the resend arming's fire (4.2 StartFire)
                req!(!c.ch.msg_send.v2() && self.serving(s, n, Actor::B));
                let f = self.view(s, n, Actor::B);
                let &(_, due, id) = f.live.iter().find(|x| x.0 == j)?; // G-LIVE
                req!(s.clock(n) >= due); // G-DUE
                req!(self.stage(&mut t, n, Actor::B, Key::Fire(j), Op::Fire(j, f.pending(id).is_some())));
            }

            // ------------------------------------------ 4.5 the control actor, as its version (R5)
            ChangeReq => {
                // a Change requested by MAX_TIME (2.1) whose commit lands after it; only timed
                // sizes need it, since elsewhere no step reads now but the fault bound (R5)
                req!(c.change && c.timed() && s.ver == 0 && !s.creq && self.fault_ok(s));
                t.creq = true;
            }
            Change => {
                // c's commit and confirm of the change: requested now, or earlier (creq)
                req!(c.change && s.ver == 0 && if s.creq { s.now > c.max_time } else { self.fault_ok(s) });
                (t.ver, t.creq) = (1, false);
                if c.ch.cte == ChangeTakesEffect::WithinPollPeriod {
                    t.change_at = s.now;
                }
            }
            Adopt(n) => {
                req!(c.ch.cte.v2() && s.nodes[n as usize].up && s.nodes[n as usize].adopted < s.ver);
                t.nodes[n as usize].adopted = s.ver;
            }
            Poll(n) => {
                req!(!c.ch.cte.v2() && s.nodes[n as usize].up);
                (t.nodes[n as usize].adopted, t.nodes[n as usize].polled) = (s.ver, s.clock(n));
            }

            // ------------------------------------------ 4.7 snapshots and compaction (R9)
            Snapshot(n, a, j) => {
                let x = s.act(n, a);
                req!(c.snapshots && !quiet && self.holder(s, n, a) && s.st[a as usize].snap < j && j <= x.len && j >= x.j0);
                t.st[a as usize].snap = j;
            }
            Compact(a) => {
                req!(c.snapshots && !quiet && s.st[a as usize].base < s.st[a as usize].snap); // G-SNAPCOVER
                t.st[a as usize].base = s.st[a as usize].snap;
            }

            // ------------------------------------------ 4.8 faults, only while now <= MAX_TIME
            Crash(n) => {
                req!(s.nodes[n as usize].up && s.crashes < c.max_crashes && self.fault_ok(s));
                t.crashes += 1;
                let nd = &mut t.nodes[n as usize];
                (nd.up, nd.adopted) = (false, 0);
                nd.acts.iter_mut().for_each(|x| x.role = Role::Follower);
            }
            Restart(n, o) => {
                req!(!s.nodes[n as usize].up && self.fault_ok(s));
                let nd = &mut t.nodes[n as usize];
                (nd.up, nd.off) = (true, o);
                if c.ch.cte == ChangeTakesEffect::WithinPollPeriod {
                    (nd.adopted, nd.polled) = (s.ver, s.now + o); // Restart polls once
                }
            }
            Drop(w) => {
                req!(s.has(&w) && s.drops < c.max_drops && self.fault_ok(s));
                t.wire.retain(|x| *x != w);
                t.drops += 1;
                if let W::Reply(m, _) = w {
                    t.w.lost |= 1 << m.id;
                }
            }
            Skew(n, o) => {
                req!(s.nodes[n as usize].up && s.nodes[n as usize].off != o && s.skews < c.max_skews && self.fault_ok(s));
                t.nodes[n as usize].off = o;
                t.skews += 1;
            }
            DeployOther => {
                req!(self.actors.contains(&Actor::O) && s.deploys < c.max_deploys && self.fault_ok(s));
                (t.ver2, t.deploys) = (s.ver2 + 1, s.deploys + 1);
                let decided = |id: u8| s.log(Actor::O).iter().any(|r| matches!(r.op, Op::Apply(m) | Op::Reject(m) if m.id == id));
                if self.fold(s.log(Actor::B)).out.iter().any(|o| c.to(o.0.id) == Actor::O && !decided(o.0.id)) {
                    t.w.ev |= EV_DEPLOY;
                }
            }
        }
        self.next(t)
    }

    fn next(&self, mut t: St) -> Option<St> {
        t.bad |= (self.ghost)(self, &t);
        self.normalize(&mut t);
        Some(t)
    }

    /// recoverTail's test (4.9, R-6): would the step that makes this kind of record stage the
    /// same record on n now? The caller stages it with n's own epoch, clock and cp.
    fn remake(&self, s: &St, n: Node, a: Actor, f: &Folded, r: &Rec) -> bool {
        let c = &self.c;
        let clock = s.clock(n);
        match r.op {
            Op::Client(k) => {
                !f.seen(Key::K(k)).is_some_and(|e| self.unexpired(e.2, clock)) && self.allowed_client(f, k, s.nodes[n as usize].adopted)
            }
            Op::Apply(m) | Op::Reject(m) => {
                let decided = if c.ch.msg_send.v2() {
                    f.seen(Key::Decide(m.id)).is_some_and(|e| self.unexpired(e.2, clock))
                } else {
                    f.applied.iter().any(|&(id, at)| id == m.id && self.unexpired(at, clock))
                };
                let apply = matches!(r.op, Op::Apply(_));
                let same = match self.decide(s, a, f, &m) {
                    Some(rule) => rule == apply && (apply || c.ch.msg_refusal.v2()),
                    None => !apply, // G-SCHEMA
                };
                (a == Actor::O || !c.ch.cte.v2() || s.nodes[n as usize].adopted >= m.cp) // G-CP
                    && c.bound.is_none_or(|b| clock < m.at + b) // G-STALE
                    && !decided
                    && same
            }
            // ReceiveReply's guard needs the reply on the wire; EndUnknown's, the clock
            Op::Outcome(id, res) => f.pending(id).is_some_and(|(m, _)| match res {
                Res::Unknown => c.bound.is_some_and(|b| clock >= m.at + b + 2 * c.skew),
                Res::Ended => s.has(&W::Reply(m, Res::Refused)),
                _ => s.has(&W::Reply(m, res)),
            }),
            Op::Fire(j, ok) => {
                f.live.iter().find(|x| x.0 == j).is_some_and(|&(_, due, id)| clock >= due && ok == f.pending(id).is_some())
            }
        }
    }

    pub fn init(&self) -> Vec<St> {
        let c = &self.c;
        let blank = Act { role: Role::Follower, epoch: 0, j0: 0, len: 0, inflight: None };
        let mut offs: Vec<Vec<T>> = vec![vec![]];
        for _ in 0..c.nodes {
            offs = offs.into_iter().flat_map(|v| (-c.skew..=c.skew).map(move |o| [v.clone(), vec![o]].concat())).collect();
        }
        offs.into_iter()
            .map(|o| {
                let mut s = St {
                    now: 0,
                    ver: 0,
                    creq: false,
                    ver2: 0,
                    st: Default::default(),
                    nodes: o.iter().map(|&off| Nd { up: true, off, adopted: 0, polled: off, acts: [blank; 3] }).collect(),
                    wire: vec![],
                    crashes: 0,
                    steals: 0,
                    drops: 0,
                    skews: 0,
                    deploys: 0,
                    sends: [0; 4],
                    change_at: 0,
                    bad: 0,
                    w: Wit::default(),
                    exact: c.exact,
                    epochs: c.epochs,
                };
                if c.start_held {
                    for &a in &self.actors {
                        // 4.10's cut (R10): n1 already Holder of every actor
                        (s.st[a as usize].epoch, s.st[a as usize].owner, s.w.raw[a as usize]) = (1, Some(0), 1);
                        *s.actm(0, a) = Act { role: Role::Holder, epoch: 1, ..blank };
                    }
                }
                s
            })
            .collect()
    }

    pub fn actions(&self, s: &St, out: &mut Vec<Action>) {
        use Action::*;
        let c = &self.c;
        let raft = c.ch.design == LogDesign::Raft;
        for n in 0..c.nodes {
            out.extend((0..c.work.len() as u8).map(|k| Request(n, k)));
            out.extend([Adopt(n), Poll(n)]);
            if raft {
                out.push(AcquireAll(n));
            }
            for &a in &self.actors {
                out.push(Sync(n, a));
                if !raft {
                    out.push(Acquire(n, a));
                }
                out.extend([Recover(n, a, None), Reload(n, a)]);
                if c.ch.design != LogDesign::PerNodeLogSealed {
                    out.extend(s.wire.iter().filter(|w| matches!(w, W::Append(_, b, ..) if *b == a)).map(|&w| Recover(n, a, Some(w))));
                }
                if c.snapshots && self.receivers.contains(&a) {
                    out.extend((1..=s.act(n, a).len).map(|j| Snapshot(n, a, j)));
                }
            }
            for id in c.msgs() {
                out.extend([Deliver(n, id), EndUnknown(n, id)]);
            }
            if !c.ch.msg_send.v2() {
                out.extend(self.view(s, n, Actor::B).live.iter().map(|x| StartFire(n, x.0)));
            }
            out.push(Crash(n));
            for o in -c.skew..=c.skew {
                out.extend([Restart(n, o), Skew(n, o)]);
            }
        }
        for &w in &s.wire {
            match w {
                W::Append(..) => out.extend([Store(w, true), Store(w, false)]),
                W::Msg(m) => out.extend((0..c.nodes).map(|n| Receive(n, c.to(m.id), m))),
                W::Reply(m, r) => out.extend((0..c.nodes).map(|n| ReceiveReply(n, m, r))),
            }
            out.push(Drop(w));
        }
        out.extend(self.receivers.iter().map(|&a| Compact(a)));
        out.extend([ChangeReq, Change, Tick, DeployOther]);
    }

    /// A step that changes nothing is a stutter, so it is not a transition.
    pub fn next_state(&self, s: &St, a: Action) -> Option<St> {
        self.step(s, a).filter(|t| t != s)
    }

    pub fn is_terminal(&self, s: &St) -> bool {
        let mut acts = Vec::new();
        self.actions(s, &mut acts);
        acts.into_iter().all(|a| self.next_state(s, a).is_none())
    }
}

/// R17: nodes are interchangeable, so a state and any renaming of its nodes have the same
/// futures. This picks one renaming for all of them: nodes sorted by their own state, and
/// among the orders of equal nodes the one whose owners and appends compare least.
pub fn representative(s: &St) -> St {
    let n = s.nodes.len();
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by_key(|&i| s.nodes[i]);
    let rename = |order: &[usize]| {
        let mut nm = vec![0 as Node; n];
        for (new, &old) in order.iter().enumerate() {
            nm[old] = new as Node;
        }
        let mut t = s.clone();
        for (i, nd) in s.nodes.iter().enumerate() {
            t.nodes[nm[i] as usize] = *nd;
        }
        for sa in t.st.iter_mut() {
            sa.owner = sa.owner.map(|o| nm[o as usize]);
        }
        for w in t.wire.iter_mut() {
            if let W::Append(x, ..) = w {
                *x = nm[*x as usize];
            }
        }
        t.wire.sort();
        t.wire.dedup();
        t
    };
    let mut best = rename(&order);
    if (1..n).all(|i| s.nodes[order[i - 1]] != s.nodes[order[i]]) {
        return best;
    }
    // Every permutation that keeps the sorted node states (nodes tie), smallest kept.
    let mut p = order.clone();
    p.sort();
    loop {
        if p != order && (1..n).all(|i| s.nodes[p[i - 1]] <= s.nodes[p[i]]) {
            let t = rename(&p);
            if (&t.st, &t.wire) < (&best.st, &best.wire) {
                best = t;
            }
        }
        // the next permutation in lexicographic order
        let Some(i) = (1..n).rev().find(|&i| p[i - 1] < p[i]) else { break };
        let j = (i..n).rev().find(|&j| p[j] > p[i - 1]).unwrap();
        p.swap(i - 1, j);
        p[i..].reverse();
    }
    best
}
