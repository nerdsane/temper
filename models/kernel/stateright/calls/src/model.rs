//! The calls model: outside calls through the egress door, kernel protocol section 4.6,
//! in full, with the rest of the kernel reduced to what those steps read and what can
//! change it. README.md lists each reduction with its citation. Names follow the protocol;
//! each named check (G-...) is one marked line, so a plant is a one-line change. G-EPOCH,
//! G-POS and G-BEGIN are functions that `forget` calls too, so a plant of one changes both.

use stateright::{Model, Property};

pub type Node = u8;
/// A call's id q: the client key of its Call move (unique in the log: WINDOW is none, SC-3).
pub type Q = u8;
/// A call key, digest(move key, step). The Call move stores (k, 0).
pub type CKey = (u8, u8);

// ---------------------------------------------------------------- 2.2 named choices

/// OUTSIDE_CALL: KernelAfterConfirm | FromHandlerCode (DIFF-19)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum OutsideCall { #[default] KernelAfterConfirm, FromHandlerCode }

/// CALL_UNKNOWN: StaysUnknown | FailureAtTimeout (DIFF-20)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum CallUnknown { #[default] StaysUnknown, FailureAtTimeout }

/// TAKEOVER: WhenOwnerLost | WhenNextNeeded (DIFF-28)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Takeover { #[default] WhenOwnerLost, WhenNextNeeded }

/// LOG_DESIGN: PerNodeLogSealed | ZoneFollowers | Raft
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum LogDesign { #[default] PerNodeLogSealed, ZoneFollowers, Raft }

// ---------------------------------------------------------------- 2.1 constants

/// A destination's declarations (3.6). `keys` changes only `performed`, which nothing reads
/// (README, reduction 11); it is kept so that the label names the declarations run.
#[derive(Clone, Copy, Debug)]
pub struct Decl { pub name: &'static str, pub keys: bool, pub query: bool, pub amo: bool }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Check { Safety, Quiescence, Fair }

/// NODES = {n0 ..}; DESTS; the workload: request k(i+1) is Call(B, dests[calls[i]]); CALL_TRIES;
/// the fault bounds, MAX_LAPSES counting an active node's lease running out or being revoked,
/// MAX_FENCES another actor's takeover fencing b (README, reduction 9); start_empty: start at 3.9, with Create(B) as request k0; the named choices.
#[derive(Clone, Debug)]
pub struct Cfg {
    pub size: String, pub nodes: u8, pub dests: Vec<Decl>, pub calls: Vec<u8>, pub call_tries: u8,
    pub max_crashes: u8, pub max_steals: u8, pub max_fences: u8, pub max_drops: u8, pub max_lapses: u8, pub start_empty: bool,
    pub outside_call: OutsideCall, pub call_unknown: CallUnknown, pub takeover: Takeover, pub log_design: LogDesign,
    pub check: Check,
}

// ---------------------------------------------------------------- 3.2 records and fold

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Res { Answer, Transient, Unknown }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Status { Done, NotDone }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Phase { Idle, Started(u8), Answered, Failed, Unknown }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Op { Create, Call(u8, CKey), Begin(Q, u8), End(Q, u8, Res), Settle(Q), Late(Q) }

/// A record's key: a client key, or the fixed digest of a call step's cause (3.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Key { C(u8), Begin(Q, u8), End(Q, u8), Settle(Q), Late(Q) }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Rec { pub epoch: u8, pub key: Key, pub op: Op, pub by: Node, pub leased: bool }

impl Rec {
    pub fn client(&self) -> bool { matches!(self.op, Op::Create | Op::Call(..)) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CallSt { pub dest: u8, pub key: CKey, pub tries: u8, pub ph: Phase, pub last: Option<Res> }

impl CallSt {
    /// In flight: started, or idle with tries >= 1, waiting for its next attempt (3.2).
    pub fn in_flight(&self) -> bool { matches!(self.ph, Phase::Started(_)) || (self.ph == Phase::Idle && self.tries >= 1) }
    pub fn ended(&self) -> bool { matches!(self.ph, Phase::Answered | Phase::Failed | Phase::Unknown) }
    pub fn waiting(&self, j: u8) -> bool { self.ph == Phase::Idle && self.tries == j && self.last == Some(Res::Unknown) }
}

/// fold(L): the parts of 3.2's fold the calls read. B is the one record; it starts absent.
#[derive(Clone, Debug, Default)]
pub struct Folded { pub open: bool, pub seen: Vec<(Key, usize)>, pub calls: Vec<(Q, CallSt)> }

impl Folded {
    pub fn seen(&self, k: Key) -> Option<usize> { self.seen.iter().find(|x| x.0 == k).map(|x| x.1) }
    pub fn call(&self, q: Q) -> Option<CallSt> { self.calls.iter().find(|x| x.0 == q).map(|x| x.1) }
    fn call_mut(&mut self, q: Q) -> Option<&mut CallSt> { self.calls.iter_mut().find(|x| x.0 == q).map(|x| &mut x.1) }
    pub fn apply(&mut self, m: &Calls, i: usize, r: &Rec) {
        if self.seen(r.key).is_none() { self.seen.push((r.key, i)); }
        match r.op {
            Op::Create => self.open = true,
            Op::Call(d, key) => {
                if let Key::C(q) = r.key {
                    self.calls.retain(|x| x.0 != q);
                    self.calls.push((q, CallSt { dest: d, key, tries: 0, ph: Phase::Idle, last: None }));
                }
            }
            Op::Begin(q, j) => if let Some(c) = self.call_mut(q) { (c.ph, c.tries) = (Phase::Started(j), j) },
            Op::End(q, j, res) => if let Some(c) = self.call_mut(q) { (c.last, c.ph) = (Some(res), m.end_phase(c.dest, j, res)) },
            Op::Settle(q) => if let Some(c) = self.call_mut(q) { c.ph = Phase::Answered },
            Op::Late(_) => {} // the answer is recorded beside the failed outcome
        }
    }
}

pub fn fold(m: &Calls, l: &[Rec]) -> Folded {
    let mut f = Folded::default();
    for (i, r) in l.iter().enumerate() {
        f.apply(m, i, r);
    }
    f
}

/// valid(S, r): the check of a record at the position it fills (3.2).
pub fn valid(m: &Calls, s: &Folded, r: &Rec) -> bool {
    if s.seen(r.key).is_some() { return false; } // G-DEDUP
    let call = |q| s.call(q);
    match r.op {
        Op::Create => !s.open,
        Op::Call(..) => s.open && matches!(r.key, Key::C(_)),
        Op::Begin(q, j) => {
            call(q).is_some_and(|c| c.ph == Phase::Idle && j == c.tries + 1 && j <= m.c.call_tries)
                && s.calls.iter().all(|(q2, c2)| *q2 == q || !c2.in_flight()) // G-ONE
        }
        Op::End(q, j, _) => call(q).is_some_and(|c| c.ph == Phase::Started(j)),
        Op::Settle(q) => call(q).is_some_and(|c| c.ph == Phase::Idle && c.last == Some(Res::Unknown)),
        Op::Late(q) => call(q).is_some_and(|c| c.ph == Phase::Failed),
    }
}

// ---------------------------------------------------------------- 3.3 - 3.8 state

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Role { Follower, Recovering, Holder }

/// The wire (3.5): Append(n, e, p, r) is one part; the rest are the egress door's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Msg { Append(Node, u8, u8, Rec), CallReq(u8, CKey, u8), CallAns(CKey, u8, Res), StatusReq(u8, CKey, u8), StatusAns(CKey, u8, Status) }

/// Each node (3.4). Crash restarts the node at once (README), so every node is up. `view` is
/// len(view[n][b]): the view is store.log[0..view] (S-3, proven). `leased`: clock(n) < lease[n].L.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct NodeSt {
    pub role: Role, pub epoch: u8, pub view: u8, pub inflight: Option<(u8, Rec)>, pub leased: bool,
    pub began: Vec<(Q, u8)>, pub called: Vec<(Q, u8)>, pub queried: Vec<(Q, u8)>,
}

impl NodeSt {
    pub fn active(&self) -> bool { matches!(self.role, Role::Recovering | Role::Holder) }
}

/// What a step did that a property reads. props::observe checks each property at the step
/// that can falsify it, then drops the events: no stored state holds any.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ev { Receipt(Key, Op, u8), Send { q: Q, d: u8, key: CKey, j: u8, by: Node }, Status(CKey, u8), Ans(CKey, u8), Done(CKey, u8) }

/// fold(store.log), kept beside the state so that it is folded once per state. It is not
/// part of the state: it hashes to nothing and every two are equal.
#[derive(Clone, Debug, Default)]
pub struct Cache(pub std::sync::Arc<Folded>);
impl PartialEq for Cache { fn eq(&self, _: &Self) -> bool { true } }
impl Eq for Cache {}
impl std::hash::Hash for Cache { fn hash<H: std::hash::Hasher>(&self, _: &mut H) {} }

/// The store (log, epoch, owner), the nodes, the wire (a set, kept sorted) and done[d] as
/// (d, key). Then the ghost state (3.8) as the properties read it: grantee and grantedAt by
/// epoch ([0] is the initial epoch); each client key's first receipt and the position it named;
/// sends[d1], the keys sent to an at-most-once destination; under FromHandlerCode the calls
/// sent, whether one went twice, and whether a node that sent one then lost b; the StatusReqs, CallAns answers and StatusAns dones ever
/// on the wire, per (key, attempt); `bad`, bit i set once props::PROPS[i] failed; this step's
/// events; and the fault counters.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct St {
    pub log: Vec<Rec>, pub lf: Cache, pub epoch: u8, pub owner: Option<Node>,
    pub nodes: Vec<NodeSt>, pub wire: Vec<Msg>, pub done: Vec<(u8, CKey)>,
    pub grantee: Vec<Option<Node>>, pub granted_at: Vec<u8>, pub receipts: Vec<(Key, u8)>,
    pub amo_keys: Vec<CKey>, pub sent_twice: (Vec<Q>, bool, bool),
    pub status_sent: Vec<(CKey, u8)>, pub ans_ever: Vec<(CKey, u8)>, pub done_ever: Vec<(CKey, u8)>,
    pub bad: u32, pub ev: Vec<Ev>, pub crashes: u8, pub steals: u8, pub fences: u8, pub drops: u8, pub lapses: u8,
}

/// G-EPOCH: each part's epoch is its actor's current epoch.
pub fn g_epoch(e: u8, current: u8) -> bool { e == current } // G-EPOCH
/// G-POS: each part fills exactly its actor's next position.
pub fn g_pos(p: u8, len: usize) -> bool { p as usize == len } // G-POS
/// G-BEGIN: send only an attempt this node began, whose Begin its view shows started.
pub fn g_begin(x: &NodeSt, c: &CallSt, q: Q, j: u8) -> bool { has(&x.began, &(q, j)) && c.ph == Phase::Started(j) } // G-BEGIN

pub fn ins<T: Ord>(v: &mut Vec<T>, x: T) {
    if let Err(i) = v.binary_search(&x) { v.insert(i, x); }
}
pub fn has<T: Ord>(v: &[T], x: &T) -> bool { v.binary_search(x).is_ok() }

impl St {
    pub fn holder(&self, n: Node) -> bool { self.nodes[n as usize].role == Role::Holder }
    /// Acquire counts toward MAX_STEALS when the owner is Recovering or Holder.
    pub fn is_steal(&self) -> bool {
        self.owner.is_some_and(|o| { let x = &self.nodes[o as usize]; x.active() && x.epoch == self.epoch })
    }
    pub fn call_rec(&self, q: Q) -> Option<CKey> {
        self.log.iter().find_map(|r| match (r.key, r.op) { (Key::C(k), Op::Call(_, key)) if k == q => Some(key), _ => None })
    }
}

// ---------------------------------------------------------------- 4. steps

/// One step. Request names a workload entry; StoreReceive's bool: the reply is delivered;
/// Recover's part: the one recoverTail takes (ZoneFollowers, Raft); Perform's Res: Answer is
/// perform and answer, Unknown perform and reply nothing, Transient perform nothing and answer
/// transient; AnswerStatus's bool: the query fails; Crash includes Restart; Fence is another
/// actor's takeover sealing b's owner's stream; Reload is Unload then Load (README).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    Request(Node, u8), StoreReceive(Msg, bool), Sync(Node), Acquire(Node), Fence, Recover(Node, Option<Msg>), Reload(Node),
    Begin(Node, Q), SendCall(Node, Q, u8), Perform(Msg, Res), EndCall(Node, Q, u8, Res), Query(Node, Q),
    AnswerStatus(Msg, bool), GotStatus(Node, Q, Msg), QueryTimeout(Node, Q), LateAnswer(Node, Q, Msg),
    Renew(Node), Lapse(Node), Crash(Node), Drop(Msg),
}

pub struct Calls { pub c: Cfg, pub sym: bool, pub reqs: Vec<(u8, Op)> }

impl Calls {
    /// The client requests, (key, op): k0 is Create(B), a request only when the run starts empty.
    pub fn new(c: Cfg, sym: bool) -> Self {
        let first = c.start_empty.then_some((0, Op::Create));
        let reqs = first.into_iter().chain(c.calls.iter().enumerate().map(|(i, &d)| (i as u8 + 1, Op::Call(d, (i as u8 + 1, 0))))).collect();
        Calls { c, sym, reqs }
    }
    pub fn decl(&self, d: u8) -> Decl { self.c.dests[d as usize] }
    /// At most once, as CALL_UNKNOWN reads it: no destination is, under FailureAtTimeout.
    pub fn amo(&self, d: u8) -> bool { self.decl(d).amo && self.c.call_unknown == CallUnknown::StaysUnknown }
    pub fn query_on(&self) -> bool { self.c.call_unknown == CallUnknown::StaysUnknown }
    pub fn door(&self) -> bool { self.c.outside_call == OutsideCall::KernelAfterConfirm }
    pub fn uses(&self, f: fn(&Calls, u8) -> bool) -> bool { self.c.calls.iter().any(|&d| f(self, d)) }

    /// fold(view[n][b]): a view at the log's end shares the state's fold of the log.
    pub fn vfold<'a>(&self, s: &'a St, n: Node) -> std::borrow::Cow<'a, Folded> {
        let v = s.nodes[n as usize].view as usize;
        if v == s.log.len() { std::borrow::Cow::Borrowed(&s.lf.0) } else { std::borrow::Cow::Owned(fold(self, &s.log[..v])) }
    }

    /// End's fold (3.2), with CALL_UNKNOWN's second value (3.10).
    pub fn end_phase(&self, d: u8, j: u8, res: Res) -> Phase {
        let amo = self.amo(d);
        match res {
            Res::Answer => Phase::Answered,
            Res::Transient if amo => Phase::Failed,
            Res::Unknown if amo => Phase::Unknown,
            _ if j >= self.c.call_tries => if self.query_on() { Phase::Unknown } else { Phase::Failed },
            _ => Phase::Idle,
        }
    }

    /// Serving(n, b). loaded, pend and G-CP hold in this slice (README).
    fn serving(&self, s: &St, n: Node) -> bool {
        let x = &s.nodes[n as usize];
        s.holder(n) && x.inflight.is_none() && x.leased // G-LEASE
    }

    /// stage(n, b, r): one part, sent as its own Append (4.10's cut for MAX_BATCH = 1).
    fn stage(&self, s: &St, n: Node, key: Key, op: Op) -> Option<St> {
        let x = &s.nodes[n as usize];
        if x.inflight.is_some() || !x.leased { return None; } // G-LEASE
        let r = Rec { epoch: x.epoch, key, op, by: n, leased: x.leased };
        if !valid(self, &self.vfold(s, n), &r) { return None; }
        let mut t = s.clone();
        ins(&mut t.wire, Msg::Append(n, x.epoch, x.view, r));
        t.nodes[n as usize].inflight = Some((x.view, r));
        Some(t)
    }

    fn confirmed(&self, t: &mut St, n: Node, p: u8, r: Rec) {
        if r.client() { t.ev.push(Ev::Receipt(r.key, r.op, p)); } // G-ACK
        if let Op::Begin(q, j) = r.op { ins(&mut t.nodes[n as usize].began, (q, j)); }
    }

    /// G-QUERY: resend after an unknown only once that attempt's status query was asked.
    fn g_query(&self, s: &St, n: Node, c: &CallSt, q: Q, j: u8) -> bool {
        !self.query_on() || j == 1 || c.last != Some(Res::Unknown) || !self.decl(c.dest).query
            || has(&s.nodes[n as usize].queried, &(q, j - 1))
    }

    /// EndCall's evidence for res.
    fn end_evidence(&self, s: &St, n: Node, q: Q, c: &CallSt, j: u8, res: Res) -> bool {
        let x = &s.nodes[n as usize];
        match res {
            Res::Unknown => {
                let answered = s.wire.iter().any(|m| matches!(*m, Msg::CallAns(k, j2, _) if k == c.key && j2 == j));
                (has(&x.called, &(q, j)) && !answered) || (!has(&x.began, &(q, j)) && !has(&x.called, &(q, j)))
            }
            _ => has(&s.wire, &Msg::CallAns(c.key, j, res)),
        }
    }

    /// recoverTail (4.9): the step that makes this kind of record would stage it on n now.
    fn would_stage(&self, s: &St, n: Node, r: &Rec, f: &Folded) -> bool {
        match r.op {
            Op::Create | Op::Call(..) => true, // Request's rule is valid's, checked by stage
            Op::Begin(q, j) => self.door() && f.call(q).is_some_and(|c| self.g_query(s, n, &c, q, j)),
            Op::End(q, j, res) => self.door() && f.call(q).is_some_and(|c| self.end_evidence(s, n, q, &c, j, res)),
            Op::Settle(q) => f.call(q).is_some_and(|c| has(&s.wire, &Msg::StatusAns(c.key, c.tries, Status::Done))),
            Op::Late(q) => f.call(q).is_some_and(|c| s.wire.iter().any(|m| matches!(*m, Msg::CallAns(k, _, Res::Answer) if k == c.key))),
        }
    }

    /// FromHandlerCode: the node sends the call during the check, before the append (3.10).
    fn handler_send(&self, t: &mut St, n: Node, op: Op, k: u8) {
        if let (OutsideCall::FromHandlerCode, Op::Call(d, key)) = (self.c.outside_call, op) {
            ins(&mut t.wire, Msg::CallReq(d, key, 0));
            t.ev.push(Ev::Send { q: k, d, key, j: 0, by: n });
        }
    }

    pub fn step(&self, s: &St, a: Action) -> Option<St> {
        let c = &self.c;
        let node = |n: Node| &s.nodes[n as usize];
        match a {
            // ---------------------------------------- 4.1 the log, reduced to one actor b
            Action::Request(n, i) => {
                let (k, op) = self.reqs[i as usize];
                if !self.serving(s, n) { return None; }
                if let Some(p) = self.vfold(s, n).seen(Key::C(k)) { // a repeat; one principal, one op per key: G-FP matches
                    let mut t = s.clone();
                    t.ev.push(Ev::Receipt(Key::C(k), op, p as u8)); // the first receipt
                    return Some(t);
                }
                let mut t = self.stage(s, n, Key::C(k), op)?; // a refused request commits nothing: dropped
                self.handler_send(&mut t, n, op, k);
                Some(t)
            }
            Action::StoreReceive(m, delivered) => {
                let Msg::Append(n, e, p, r) = m else { return None };
                if !has(&s.wire, &m) || !g_epoch(e, s.epoch) || !g_pos(p, s.log.len()) { return None; } // refused: no change
                if !delivered && s.drops >= c.max_drops { return None; }
                let mut t = s.clone();
                t.log.push(r);
                t.drops += !delivered as u8; // the reply is lost
                let x = &mut t.nodes[n as usize];
                if delivered && x.active() && x.epoch == e && x.inflight == Some((p, r)) {
                    (x.view, x.inflight) = (p + 1, None);
                    self.confirmed(&mut t, n, p, r);
                }
                Some(t)
            }
            Action::Sync(n) => {
                let x = node(n);
                if !x.active() { return None; }
                let mut t = s.clone();
                t.nodes[n as usize].view = s.log.len() as u8; // load(b)
                if let Some((p, r)) = x.inflight {
                    if s.log.len() > p as usize {
                        if s.log[p as usize] == r { self.confirmed(&mut t, n, p, r); } // G-ACK: it landed
                        t.nodes[n as usize].inflight = None;
                    } else if s.epoch == x.epoch {
                        ins(&mut t.wire, Msg::Append(n, x.epoch, p, r)); // G-SETTLE: the same part again
                    }
                }
                if s.epoch != x.epoch { (t.nodes[n as usize].role, t.nodes[n as usize].inflight) = (Role::Follower, None); }
                Some(t)
            }
            Action::Acquire(n) => {
                let x = node(n);
                if x.active() && x.epoch == s.epoch { return None; }
                let steal = s.is_steal();
                if steal && s.steals >= c.max_steals { return None; }
                let mut t = s.clone();
                (t.epoch, t.owner) = (s.epoch + 1, Some(n)); // G-BUMP; seal(old) fences other actors, not b (README)
                t.grantee.push(Some(n));
                t.granted_at.push(s.log.len() as u8);
                t.sent_twice.2 |= !s.sent_twice.0.is_empty(); // FromHandlerCode: a sender loses b
                let y = &mut t.nodes[n as usize];
                (y.epoch, y.role, y.inflight) = (t.epoch, Role::Recovering, None);
                y.leased |= c.max_lapses == 0; // no lapse in this run: every renewal has landed
                t.steals += steal as u8;
                Some(t)
            }
            Action::Fence => {
                // 4.9, PerNodeLogSealed: taking another actor g from b's owner m seals m's stream and
                // moves b to an epoch granted to no one. The protocol charges it a steal, or m's earlier
                // crash; here it is one of MAX_FENCES and costs nothing else, which allows more.
                if c.log_design != LogDesign::PerNodeLogSealed || s.owner.is_none() || s.fences >= c.max_fences { return None; }
                let mut t = s.clone();
                (t.epoch, t.owner, t.fences) = (s.epoch + 1, None, s.fences + 1);
                t.grantee.push(None);
                t.granted_at.push(s.log.len() as u8);
                t.sent_twice.2 |= !s.sent_twice.0.is_empty();
                Some(t)
            }
            Action::Reload(n) => {
                // 4.2: Unload, when Serving and no call in the view has not ended, then Load: the view
                // is load(b) again and the node stays Holder, with no epoch check
                if !self.serving(s, n) || node(n).view as usize == s.log.len() { return None; }
                if self.vfold(s, n).calls.iter().any(|(_, c)| !c.ended()) { return None; }
                let mut t = s.clone();
                t.nodes[n as usize].view = s.log.len() as u8; // G-LOAD
                Some(t)
            }
            Action::Recover(n, found) => {
                let x = node(n);
                if !(x.role == Role::Recovering && x.inflight.is_none()) { return None; }
                let mut t = s.clone();
                t.nodes[n as usize].view = s.log.len() as u8; // G-LOAD
                if s.epoch != x.epoch { t.nodes[n as usize].role = Role::Follower; return found.is_none().then_some(t); }
                // G-ADOPT holds: no change is in this slice (README). NEW_OWNER_SNAPSHOT: v2's.
                let Some(m) = found else { t.nodes[n as usize].role = Role::Holder; return Some(t) };
                let Msg::Append(_, e2, p, r) = m else { return None };
                if c.log_design == LogDesign::PerNodeLogSealed || !has(&s.wire, &m) || p as usize != s.log.len() || e2 >= x.epoch { return None; }
                if !self.would_stage(s, n, &r, &s.lf.0) { return None; }
                let mut t = self.stage(&t, n, r.key, r.op)?; // stays Recovering
                if let Key::C(k) = r.key { self.handler_send(&mut t, n, r.op, k); }
                Some(t)
            }
            // ---------------------------------------- 4.6 outside calls through the egress door
            Action::Begin(n, q) => {
                if !self.door() || !self.serving(s, n) { return None; }
                let cs = self.vfold(s, n).call(q)?;
                let j = cs.tries + 1;
                if cs.ph != Phase::Idle || !self.g_query(s, n, &cs, q, j) { return None; } // G-QUERY
                self.stage(s, n, Key::Begin(q, j), Op::Begin(q, j)) // valid: G-ONE and j <= CALL_TRIES
            }
            Action::SendCall(n, q, j) => {
                if !(self.door() && s.holder(n)) { return None; }
                let cs = self.vfold(s, n).call(q)?;
                if !g_begin(node(n), &cs, q, j) { return None; }
                let mut t = s.clone();
                ins(&mut t.wire, Msg::CallReq(cs.dest, cs.key, j)); // G-KEY: the key its commit stored
                t.nodes[n as usize].began.retain(|x| *x != (q, j));
                ins(&mut t.nodes[n as usize].called, (q, j));
                t.ev.push(Ev::Send { q, d: cs.dest, key: cs.key, j, by: n });
                Some(t)
            }
            Action::Perform(m, how) => {
                let Msg::CallReq(d, key, j) = m else { return None };
                if !has(&s.wire, &m) { return None; }
                let mut t = s.clone();
                if how != Res::Transient { ins(&mut t.done, (d, key)); } // performed[d][key] is read by nothing (README)
                if how != Res::Unknown {
                    ins(&mut t.wire, Msg::CallAns(key, j, how));
                    if how == Res::Answer { t.ev.push(Ev::Ans(key, j)); }
                }
                Some(t)
            }
            Action::EndCall(n, q, j, res) => {
                if !self.door() || !self.serving(s, n) { return None; }
                let cs = self.vfold(s, n).call(q)?;
                if cs.ph != Phase::Started(j) || !self.end_evidence(s, n, q, &cs, j, res) { return None; }
                self.stage(s, n, Key::End(q, j), Op::End(q, j, res))
            }
            Action::Query(n, q) => {
                if !(self.door() && self.query_on() && s.holder(n)) { return None; }
                let cs = self.vfold(s, n).call(q)?;
                let m = Msg::StatusReq(cs.dest, cs.key, cs.tries);
                if !self.decl(cs.dest).query || self.amo(cs.dest) || !cs.waiting(cs.tries) || has(&s.wire, &m) { return None; }
                let mut t = s.clone();
                ins(&mut t.wire, m);
                t.ev.push(Ev::Status(cs.key, cs.tries));
                Some(t)
            }
            Action::AnswerStatus(m, failed) => {
                let Msg::StatusReq(d, key, j0) = m else { return None };
                if !has(&s.wire, &m) { return None; }
                // GotStatus takes failed as it takes not done (4.6), so one message stands for both
                let res = if !failed && has(&s.done, &(d, key)) { Status::Done } else { Status::NotDone };
                let mut t = s.clone();
                ins(&mut t.wire, Msg::StatusAns(key, j0, res));
                if res == Status::Done { t.ev.push(Ev::Done(key, j0)); }
                Some(t)
            }
            Action::GotStatus(n, q, m) => {
                let Msg::StatusAns(key, j0, res) = m else { return None };
                if !(self.door() && s.holder(n) && has(&s.wire, &m)) { return None; }
                let cs = self.vfold(s, n).call(q)?;
                if !(cs.waiting(j0) && cs.key == key) { return None; }
                if res == Status::Done { return self.stage(s, n, Key::Settle(q), Op::Settle(q)); }
                Some(self.query_ends(s, n, q, j0))
            }
            Action::QueryTimeout(n, q) => {
                if !(self.door() && s.holder(n)) { return None; }
                let cs = self.vfold(s, n).call(q)?;
                if !has(&s.wire, &Msg::StatusReq(cs.dest, cs.key, cs.tries)) { return None; }
                Some(self.query_ends(s, n, q, cs.tries))
            }
            Action::LateAnswer(n, q, m) => {
                let Msg::CallAns(key, _, Res::Answer) = m else { return None };
                if self.query_on() || !self.door() || !self.serving(s, n) || !has(&s.wire, &m) { return None; }
                if self.vfold(s, n).call(q)?.key != key { return None; }
                self.stage(s, n, Key::Late(q), Op::Late(q))
            }
            // ---------------------------------------- leases and faults (4.5, 4.8), reduced
            Action::Renew(n) | Action::Lapse(n) => {
                let renew = matches!(a, Action::Renew(_));
                if !node(n).active() || node(n).leased == renew || (!renew && s.lapses >= c.max_lapses) { return None; }
                let mut t = s.clone();
                (t.nodes[n as usize].leased, t.lapses) = (renew, s.lapses + !renew as u8);
                Some(t)
            }
            Action::Crash(n) => {
                if s.crashes >= c.max_crashes { return None; }
                let mut t = s.clone();
                (t.nodes[n as usize], t.crashes) = (blank(), s.crashes + 1);
                Some(t)
            }
            Action::Drop(m) => {
                if !(has(&s.wire, &m) && s.drops < c.max_drops) { return None; }
                let mut t = s.clone();
                t.wire.retain(|x| *x != m);
                t.drops += 1;
                Some(t)
            }
        }
    }

    /// GotStatus (not done) and QueryTimeout: the status query of attempt j0 has ended.
    fn query_ends(&self, s: &St, n: Node, q: Q, j0: u8) -> St {
        let mut t = s.clone();
        t.nodes[n as usize].queried.retain(|x| x.0 != q);
        ins(&mut t.nodes[n as usize].queried, (q, j0));
        t
    }

    /// No step is enabled. Each thread keeps the last answer, keyed by the state's
    /// fingerprint, since a check asks it for several properties of one state.
    pub fn is_terminal(&self, s: &St) -> bool {
        use std::hash::{Hash, Hasher};
        thread_local! { static LAST: std::cell::Cell<(u64, bool)> = const { std::cell::Cell::new((0, false)) }; }
        let mut h = std::hash::DefaultHasher::new();
        s.hash(&mut h);
        let fp = h.finish() | 1;
        if let Some(t) = LAST.with(|c| { let (k, t) = c.get(); (k == fp).then_some(t) }) { return t; }
        let mut acts = Vec::new();
        self.actions(s, &mut acts);
        let t = acts.into_iter().all(|a| self.next_state(s, a).is_none());
        LAST.with(|c| c.set((fp, t)));
        t
    }

    /// Whether node n can take b again: Acquire is free while the owner is not active or is
    /// none, and otherwise needs a steal; a crash of the owner makes it not active, a fence none.
    fn may_acquire(&self, t: &St) -> bool {
        let fence = self.c.log_design == LogDesign::PerNodeLogSealed && t.fences < self.c.max_fences;
        t.steals < self.c.max_steals || t.crashes < self.c.max_crashes || fence || !t.is_steal()
    }

    /// Bounds on the log's length and the epoch: no run passes them, so a part that G-POS or
    /// G-EPOCH refuses at every value up to them can never land.
    fn max_len(&self) -> usize { 1 + self.c.calls.len() * (2 + 2 * self.c.call_tries as usize) }
    fn max_epoch(&self) -> u8 { 2 + self.c.max_crashes + self.c.max_steals + 2 * self.c.max_fences }

    /// Clears what no later step and no property can read, so that states differing only
    /// there are one state. README ("What the model forgets") gives the reader of each.
    pub fn forget(&self, t: &mut St) {
        let (len, epoch, tail) = (t.log.len(), t.epoch, self.c.log_design != LogDesign::PerNodeLogSealed);
        let (lmax, emax) = (self.max_len(), self.max_epoch());
        let never_pos = |p: u8| (len..=lmax).all(|l| !g_pos(p, l));
        let never_epoch = |e: u8| (epoch..=emax).all(|x| !g_epoch(e, x));
        // a part StoreReceive refuses for good; recoverTail takes only a part at the log's end
        t.wire.retain(|m| !matches!(*m, Msg::Append(_, e, p, _) if ((p as usize) < len && never_pos(p)) || (!tail && never_epoch(e))));
        let again = self.may_acquire(t);
        for x in t.nodes.iter_mut() {
            if x.role == Role::Follower {
                (x.view, x.epoch, x.leased) = (0, 0, false); // Acquire and Recover set them before any read
                if !again { (x.began, x.called, x.queried) = (vec![], vec![], vec![]); } // never Holder again
            }
            // a part at the log's end that G-EPOCH refuses for good never lands; Sync reads only its position
            if let Some((_, r)) = x.inflight.as_mut().filter(|(p, _)| never_epoch(x.epoch) && *p as usize >= len) {
                *r = Rec { epoch: x.epoch, key: Key::C(u8::MAX), op: Op::Create, by: r.by, leased: true };
            }
        }
        let lf = fold(self, &t.log);
        t.lf = Cache(std::sync::Arc::new(lf.clone()));
        if lf.calls.is_empty() { return; }
        // the call as each node will act on it: a Holder from its view, any other node from
        // the log, which Recover loads before the node becomes Holder
        let views: Vec<Option<Folded>> = t.nodes.iter().map(|x| {
            (x.role == Role::Holder && (x.view as usize) < len).then(|| fold(self, &t.log[..x.view as usize]))
        }).collect();
        for &(q, c) in &lf.calls {
            let late = !self.query_on() && c.ph == Phase::Failed && lf.seen(Key::Late(q)).is_none();
            let fin = c.ended() && !late;
            let mut vis = vec![c];
            vis.extend(views.iter().filter_map(|v| v.as_ref().and_then(|f| f.call(q))));
            let started = |j: u8| vis.iter().any(|v| v.ph == Phase::Started(j));
            let waiting = |j: u8| vis.iter().any(|v| v.waiting(j));
            let keep_done = !self.door() || (!fin && self.query_on() && self.decl(c.dest).query);
            let done = has(&t.done, &(c.dest, c.key));
            t.wire.retain(|m| match *m {
                Msg::CallAns(k, j, res) if k == c.key => started(j) || (late && res == Res::Answer),
                Msg::CallReq(_, k, j) if k == c.key => started(j) || late || (keep_done && !done),
                Msg::StatusReq(_, k, j) | Msg::StatusAns(k, j, _) if k == c.key => waiting(j),
                _ => true,
            });
            if !keep_done { t.done.retain(|x| x.1 != c.key); }
            // the evidence E-5 and E-6 read when a record of this call lands, which needs the log
            // at the attempt the record is for
            t.ans_ever.retain(|&(k, j)| k != c.key || c.ph == Phase::Started(j));
            t.done_ever.retain(|&(k, j)| k != c.key || c.waiting(j));
            t.status_sent.retain(|&(k, j)| k != c.key || (c.ph == Phase::Idle && c.tries == j));
            // E-4 reads a key's earlier send only while another can follow: a began entry for q
            if fin && !t.nodes.iter().any(|x| x.began.iter().any(|y| y.0 == q)) { t.amo_keys.retain(|k| *k != c.key); }
            for (i, x) in t.nodes.iter_mut().enumerate() {
                // views only grow, so once attempt j is past in v it stays past: the call ended, a
                // later attempt began, or attempt j ended
                let v = views[i].as_ref().and_then(|f| f.call(q)).unwrap_or(c);
                let past = |j: u8| v.ended() || v.tries > j || (v.tries == j && !matches!(v.ph, Phase::Started(_)));
                let dead: Vec<(Q, u8)> = x.began.iter().filter(|y| y.0 == q && past(y.1) && !g_begin(x, &v, q, y.1)).copied().collect();
                x.began.retain(|y| !dead.contains(y));
                x.called.retain(|y| y.0 != q || !past(y.1));
                // G-QUERY reads queried = j0 only while the call is idle at j0 with last unknown
                let spent = |j: u8| v.ended() || v.tries > j || (v.tries == j && v.ph == Phase::Idle && v.last != Some(Res::Unknown));
                x.queried.retain(|y| y.0 != q || !spent(y.1));
            }
        }
    }

    /// Nodes are interchangeable: rename them in an order read off the state. Any renaming
    /// is sound; a more canonical one only merges more states.
    pub fn canon(&self, mut s: St) -> St {
        let mut order: Vec<usize> = (0..s.nodes.len()).collect();
        order.sort_by(|&a, &b| {
            let (x, y) = (&s.nodes[a], &s.nodes[b]);
            (x.role, x.epoch, x.view, x.inflight, x.leased, &x.began, &x.called, &x.queried)
                .cmp(&(y.role, y.epoch, y.view, y.inflight, y.leased, &y.began, &y.called, &y.queried))
        });
        let mut nm = vec![0u8; order.len()];
        order.iter().enumerate().for_each(|(new, &old)| nm[old] = new as u8);
        if nm.iter().enumerate().all(|(i, &v)| i as u8 == v) { return s; }
        let rr = |r: Rec| Rec { by: nm[r.by as usize], ..r };
        s.nodes = order.iter().map(|&o| NodeSt { inflight: s.nodes[o].inflight.map(|(p, r)| (p, rr(r))), ..s.nodes[o].clone() }).collect();
        s.log = s.log.iter().map(|&r| rr(r)).collect();
        s.wire = s.wire.iter().map(|&m| if let Msg::Append(n, e, p, r) = m { Msg::Append(nm[n as usize], e, p, rr(r)) } else { m }).collect();
        s.wire.sort();
        s.owner = s.owner.map(|o| nm[o as usize]);
        s.grantee = s.grantee.iter().map(|g| g.map(|o| nm[o as usize])).collect();
        s
    }
}

pub fn blank() -> NodeSt {
    NodeSt { role: Role::Follower, epoch: 0, view: 0, inflight: None, leased: false, began: vec![], called: vec![], queried: vec![] }
}

impl Model for Calls {
    type State = St;
    type Action = Action;

    /// 3.9, or the cut (README): n0 Holder of b at epoch 1, leased, with Create(B) committed.
    fn init_states(&self) -> Vec<St> {
        let mut s = St {
            log: vec![], lf: Cache::default(), epoch: 0, owner: None, nodes: vec![blank(); self.c.nodes as usize], wire: vec![], done: vec![],
            grantee: vec![None], granted_at: vec![0], receipts: vec![], amo_keys: vec![],
            sent_twice: (vec![], false, false), status_sent: vec![], ans_ever: vec![], done_ever: vec![], bad: 0, ev: vec![],
            crashes: 0, steals: 0, fences: 0, drops: 0, lapses: 0,
        };
        if !self.c.start_empty {
            s.log.push(Rec { epoch: 1, key: Key::C(0), op: Op::Create, by: 0, leased: true });
            (s.epoch, s.owner, s.grantee, s.granted_at, s.receipts) = (1, Some(0), vec![None, Some(0)], vec![0, 0], vec![(Key::C(0), 0)]);
            s.nodes[0] = NodeSt { role: Role::Holder, epoch: 1, view: 1, leased: true, ..blank() };
        }
        s.lf = Cache(std::sync::Arc::new(fold(self, &s.log)));
        vec![s]
    }

    fn actions(&self, s: &St, out: &mut Vec<Action>) {
        let reqs = self.reqs.len() as u8;
        for n in 0..self.c.nodes {
            let x = &s.nodes[n as usize];
            out.extend((0..reqs).map(|i| Action::Request(n, i)));
            out.extend([Action::Sync(n), Action::Acquire(n), Action::Recover(n, None), Action::Reload(n), Action::Renew(n), Action::Lapse(n), Action::Crash(n)]);
            if x.role == Role::Recovering && self.c.log_design != LogDesign::PerNodeLogSealed {
                out.extend(s.wire.iter().filter(|m| matches!(m, Msg::Append(..))).map(|&m| Action::Recover(n, Some(m))));
            }
            if x.role != Role::Holder { continue; }
            for &(q, cs) in &self.vfold(s, n).calls {
                out.extend([Action::Begin(n, q), Action::Query(n, q), Action::QueryTimeout(n, q)]);
                if let Phase::Started(j) = cs.ph {
                    out.push(Action::SendCall(n, q, j));
                    out.extend([Res::Answer, Res::Transient, Res::Unknown].map(|res| Action::EndCall(n, q, j, res)));
                }
                for &m in &s.wire {
                    match m {
                        Msg::StatusAns(k, ..) if k == cs.key => out.push(Action::GotStatus(n, q, m)),
                        Msg::CallAns(k, _, Res::Answer) if k == cs.key && !self.query_on() => out.push(Action::LateAnswer(n, q, m)),
                        _ => {}
                    }
                }
            }
        }
        out.push(Action::Fence);
        for &m in &s.wire {
            match m {
                Msg::Append(..) => out.extend([Action::StoreReceive(m, true), Action::StoreReceive(m, false)]),
                Msg::CallReq(..) => out.extend([Res::Answer, Res::Unknown, Res::Transient].map(|h| Action::Perform(m, h))),
                Msg::StatusReq(..) => out.extend([Action::AnswerStatus(m, false), Action::AnswerStatus(m, true)]),
                _ => {}
            }
            out.push(Action::Drop(m));
        }
    }

    /// A step that changes nothing is a stutter, not a transition.
    fn next_state(&self, s: &St, a: Action) -> Option<St> {
        let mut t = self.step(s, a)?;
        crate::props::observe(self, s, &mut t);
        self.forget(&mut t);
        if t == *s { return None; }
        Some(if self.sym { self.canon(t) } else { t })
    }

    fn properties(&self) -> Vec<Property<Self>> {
        crate::props::properties(self)
    }
}
