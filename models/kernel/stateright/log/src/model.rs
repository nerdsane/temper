//! The log of one actor on the host as it is: protocol sections 3, 4.1, 4.2 and 4.9, under
//! FENCE = RecheckOwnerBeforeReply and NEW_OWNER_SNAPSHOT = BeforeFirstReply (2.2).
//!
//! The host runs one handler at a time on the actor's holder. A handler's write goes to the
//! store in the holder's own area, one area per epoch, and no store step looks at whose epoch
//! is current. The fence is the reply: a reply leaves only after the write is stored and a
//! fresh read of the epoch record finds the holder's own epoch. A new owner reads the
//! restore, stores it as a `Snap` that starts its own area, and serves only after that.
//!
//! README.md names what is left out, each with the reason. Each step's doc comment names
//! the protocol step it implements, and each named check (G-...) is marked where it is made.

use std::collections::BTreeSet;

pub type Node = u8;
pub type Epoch = u8;
pub type Key = u8;
/// A write's place in its epoch's area. The `Snap` fills spot 0.
pub type Spot = u8;

/// When a write reached the store, for the properties only (3.8's ghost state).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Landed {
    /// Its epoch was still the store's, or the write has not landed yet.
    WhileItsEpochWasCurrent,
    /// The epoch had moved on, and no later owner's `Snap` was stored yet.
    AfterTheEpochMovedOn,
    /// A later owner's `Snap` was already stored.
    AfterALaterSnap,
}

/// One client commit (3.2): its key, the area it was written to and the node that wrote it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Commit {
    pub key: Key,
    pub epoch: Epoch,
    pub spot: Spot,
    pub by: Node,
    pub landed: Landed,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Body {
    /// The new owner's first record, carrying the list it restored (4.9).
    Snap(Vec<Commit>),
    Write(Commit),
}

/// One write on its way to the store (3.5's `Append`, one part per append).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Part {
    pub epoch: Epoch,
    pub spot: Spot,
    pub body: Body,
}

/// `store.area[a][e]`: what one epoch's owner has stored.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Area {
    pub snap: Option<Vec<Commit>>,
    pub writes: Vec<Commit>,
}

impl Area {
    pub fn len(&self) -> usize {
        self.snap.is_some() as usize + self.writes.len()
    }
}

/// The store (3.3). The epoch record is one conditional write; the areas take any epoch's write.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Store {
    pub epoch: Epoch,
    pub owner: Option<Node>,
    pub areas: Vec<Area>,
}

impl Store {
    /// `restore(a)` (4.9): the list in the `Snap` that starts the highest epoch's area that
    /// starts with one, followed by the rest of that area.
    pub fn restore(&self) -> Vec<Commit> {
        for area in self.areas.iter().rev() {
            if let Some(list) = &area.snap {
                return list.iter().chain(&area.writes).copied().collect();
            }
        }
        vec![]
    }

    pub fn a_later_snap_is_stored(&self, epoch: Epoch) -> bool {
        self.areas[epoch as usize + 1..].iter().any(|area| area.snap.is_some())
    }

    fn holds(&self, part: &Part) -> bool {
        let area = &self.areas[part.epoch as usize];
        match &part.body {
            Body::Snap(list) => area.snap.as_ref() == Some(list),
            Body::Write(c) => area.writes.get(part.spot as usize - 1).is_some_and(|w| w.key == c.key && w.by == c.by),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    Follower,
    Recovering,
    Holder,
}

/// One node's memory of the actor (3.4). All of it is lost on a crash.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct NodeState {
    pub up: bool,
    pub role: Role,
    pub epoch: Epoch,
    pub view: Vec<Commit>,
    pub loaded: bool,
    /// The next spot of its own area. Only this node writes that area.
    pub next_spot: Spot,
    /// The one write whose reply has not been decided: one handler at a time.
    pub in_flight: Option<Part>,
}

/// What the run has shown so far, for the witnesses only (section 6).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Shown {
    pub reply_refused_for_a_stored_write: bool,
    pub repeat_answered_after_takeover: bool,
    pub replaced_holder_reloaded: bool,
    pub read_after_takeover: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Spent {
    pub crashes: u8,
    pub steals: u8,
    pub drops: u8,
    pub reads: u8,
    pub unloads: u8,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct State {
    pub store: Store,
    pub nodes: Vec<NodeState>,
    pub wire: BTreeSet<Part>,
    /// Every commit a client was told about, and every list a read returned (3.8's `answers`).
    pub receipts: BTreeSet<Commit>,
    pub read_answers: BTreeSet<Vec<Commit>>,
    /// `grantee[a][e]`, for SC-1.
    pub grantee: Vec<Option<Node>>,
    /// A read that missed a commit already answered: set once, read by a property.
    pub stale_read: bool,
    pub shown: Shown,
    pub spent: Spent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Step {
    Acquire(Node),
    Recover(Node),
    Recheck(Node),
    Sync(Node),
    Resend(Node),
    Request(Node, Key),
    Read(Node),
    Unload(Node),
    Load(Node),
    StoreReceive(Epoch, Spot),
    Drop(Epoch, Spot),
    Crash(Node),
    Restart(Node),
}

/// The size of one check (2.1).
#[derive(Clone, Debug)]
pub struct Size {
    pub name: String,
    pub nodes: u8,
    pub keys: u8,
    pub max_crashes: u8,
    pub max_steals: u8,
    pub max_drops: u8,
    pub max_reads: u8,
    pub max_unloads: u8,
}

pub struct LogModel {
    pub size: Size,
}

fn blank_node() -> NodeState {
    NodeState { up: true, role: Role::Follower, epoch: 0, view: vec![], loaded: false, next_spot: 0, in_flight: None }
}

/// Holder(n, a) with the actor loaded and no write in flight: the host's one handler is free.
pub fn serving(x: &NodeState) -> bool {
    x.up && x.role == Role::Holder && x.loaded && x.in_flight.is_none()
}

impl LogModel {
    /// Acquire(n, a), 4.1: one conditional write on the epoch record. G-BUMP: every takeover
    /// moves the epoch on, a node's own reclaim included (OPEN-1).
    fn acquire(&self, s: &State, n: Node) -> Option<State> {
        let x = &s.nodes[n as usize];
        if !x.up || (x.role != Role::Follower && x.epoch == s.store.epoch) {
            return None;
        }
        let steal = s.store.owner.is_some_and(|o| {
            let old = &s.nodes[o as usize];
            old.up && old.role != Role::Follower && old.epoch == s.store.epoch
        });
        if steal && s.spent.steals >= self.size.max_steals {
            return None;
        }
        let mut t = s.clone();
        t.spent.steals += steal as u8;
        t.store.epoch += 1;
        t.store.owner = Some(n);
        t.store.areas.push(Area::default());
        t.grantee.push(Some(n));
        t.nodes[n as usize] = NodeState { role: Role::Recovering, epoch: t.store.epoch, ..blank_node() };
        Some(t)
    }

    /// Recover(n, a), 4.1 with NEW_OWNER_SNAPSHOT = BeforeFirstReply. G-LOAD: the new owner reads
    /// `restore(a)` from the store after it won the epoch, then stages it as its `Snap`.
    fn recover(&self, s: &State, n: Node) -> Option<State> {
        let x = &s.nodes[n as usize];
        if !x.up || x.role != Role::Recovering || x.in_flight.is_some() || x.epoch != s.store.epoch {
            return None;
        }
        let mut t = s.clone();
        let list = s.store.restore();
        let part = Part { epoch: x.epoch, spot: 0, body: Body::Snap(list.clone()) };
        t.wire.insert(part.clone());
        let y = &mut t.nodes[n as usize];
        y.view = list;
        y.in_flight = Some(part);
        Some(t)
    }

    /// Recheck(n, a, p), 4.9: the recheck. G-RECHECK: the write is stored, and only now the
    /// node reads the epoch record and finds its own epoch. G-ACK: the reply names that record.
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
                t.receipts.insert(stored);
            }
        }
        Some(t)
    }

    /// Sync(n, a), 4.1: a node that reads the epoch record and finds another's steps down. A
    /// reply still waiting at the recheck is refused for good.
    fn sync(&self, s: &State, n: Node) -> Option<State> {
        let x = &s.nodes[n as usize];
        if !x.up || x.role == Role::Follower || x.epoch == s.store.epoch {
            return None;
        }
        let mut t = s.clone();
        if x.in_flight.as_ref().is_some_and(|part| s.store.holds(part)) {
            t.shown.reply_refused_for_a_stored_write = true;
        }
        t.nodes[n as usize] = NodeState { epoch: x.epoch, ..blank_node() };
        Some(t)
    }

    /// Sync's G-SETTLE, 4.1: a write of unknown fate is sent again, unchanged.
    fn resend(&self, s: &State, n: Node) -> Option<State> {
        let x = &s.nodes[n as usize];
        let part = x.in_flight.as_ref()?;
        if !x.up || part.epoch != s.store.epoch || s.wire.contains(part) || s.store.holds(part) {
            return None;
        }
        let mut t = s.clone();
        t.wire.insert(part.clone());
        Some(t)
    }

    /// Request(n, k, op, who), 4.1, one handler at a time. A key already in the view is a repeat
    /// and gets its first receipt, through the same recheck (G-DEDUP, G-FP). Any other key is staged.
    fn request(&self, s: &State, n: Node, key: Key) -> Option<State> {
        let x = &s.nodes[n as usize];
        if !serving(x) {
            return None;
        }
        let mut t = s.clone();
        if let Some(first) = x.view.iter().find(|c| c.key == key) {
            if x.epoch != s.store.epoch || s.receipts.contains(first) {
                return None;
            }
            t.receipts.insert(*first);
            t.shown.repeat_answered_after_takeover |= first.epoch < x.epoch;
            return Some(t);
        }
        let write = Commit { key, epoch: x.epoch, spot: x.next_spot, by: n, landed: Landed::WhileItsEpochWasCurrent };
        let part = Part { epoch: x.epoch, spot: x.next_spot, body: Body::Write(write) };
        t.wire.insert(part.clone());
        t.nodes[n as usize].in_flight = Some(part);
        Some(t)
    }

    /// A read, answered from the view and only through the recheck: the epoch is read after the view.
    fn read(&self, s: &State, n: Node) -> Option<State> {
        let x = &s.nodes[n as usize];
        if !serving(x) || x.epoch != s.store.epoch || s.spent.reads >= self.size.max_reads {
            return None;
        }
        let mut t = s.clone();
        t.spent.reads += 1;
        t.stale_read |= !s.receipts.iter().all(|c| x.view.contains(c));
        t.shown.read_after_takeover |= x.view.iter().any(|c| c.epoch < x.epoch);
        t.read_answers.insert(x.view.clone());
        Some(t)
    }

    /// Unload(n, a), 4.2: an idle actor leaves memory and its node stays holder.
    fn unload(&self, s: &State, n: Node) -> Option<State> {
        let x = &s.nodes[n as usize];
        if !serving(x) || s.spent.unloads >= self.size.max_unloads {
            return None;
        }
        let mut t = s.clone();
        t.spent.unloads += 1;
        t.nodes[n as usize].view = vec![];
        t.nodes[n as usize].loaded = false;
        Some(t)
    }

    /// Load(n, a), 4.2, with G-LOAD and no epoch check: a replaced holder may load a later
    /// owner's list, and may then serve from it only as far as the recheck lets it.
    fn load(&self, s: &State, n: Node) -> Option<State> {
        let x = &s.nodes[n as usize];
        if !x.up || x.role != Role::Holder || x.loaded {
            return None;
        }
        let mut t = s.clone();
        t.shown.replaced_holder_reloaded |= x.epoch != s.store.epoch;
        let y = &mut t.nodes[n as usize];
        y.view = s.store.restore();
        y.loaded = true;
        Some(t)
    }

    /// StoreReceive, 4.9: accepted when it fills its own area's next spot (G-POS), with no epoch
    /// check. The wire keeps no copy here, since G-POS refuses every copy of a stored part.
    fn store_receive(&self, s: &State, epoch: Epoch, spot: Spot) -> Option<State> {
        let part = s.wire.iter().find(|p| p.epoch == epoch && p.spot == spot)?;
        let area = &s.store.areas[epoch as usize];
        if area.len() != spot as usize {
            return None;
        }
        let mut t = s.clone();
        t.wire.remove(part);
        let landed = if s.store.a_later_snap_is_stored(epoch) {
            Landed::AfterALaterSnap
        } else if epoch != s.store.epoch {
            Landed::AfterTheEpochMovedOn
        } else {
            Landed::WhileItsEpochWasCurrent
        };
        let area = &mut t.store.areas[epoch as usize];
        match &part.body {
            Body::Snap(list) => area.snap = Some(list.clone()),
            Body::Write(c) => area.writes.push(Commit { landed, ..*c }),
        }
        Some(t)
    }

    /// Drop(m), 4.8: a write lost on the wire, or its reply lost: Recheck reads the store either way.
    fn drop_part(&self, s: &State, epoch: Epoch, spot: Spot) -> Option<State> {
        let part = s.wire.iter().find(|p| p.epoch == epoch && p.spot == spot)?;
        if s.spent.drops >= self.size.max_drops {
            return None;
        }
        let mut t = s.clone();
        t.spent.drops += 1;
        t.wire.remove(part);
        Some(t)
    }

    /// Crash(n), 4.8: memory goes; the store and the wire stay, so what n sent may still arrive.
    fn crash(&self, s: &State, n: Node) -> Option<State> {
        if !s.nodes[n as usize].up || s.spent.crashes >= self.size.max_crashes {
            return None;
        }
        let mut t = s.clone();
        t.spent.crashes += 1;
        t.nodes[n as usize] = NodeState { up: false, ..blank_node() };
        Some(t)
    }

    /// Restart(n), 4.8. A restarted node is a Follower: it reads nothing from its disk (G-LOAD).
    fn restart(&self, s: &State, n: Node) -> Option<State> {
        if s.nodes[n as usize].up {
            return None;
        }
        let mut t = s.clone();
        t.nodes[n as usize].up = true;
        Some(t)
    }
}

impl stateright::Model for LogModel {
    type State = State;
    type Action = Step;

    /// 3.9: an empty store, every node up and a Follower.
    fn init_states(&self) -> Vec<State> {
        vec![State {
            store: Store { epoch: 0, owner: None, areas: vec![Area::default()] },
            nodes: vec![blank_node(); self.size.nodes as usize],
            wire: BTreeSet::new(),
            receipts: BTreeSet::new(),
            read_answers: BTreeSet::new(),
            grantee: vec![None],
            stale_read: false,
            shown: Shown::default(),
            spent: Spent::default(),
        }]
    }

    fn actions(&self, s: &State, out: &mut Vec<Step>) {
        for n in 0..self.size.nodes {
            out.extend([Step::Acquire(n), Step::Recover(n), Step::Recheck(n), Step::Sync(n), Step::Resend(n)]);
            out.extend([Step::Read(n), Step::Unload(n), Step::Load(n), Step::Crash(n), Step::Restart(n)]);
            out.extend((0..self.size.keys).map(|k| Step::Request(n, k)));
        }
        for part in &s.wire {
            out.push(Step::StoreReceive(part.epoch, part.spot));
            out.push(Step::Drop(part.epoch, part.spot));
        }
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        match step {
            Step::Acquire(n) => self.acquire(s, n),
            Step::Recover(n) => self.recover(s, n),
            Step::Recheck(n) => self.recheck(s, n),
            Step::Sync(n) => self.sync(s, n),
            Step::Resend(n) => self.resend(s, n),
            Step::Request(n, k) => self.request(s, n, k),
            Step::Read(n) => self.read(s, n),
            Step::Unload(n) => self.unload(s, n),
            Step::Load(n) => self.load(s, n),
            Step::StoreReceive(e, p) => self.store_receive(s, e, p),
            Step::Drop(e, p) => self.drop_part(s, e, p),
            Step::Crash(n) => self.crash(s, n),
            Step::Restart(n) => self.restart(s, n),
        }
    }

    fn properties(&self) -> Vec<stateright::Property<Self>> {
        crate::props::all()
    }
}
