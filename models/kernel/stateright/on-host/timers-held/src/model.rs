//! The timers of one actor on the host as it is: protocol 3.1 and 3.2 (`live`, `next`), 4.1's
//! log, 4.2's StartFire, Unload and Load, under FENCE = RecheckOwnerBeforeReply and
//! NEW_OWNER_SNAPSHOT = BeforeFirstReply (2.2).
//!
//! The host runs one handler at a time. It keeps one timer row for the actor, set in the same
//! transaction as a commit to the commit's `next`, and delivers it at least once while it is
//! set, also on an unloaded actor. A delivery only wakes the handler: which arming fires is
//! decided by what the handler reads from the fold, so a repeat of any earlier row either does
//! what `Deliver` does or changes nothing, and needs no step of its own. A fire is one commit,
//! under the holder's own epoch, with the fence at the reply, as in the log model. A delivery
//! can fail, nothing of it applying; after that the host may give up, itself one commit.
//!
//! README.md names what is left out. Each step's doc comment names the protocol step it
//! implements, and each named check (G-...) is marked where it is made.
//!
//! timers-held, beside ../timers (C-11's default: new beside old), adds what the second plant round
//! found the model does not read (../../plant-round-2/RESULTS-2.md, on-host/timers): the ghost
//! `confirmed`, every write whose reply the gate released, set in Recheck where the confirmation
//! happens (TM-1); StoreReceive's G-POS, which its doc comment always named (TM-2). The property
//! side is in props.rs.

pub use host_store::{Epoch, Key, Node, Role, Spot};
use std::collections::BTreeSet;

/// A clock reading: true time plus a node's offset, so it can be below zero.
pub type Time = i8;
/// An arming's id (3.1): the position of the move that armed it in the restored list.
pub type ArmingId = u8;

/// The moves of this model (3.1, 3.2): an app's `Arm`, `Cancel` and a replace, which is a Cancel
/// and an Arm in one move, the kernel's `Fire` and the host's recorded give-up.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Move {
    Arm { due: Time },
    Cancel { arming: ArmingId },
    Replace { arming: ArmingId, due: Time },
    Fire { arming: ArmingId },
    GiveUp { arming: ArmingId },
}

/// One commit (3.2): `next` is the actor's next due time after this move. `at` is the holder's
/// clock, kept only on a fire or a give-up, since S-5 is all that reads it here. `late` is ghost:
/// the record reached the store after its epoch had moved on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Record {
    pub key: Option<Key>,
    pub action: Move,
    pub next: Option<Time>,
    pub at: Time,
    pub epoch: Epoch,
    pub spot: Spot,
    pub by: Node,
    pub late: bool,
}

/// `live` in `fold` (3.2): each live arming's id and due time, given the state before this move.
fn apply(live: &mut Vec<(ArmingId, Time)>, position: ArmingId, action: Move) {
    match action {
        Move::Arm { due } => live.push((position, due)),
        Move::Cancel { arming } | Move::Fire { arming } | Move::GiveUp { arming } => live.retain(|(id, _)| *id != arming),
        Move::Replace { arming, due } => {
            live.retain(|(id, _)| *id != arming);
            live.push((position, due));
        }
    }
}

pub fn fold(list: &[Record]) -> Vec<(ArmingId, Time)> {
    let mut live = vec![];
    for (position, record) in list.iter().enumerate() {
        apply(&mut live, position as ArmingId, record.action);
    }
    live
}

/// The due time of an arming that is live here, if it is.
fn due_of(live: &[(ArmingId, Time)], arming: ArmingId) -> Option<Time> {
    live.iter().find(|(id, _)| *id == arming).map(|(_, due)| *due)
}

pub type Body = host_store::Body<Record>;
pub type Part = host_store::Part<Record>;
pub type Area = host_store::Area<Record>;
pub type Store = host_store::Store<Record>;

impl host_store::Written for Record {
    fn is_same_write(&self, other: &Record) -> bool {
        self.action == other.action && self.by == other.by
    }
}

/// One node's memory (3.4). `timer` is the host's timer row as this node runs it: lost on a
/// crash, kept when the actor unloads. After a delivery fails the host may give up.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct NodeState {
    pub up: bool,
    pub role: Role,
    pub epoch: Epoch,
    pub view: Vec<Record>,
    pub loaded: bool,
    pub next_spot: Spot,
    pub in_flight: Option<Part>,
    pub timer: Option<Time>,
    pub a_delivery_failed: bool,
    pub offset: Time,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Spent {
    pub crashes: u8,
    pub steals: u8,
    pub unloads: u8,
    pub failures: u8,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct State {
    pub store: Store,
    pub nodes: Vec<NodeState>,
    pub wire: BTreeSet<Part>,
    /// True time (3.7).
    pub now: Time,
    pub spent: Spent,
    /// Ghost, for SC-5t only (TM-1): every write whose reply the reply gate released, as the store
    /// holds it. It is set in `recheck`, the one place a confirmation happens, and never read by a
    /// step. S-CLUSTER-05: "a change of holder never loses a confirmed move"; S-WORK-03: a live
    /// arming fires "through restarts ... failovers".
    pub confirmed: BTreeSet<Record>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Step {
    Acquire(Node),
    Recover(Node),
    Recheck(Node),
    Request(Node, Key),
    /// The host delivers the node's timer row and the handler fires this arming.
    Deliver(Node, ArmingId),
    DeliveryFails(Node),
    GiveUp(Node, ArmingId),
    Unload(Node),
    Load(Node),
    StoreReceive(Epoch, Spot),
    Crash(Node),
    Tick,
}

/// The size of one check (2.1). `requests[k]` is the client move sent under key k. `offsets[n]` is
/// node n's clock offset (3.7). `when_next_needed` sets TAKEOVER to its second value (2.2).
#[derive(Clone, Debug)]
pub struct Size {
    pub name: String,
    pub offsets: Vec<Time>,
    pub requests: Vec<Move>,
    pub max_crashes: u8,
    pub max_steals: u8,
    pub max_unloads: u8,
    pub max_failures: u8,
    /// Tick stops here: every due time is at most this minus the largest offset (L-3's bound in 5.3).
    pub last_time: Time,
    /// 2.1 and 5.3: client moves stop before the last tick, so a pending one cannot hide a lost wake.
    /// `--set CLIENTS_STOP=0` is the graph the comparison and the Quint port's first counts walked.
    pub clients_stop_before_the_last_tick: bool,
    pub when_next_needed: bool,
}

pub struct TimersModel {
    pub size: Size,
}

fn blank_node(offset: Time) -> NodeState {
    NodeState { up: true, role: Role::Follower, epoch: 0, view: vec![], loaded: false, next_spot: 0, in_flight: None, timer: None, a_delivery_failed: false, offset }
}

/// Holder(n, a) with the actor loaded and no write in flight: the host's one handler is free.
pub fn serving(x: &NodeState) -> bool {
    x.up && x.role == Role::Holder && x.loaded && x.in_flight.is_none()
}

pub fn clock(s: &State, x: &NodeState) -> Time {
    s.now + x.offset
}

/// True when the current owner is up and active, so taking the actor from it is a steal.
pub fn is_steal(s: &State) -> bool {
    s.store.owner.is_some_and(|o| {
        let old = &s.nodes[o as usize];
        old.up && old.role != Role::Follower && old.epoch == s.store.epoch
    })
}

impl TimersModel {
    /// stage(n, a, r), 4.1: builds the record against the view, sends it, and sets the timer row
    /// to the record's `next`, all in the handler's one transaction.
    fn stage(&self, s: &State, n: Node, key: Option<Key>, action: Move) -> State {
        let mut t = s.clone();
        let x = &mut t.nodes[n as usize];
        let ends_an_arming = matches!(action, Move::Fire { .. } | Move::GiveUp { .. });
        let at = if ends_an_arming { s.now + x.offset } else { 0 };
        let mut record = Record { key, action, next: None, at, epoch: x.epoch, spot: x.next_spot, by: n, late: false };
        let mut after = fold(&x.view);
        apply(&mut after, x.view.len() as ArmingId, action);
        record.next = after.iter().map(|(_, due)| *due).min(); // 3.2's `next`
        let part = Part { epoch: x.epoch, spot: x.next_spot, body: Body::Write(record) };
        x.in_flight = Some(part.clone());
        x.timer = record.next;
        x.a_delivery_failed &= !ends_an_arming;
        t.wire.insert(part);
        t
    }

    /// Acquire(n, a), 4.1: one conditional write on the epoch record (G-BUMP).
    fn acquire(&self, s: &State, n: Node) -> Option<State> {
        let x = &s.nodes[n as usize];
        let already_holds = x.role != Role::Follower && x.epoch == s.store.epoch;
        if !x.up || already_holds || (is_steal(s) && s.spent.steals >= self.size.max_steals) {
            return None;
        }
        let mut t = s.clone();
        t.spent.steals += is_steal(s) as u8;
        t.store.epoch += 1;
        t.store.owner = Some(n);
        t.store.areas.push(Area::default());
        t.nodes[n as usize] = NodeState { role: Role::Recovering, epoch: t.store.epoch, ..blank_node(x.offset) };
        Some(t)
    }

    /// Recover(n, a), 4.1 and OPEN-5: the new owner reads `restore(a)` after it won the epoch
    /// (G-LOAD), takes its next due time from the newest commit in it, and stages its `Snap`.
    fn recover(&self, s: &State, n: Node) -> Option<State> {
        let x = &s.nodes[n as usize];
        if !x.up || x.role != Role::Recovering || x.in_flight.is_some() || x.epoch != s.store.epoch {
            return None;
        }
        let mut t = s.clone();
        let list = s.store.restore();
        let part = Part { epoch: x.epoch, spot: 0, body: Body::Snap(list.clone()) };
        let y = &mut t.nodes[n as usize];
        y.timer = list.last().and_then(|newest| newest.next);
        y.view = list;
        y.in_flight = Some(part.clone());
        t.wire.insert(part);
        Some(t)
    }

    /// Recheck(n, a, p), 4.9: the reply gate. G-RECHECK: the record is stored, and only now the
    /// node reads the epoch record and finds its own epoch. A replaced holder's reply stays
    /// here for good, so this model needs no Sync: a step-down would change nothing later.
    fn recheck(&self, s: &State, n: Node) -> Option<State> {
        let x = &s.nodes[n as usize];
        let part = x.in_flight.as_ref()?;
        if !x.up || part.epoch != s.store.epoch || !s.store.holds(part) {
            return None;
        }
        let mut t = s.clone();
        let y = &mut t.nodes[n as usize];
        y.next_spot += 1;
        y.in_flight = None;
        match part.body {
            Body::Snap(_) => {
                y.role = Role::Holder;
                y.loaded = true;
            }
            Body::Write(_) => {
                let stored = s.store.areas[part.epoch as usize].writes[part.spot as usize - 1];
                y.view.push(stored);
                t.confirmed.insert(stored); // the ghost of the truth: this reply is released now
            }
        }
        Some(t)
    }

    /// Request(n, k, op, who), 4.1: `Arm`, `Cancel(i)` or a replace. G-DEDUP: its key is not in the
    /// fold. `Cancel` and a replace need i live, and a refused client move commits nothing. Client
    /// moves stop before the last tick (2.1), so L-3q sees a state at rest.
    fn request(&self, s: &State, n: Node, key: Key) -> Option<State> {
        let x = &s.nodes[n as usize];
        if !serving(x) || (self.size.clients_stop_before_the_last_tick && s.now >= self.size.last_time) {
            return None;
        }
        let action = self.size.requests[key as usize];
        if x.view.iter().any(|record| record.key == Some(key)) {
            return None;
        }
        if let Move::Cancel { arming } | Move::Replace { arming, .. } = action {
            due_of(&fold(&x.view), arming)?;
        }
        Some(self.stage(s, n, Some(key), action))
    }

    /// The node serves, its timer row has come due, and this arming is live in the fold (G-LIVE)
    /// and due on the node's own clock (G-DUE).
    fn is_deliverable(&self, s: &State, x: &NodeState, arming: ArmingId) -> bool {
        let now = clock(s, x);
        serving(x) && x.timer.is_some_and(|row| now >= row) && due_of(&fold(&x.view), arming).is_some_and(|due| now >= due)
    }

    /// StartFire(n, a, j), 4.2, run by a delivered timer.
    fn deliver(&self, s: &State, n: Node, arming: ArmingId) -> Option<State> {
        self.is_deliverable(s, &s.nodes[n as usize], arming).then(|| self.stage(s, n, None, Move::Fire { arming }))
    }

    /// The seam's "a give-up is recorded": after a failed delivery the host may stop delivering.
    /// The record and the change of the row are one commit, which consumes the arming.
    fn give_up(&self, s: &State, n: Node, arming: ArmingId) -> Option<State> {
        let x = &s.nodes[n as usize];
        (x.a_delivery_failed && self.is_deliverable(s, x, arming)).then(|| self.stage(s, n, None, Move::GiveUp { arming }))
    }

    /// A delivery whose handler fails: nothing applies, and the row stays set (the seam's
    /// all-or-nothing). It counts as a fault, as a crash before the commit does (FIRE_FAILS' row).
    fn delivery_fails(&self, s: &State, n: Node) -> Option<State> {
        let x = &s.nodes[n as usize];
        if !serving(x) || !x.timer.is_some_and(|row| clock(s, x) >= row) || s.spent.failures >= self.size.max_failures {
            return None;
        }
        let mut t = s.clone();
        t.spent.failures += 1;
        t.nodes[n as usize].a_delivery_failed = true;
        Some(t)
    }

    /// Unload(n, a), 4.2, G-WAKE: an idle actor leaves memory. Its node stays holder and the host
    /// keeps its timer row.
    fn unload(&self, s: &State, n: Node) -> Option<State> {
        if !serving(&s.nodes[n as usize]) || s.spent.unloads >= self.size.max_unloads {
            return None;
        }
        let mut t = s.clone();
        t.spent.unloads += 1;
        t.nodes[n as usize].view = vec![];
        t.nodes[n as usize].loaded = false;
        Some(t)
    }

    /// Load(n, a), 4.2, G-LOAD: on a request, or when the actor is due.
    fn load(&self, s: &State, n: Node) -> Option<State> {
        let x = &s.nodes[n as usize];
        if !x.up || x.role != Role::Holder || x.loaded {
            return None;
        }
        let mut t = s.clone();
        t.nodes[n as usize].view = s.store.restore();
        t.nodes[n as usize].loaded = true;
        Some(t)
    }

    /// StoreReceive, 4.9: accepted at its own area's next spot (G-POS), with no epoch check. A
    /// write may wait on the wire for any number of steps; the log model covers its loss.
    /// ../timers named G-POS here and did not check it (TM-2); this is the log model's check. With
    /// one write in flight per holder it refuses nothing, so no size's count moves; a plant of the
    /// host's one handler at a time now has a bounded space.
    fn store_receive(&self, s: &State, epoch: Epoch, spot: Spot) -> Option<State> {
        let part = s.wire.iter().find(|p| p.epoch == epoch && p.spot == spot)?;
        if s.store.areas[epoch as usize].len() != spot as usize {
            return None; // G-POS
        }
        let mut t = s.clone();
        t.wire.remove(part);
        let area = &mut t.store.areas[epoch as usize];
        match &part.body {
            Body::Snap(list) => area.snap = Some(list.clone()),
            Body::Write(record) => area.writes.push(Record { late: epoch != s.store.epoch, ..*record }),
        }
        Some(t)
    }

    /// Crash(n), 4.8: memory and the timer row go, for good here. The store and the wire stay.
    fn crash(&self, s: &State, n: Node) -> Option<State> {
        let x = &s.nodes[n as usize];
        if !x.up || s.spent.crashes >= self.size.max_crashes {
            return None;
        }
        let mut t = s.clone();
        t.spent.crashes += 1;
        t.nodes[n as usize] = NodeState { up: false, ..blank_node(x.offset) };
        Some(t)
    }

    /// Tick, 4.1.
    fn tick(&self, s: &State) -> Option<State> {
        (s.now < self.size.last_time).then(|| State { now: s.now + 1, ..s.clone() })
    }
}

impl stateright::Model for TimersModel {
    type State = State;
    type Action = Step;

    /// 3.9: an empty store and every node up and a Follower, at the offsets its size names.
    fn init_states(&self) -> Vec<State> {
        vec![State {
            store: Store { epoch: 0, owner: None, areas: vec![Area::default()] },
            nodes: self.size.offsets.iter().map(|offset| blank_node(*offset)).collect(),
            wire: BTreeSet::new(),
            now: 0,
            spent: Spent::default(),
            confirmed: BTreeSet::new(),
        }]
    }

    fn actions(&self, s: &State, out: &mut Vec<Step>) {
        for n in 0..s.nodes.len() as Node {
            out.extend([Step::Acquire(n), Step::Recover(n), Step::Recheck(n)]);
            out.extend([Step::DeliveryFails(n), Step::Unload(n), Step::Load(n), Step::Crash(n)]);
            out.extend((0..self.size.requests.len() as Key).map(|k| Step::Request(n, k)));
            for (arming, _) in fold(&s.nodes[n as usize].view) {
                out.extend([Step::Deliver(n, arming), Step::GiveUp(n, arming)]);
            }
        }
        out.extend(s.wire.iter().map(|part| Step::StoreReceive(part.epoch, part.spot)));
        out.push(Step::Tick);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        match step {
            Step::Acquire(n) => self.acquire(s, n),
            Step::Recover(n) => self.recover(s, n),
            Step::Recheck(n) => self.recheck(s, n),
            Step::Request(n, k) => self.request(s, n, k),
            Step::Deliver(n, j) => self.deliver(s, n, j),
            Step::DeliveryFails(n) => self.delivery_fails(s, n),
            Step::GiveUp(n, j) => self.give_up(s, n, j),
            Step::Unload(n) => self.unload(s, n),
            Step::Load(n) => self.load(s, n),
            Step::StoreReceive(e, p) => self.store_receive(s, e, p),
            Step::Crash(n) => self.crash(s, n),
            Step::Tick => self.tick(s),
        }
    }

    fn properties(&self) -> Vec<stateright::Property<Self>> {
        crate::props::all()
    }
}
