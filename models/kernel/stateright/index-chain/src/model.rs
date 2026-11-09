//! The app's index actor and the hash chain, as S-READ-04, S-LOG-03 and S-LOG-07 state them.
//!
//! Each actor's log is a list of entries, with what is confirmed and what is compacted marked on it. All an
//! actor's state, its outbox of feeds included, is a fold of that list, so a restored commit still holds its
//! feed. The one index actor is a log too, and what it serves is a fold of its entries.
//!
//! A read and an anchor are pure functions of the state, so neither can append to any log. Tampering is
//! not a step either: `props.rs` tries every tampering on every state's log.

use stateright::{Model, Property};
use std::collections::{BTreeMap, BTreeSet};
use std::hash::{DefaultHasher, Hash, Hasher};

pub type Actor = usize;
pub type Pos = u8;
pub type Rec = u8;
pub type Head = u64;

/// What the one deploy's converter makes of a value stored in shape 1.
pub fn convert(value: u8) -> u8 {
    value + 10
}

/// One rule of the design, each removable with `--without`, and what `RULES` calls it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rule {
    Confirmed,
    Order,
    Position,
    Tombstone,
    Newest,
    Fresh,
    FreshMerges,
    OutcomeNoFeed,
    OwnWake,
    HeadMoved,
    ReadGate,
    PerActor,
    Map,
    Fill,
    ChainPrev,
    AnchorAll,
    PrevInRead,
    SealedChain,
}

pub const RULES: &[(&str, Rule)] = &[
    ("G-CONFIRMED", Rule::Confirmed),
    ("G-ORDER", Rule::Order),
    ("G-POSITION", Rule::Position),
    ("G-TOMBSTONE", Rule::Tombstone),
    ("G-NEWEST", Rule::Newest),
    ("G-FRESH", Rule::Fresh),
    ("G-FRESH-MERGES", Rule::FreshMerges),
    ("G-OUTCOME-NO-FEED", Rule::OutcomeNoFeed),
    ("G-OWN-WAKE", Rule::OwnWake),
    ("G-HEAD-MOVED", Rule::HeadMoved),
    ("G-READ-GATE", Rule::ReadGate),
    ("G-PER-ACTOR", Rule::PerActor),
    ("G-MAP", Rule::Map),
    ("G-FILL", Rule::Fill),
    ("G-CHAIN-PREV", Rule::ChainPrev),
    ("G-ANCHOR-ALL", Rule::AnchorAll),
    ("G-PREV-IN-READ", Rule::PrevInRead),
    ("G-SEALED-CHAIN", Rule::SealedChain),
];

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub enum Op {
    Set(u8),
    Delete,
    Arm(u8),
    Fire,
    Nop,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// One record or one entity group, which feeds whole rows.
    Records,
    /// A control or registry actor, which feeds only its head.
    HeadOnly,
    /// The index actor, which feeds nothing.
    Index,
}

#[derive(Clone, Debug)]
pub struct ActorSpec {
    pub kind: Kind,
    pub records: Vec<Rec>,
    /// What clients ask of this actor, in order. A move lost with a tail stays lost, so the next one fills
    /// its position.
    pub work: Vec<(Rec, Op)>,
}

#[derive(Clone, Debug)]
pub struct Size {
    pub name: String,
    pub actors: Vec<ActorSpec>,
    pub losses: u8,
    pub unknowns: u8,
    pub periods: u8,
    pub deploys: u8,
    pub fill_fails: u8,
    pub compactions: u8,
    pub erases: u8,
    /// Whether to try every tampering on every state, which costs far more than all else and rests on no interleaving.
    pub tamper: bool,
    /// No log grows past this, so a run whose feeds never end stops here, with its outbox not empty.
    pub cap: usize,
    pub without: Vec<Rule>,
}

/// A record's whole row at one position of its actor's log, as the index holds it.
#[derive(Clone, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub struct Row {
    pub pos: Pos,
    pub value: Option<u8>,
    pub shape: u8,
    pub due: Option<u8>,
    pub head: Head,
}

/// A reliable message to the index actor. Its id is the position of the newest commit it reflects, so
/// the id and `head` together are the head it feeds.
#[derive(Clone, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub struct Feed {
    pub id: Pos,
    pub head: Head,
    pub rows: BTreeMap<Rec, Row>,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub enum Body {
    Move {
        rec: Rec,
        op: Op,
        shape: u8,
    },
    /// A record's own conversion after a deploy, made before its next move or by the background pass.
    Convert {
        rec: Rec,
    },
    /// A control or registry actor's own commit: a deploy, a grant, a claim.
    Real,
    /// The commit that holds a control or registry actor's period's head feed.
    HeadFeed,
    /// The commit that only journals a feed's outcome.
    Outcome {
        id: Pos,
        known: bool,
    },
    /// The index actor's decision on a feed.
    Applied {
        from: Actor,
        feed: Feed,
    },
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct Entry {
    pub prev: Head,
    pub sealed: u64,
    pub body: Body,
}

/// What an owner's read of a range returns for one commit: its sealed bytes and its previous hash.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Link {
    pub prev: Head,
    pub sealed: u64,
    pub personal: bool,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq, Default)]
pub struct Log {
    pub entries: Vec<Entry>,
    pub confirmed: Pos,
    pub base: Pos,
    pub next: u8,
}

impl Log {
    pub fn tail_empty(&self) -> bool {
        self.entries.len() == self.confirmed as usize
    }
    pub fn confirmed_entries(&self) -> &[Entry] {
        &self.entries[..self.confirmed as usize]
    }
}

/// A newly declared index, being filled by the background pass.
#[derive(Clone, Debug, Hash, PartialEq, Eq, Default)]
pub struct Fill {
    pub covered: BTreeSet<Rec>,
    pub filled: bool,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct State {
    /// One per actor, the index actor's last.
    pub logs: Vec<Log>,
    /// Every copy ever sent stays here, so a copy can land late, twice or never.
    pub wire: BTreeSet<(Actor, Feed)>,
    pub version: u8,
    pub fill: Option<Fill>,
    pub erased: bool,
    pub losses: u8,
    pub unknowns: u8,
    pub periods: u8,
    pub deploys: u8,
    pub fill_fails: u8,
    pub compactions: u8,
    pub erases: u8,
    /// The newest position any read could have seen, per record and per actor: S-LOG-03's forward check.
    pub floor_rows: BTreeMap<Rec, Pos>,
    pub floor_heads: BTreeMap<Actor, Pos>,
    pub went_back: bool,
    /// The position a lost tail freed, for its witness.
    pub lost: Option<(Actor, Pos)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Move(Actor),
    Confirm(Actor),
    LoseTail(Actor),
    Deliver(Actor, Pos),
    Receive(Actor, Pos),
    Reply(Actor, Pos),
    EndUnknown(Actor),
    Tick(Actor),
    Compact(Actor),
    Erase,
    Deploy,
    Convert(Rec),
    FillOne(Rec),
    FillDone,
    FillFail,
}

/// The fields of the records of one actor, and its next due time, leaving out the wake-ups behind its feeds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Content {
    pub records: BTreeMap<Rec, (Option<u8>, u8)>,
    pub due: Option<u8>,
}

impl Content {
    pub fn apply(&mut self, body: &Body) {
        match *body {
            Body::Move { rec, op, shape } => match op {
                Op::Set(value) => {
                    self.records.insert(rec, (Some(value), shape));
                }
                Op::Delete => {
                    if let Some(row) = self.records.get_mut(&rec) {
                        row.0 = None;
                    }
                }
                Op::Arm(at) => self.due = Some(at),
                Op::Fire => self.due = None,
                Op::Nop => {}
            },
            Body::Convert { rec } => {
                if let Some((Some(value), shape)) = self.records.get_mut(&rec) {
                    *value = convert(*value);
                    *shape = 2;
                }
            }
            _ => {}
        }
    }

    /// What a row at this point must hold: value, shape and due time.
    pub fn row(&self, rec: Rec) -> Option<(Option<u8>, u8, Option<u8>)> {
        self.records.get(&rec).map(|&(value, shape)| (value, shape, self.due))
    }

    /// What a read of this record finds here. A deleted record and one never made read the same.
    pub fn live(&self, rec: Rec) -> Option<(Option<u8>, u8, Option<u8>)> {
        self.row(rec).filter(|row| row.0.is_some())
    }
}

impl Row {
    pub fn shown(&self) -> (Option<u8>, u8, Option<u8>) {
        (self.value, self.shape, self.due)
    }
}

impl Served {
    /// What a read of this record finds in the index.
    pub fn live(&self, rec: Rec) -> Option<(Option<u8>, u8, Option<u8>)> {
        self.rows.get(&rec).filter(|row| row.value.is_some()).map(Row::shown)
    }
}

/// An actor's feeds, as its log gives them.
#[derive(Clone, Debug, Default)]
pub struct Outbox {
    /// The one feed that may be sent. The next is sent only once this one has an outcome in the log.
    pub pending: Option<Feed>,
    /// What waits behind it, always merged into one feed.
    pub waiting: Option<Feed>,
    pub feeds_made: u8,
    pub merged: bool,
    /// Whether a commit other than a feed's own has moved the head since the last head feed.
    pub head_moved: bool,
    pub moved_at_all: bool,
}

/// What the index actor serves: the fold of its entries.
#[derive(Clone, Debug, Default)]
pub struct Served {
    pub rows: BTreeMap<Rec, Row>,
    /// The newest head each actor has fed, and at what position. Each row's actor's newest feed.
    pub heads: BTreeMap<Actor, (Pos, Head)>,
    pub seen: BTreeSet<(Actor, Pos)>,
    pub stale_copy_met: bool,
}

/// How root may change a log it can reach, where `Relink` means root also rewrites every later previous hash.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tamper {
    EditInPlace(Pos),
    EditAndRelink(Pos),
    Remove(Pos),
    Swap(Pos),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Verdict {
    Holds,
    /// The link after this position does not name its hash.
    BrokenAt(Pos),
    /// A kept head at this position differs.
    HeadDiffersAt(Pos),
    /// The log is shorter than this kept head's position.
    Shorter(Pos),
}

/// A commit's sealed bytes, which name its position, so no two commits of a log are the same bytes.
fn seal(pos: usize, body: &Body) -> u64 {
    let mut hasher = DefaultHasher::new();
    (pos, body).hash(&mut hasher);
    hasher.finish()
}

fn mix(prev: Head, sealed: u64) -> Head {
    (prev ^ sealed)
        .wrapping_mul(0x100000001b3)
        .rotate_left(29)
        .wrapping_add(sealed)
}

const FORGED: u64 = 0x5a5a_0f0f;
const PLAINTEXT_GONE: u64 = 0xe7a5;

pub struct IndexModel {
    pub size: Size,
}

impl IndexModel {
    pub fn on(&self, rule: Rule) -> bool {
        !self.size.without.contains(&rule)
    }

    pub fn index(&self) -> Actor {
        self.size.actors.len()
    }

    pub fn kind(&self, a: Actor) -> Kind {
        self.size.actors.get(a).map_or(Kind::Index, |spec| spec.kind)
    }

    pub fn owner(&self, rec: Rec) -> Actor {
        self.size
            .actors
            .iter()
            .position(|spec| spec.records.contains(&rec))
            .expect("a record has an actor")
    }

    pub fn records(&self) -> impl Iterator<Item = Rec> + '_ {
        self.size.actors.iter().flat_map(|spec| spec.records.iter().copied())
    }

    pub fn head_of(&self, e: &Entry) -> Head {
        mix(if self.on(Rule::ChainPrev) { e.prev } else { 0 }, e.sealed)
    }

    pub fn head_at(&self, log: &Log, pos: Pos) -> Head {
        if pos == 0 {
            0
        } else {
            self.head_of(&log.entries[pos as usize - 1])
        }
    }

    /// The actor's fields at the end of these entries, with no feeds worked out.
    pub fn content(entries: &[Entry]) -> Content {
        let mut content = Content::default();
        for e in entries {
            content.apply(&e.body);
        }
        content
    }

    /// An actor's fields and feeds at the end of these entries.
    pub fn fold(&self, a: Actor, entries: &[Entry]) -> (Content, Outbox) {
        let kind = self.kind(a);
        let (mut content, mut out) = (Content::default(), Outbox::default());
        for (i, e) in entries.iter().enumerate() {
            let pos = i as Pos + 1;
            let head = self.head_of(e);
            let before = content.clone();
            content.apply(&e.body);

            // The records this commit feeds, if it feeds at all. `merge_now` is a fresh feed, which goes with
            // what was waiting, since that has not been sent either.
            let mut feed: Option<Vec<Rec>> = None;
            let mut merge_now = false;
            match e.body {
                Body::Outcome { id, known } => {
                    let ended = out.end(id);
                    if let Some(ended) = ended {
                        let records = ended.rows.keys().copied().collect();
                        if !known && self.on(Rule::Fresh) {
                            feed = Some(records);
                            merge_now = self.on(Rule::FreshMerges);
                        } else if known && !self.on(Rule::OutcomeNoFeed) {
                            feed = Some(records);
                        } else if !self.on(Rule::OwnWake) && out.pending.is_none() {
                            // Dropping the wake-up behind this feed changes the next due time.
                            feed = Some(content.records.keys().copied().collect());
                        }
                    }
                }
                Body::HeadFeed => {
                    feed = Some(vec![]);
                    out.head_moved = false;
                    out.moved_at_all = false;
                }
                Body::Real => out.head_moved = true,
                _ if kind == Kind::Records => {
                    if before.due != content.due {
                        feed = Some(content.records.keys().copied().collect());
                    } else {
                        let changed: Vec<Rec> = content
                            .records
                            .iter()
                            .filter(|(rec, row)| before.records.get(rec) != Some(row))
                            .map(|(rec, _)| *rec)
                            .collect();
                        if !changed.is_empty() {
                            feed = Some(changed);
                        }
                    }
                }
                _ => {}
            }
            if !matches!(e.body, Body::HeadFeed) {
                out.moved_at_all = true;
            }

            if let Some(records) = feed {
                out.feeds_made += 1;
                let row = |rec: &Rec| {
                    let &(value, shape) = content.records.get(rec).expect("a row of a record");
                    (
                        *rec,
                        Row {
                            pos,
                            value,
                            shape,
                            due: content.due,
                            head,
                        },
                    )
                };
                let new = Feed {
                    id: pos,
                    head,
                    rows: records.iter().map(row).collect(),
                };
                self.enqueue(&mut out, new, merge_now);
            }
        }
        (content, out)
    }

    fn enqueue(&self, out: &mut Outbox, new: Feed, merge_now: bool) {
        let keep_oldest = !self.on(Rule::Newest);
        let merge = |into: &mut Feed, new: Feed| {
            for (rec, row) in new.rows {
                if !(keep_oldest && into.rows.contains_key(&rec)) {
                    into.rows.insert(rec, row);
                }
            }
            into.id = new.id;
            into.head = new.head;
        };
        match (&mut out.pending, &mut out.waiting) {
            (None, _) => out.pending = Some(new),
            (Some(pending), _) if merge_now => {
                merge(pending, new);
                out.merged = true;
            }
            (Some(_), None) => out.waiting = Some(new),
            (Some(_), Some(waiting)) => {
                merge(waiting, new);
                out.merged = true;
            }
        }
    }

    /// What the index actor's entries give.
    pub fn served_of(&self, entries: &[Entry]) -> Served {
        let mut served = Served::default();
        for e in entries {
            let Body::Applied { from, feed } = &e.body else {
                continue;
            };
            served.seen.insert((*from, feed.id));
            for (rec, row) in &feed.rows {
                let newer = served.rows.get(rec).is_none_or(|old| old.pos < row.pos);
                served.stale_copy_met |= !newer;
                if newer || !self.on(Rule::Position) {
                    if row.value.is_none() && !self.on(Rule::Tombstone) {
                        served.rows.remove(rec);
                    } else {
                        served.rows.insert(*rec, row.clone());
                    }
                }
            }
            let newer = served.heads.get(from).is_none_or(|old| old.0 < feed.id);
            if newer || !self.on(Rule::Position) {
                served.heads.insert(*from, (feed.id, feed.head));
            }
        }
        served
    }

    /// What a read sees: only what is confirmed, since a reply waits until everything its handler read is durable.
    pub fn served(&self, s: &State) -> Served {
        let log = &s.logs[self.index()];
        self.served_of(if self.on(Rule::ReadGate) {
            log.confirmed_entries()
        } else {
            &log.entries
        })
    }

    /// Whether a read naming this minimum position for this actor is answered, not given a typed retryable
    /// outcome. It asks of the actor's newest feed and not of each row: a record of a group that did not change
    /// keeps its older position, and is that actor's state at that feed's position.
    pub fn answers_min(&self, served: &Served, a: Actor, min: Pos) -> bool {
        if self.on(Rule::PerActor) {
            served.heads.get(&a).is_some_and(|head| head.0 >= min)
        } else {
            served.heads.values().any(|head| head.0 >= min)
        }
    }

    /// The value a row is read as under the served version, as its converters map it.
    pub fn read_as(version: u8, value: Option<u8>, shape: u8) -> Option<u8> {
        if shape < version { value.map(convert) } else { value }
    }

    /// The records a list filtering on this value holds. It is what a list does, not a reference to compare with.
    pub fn list(&self, s: &State, served: &Served, wanted: u8) -> BTreeSet<Rec> {
        let seen_as = |row: &Row| {
            if self.on(Rule::Map) {
                Self::read_as(s.version, row.value, row.shape)
            } else {
                row.value
            }
        };
        served
            .rows
            .iter()
            .filter(|(_, row)| seen_as(row) == Some(wanted))
            .map(|(rec, _)| *rec)
            .collect()
    }

    /// The anchor as it is built now: each head the feeds carried, and the index actor's own as read now.
    pub fn anchor(&self, s: &State, served: &Served) -> BTreeMap<Actor, (Pos, Head)> {
        let mut anchor = served.heads.clone();
        if !self.on(Rule::AnchorAll) {
            anchor.retain(|a, _| self.kind(*a) != Kind::HeadOnly);
        }
        let index = &s.logs[self.index()];
        let at = if self.on(Rule::ReadGate) {
            index.confirmed
        } else {
            index.entries.len() as Pos
        };
        anchor.insert(self.index(), (at, self.head_at(index, at)));
        anchor
    }

    pub fn links(&self, log: &Log) -> Vec<Link> {
        let entry = |e: &Entry| Link {
            prev: e.prev,
            sealed: e.sealed,
            personal: matches!(e.body, Body::Move { .. }),
        };
        log.confirmed_entries().iter().map(entry).collect()
    }

    fn link_head(&self, link: &Link) -> Head {
        mix(if self.on(Rule::ChainPrev) { link.prev } else { 0 }, link.sealed)
    }

    /// These links after root has changed them, or None if the change changes nothing.
    pub fn tampered(&self, links: &[Link], tamper: Tamper) -> Option<Vec<Link>> {
        let mut links = links.to_vec();
        let from = match tamper {
            Tamper::EditInPlace(p) => {
                links[p as usize - 1].sealed ^= FORGED;
                return Some(links);
            }
            Tamper::EditAndRelink(p) => {
                links[p as usize - 1].sealed ^= FORGED;
                p as usize
            }
            Tamper::Remove(p) => {
                links.remove(p as usize - 1);
                p as usize
            }
            Tamper::Swap(p) => {
                let p = p as usize;
                if p >= links.len() || links[p - 1].sealed == links[p].sealed {
                    return None;
                }
                links.swap(p - 1, p);
                p
            }
        };
        for i in from - 1..links.len() {
            links[i].prev = if i == 0 { 0 } else { self.link_head(&links[i - 1]) };
        }
        Some(links)
    }

    /// An owner's tool: it walks what the range read returns from the first commit left in the log, and
    /// compares with the heads it kept.
    pub fn verify(&self, links: &[Link], base: Pos, erased: bool, kept: &[(Pos, Head)]) -> Verdict {
        let retained = links.get(base as usize..).unwrap_or(&[]);
        let mut hash = match retained.first() {
            Some(first) if self.on(Rule::PrevInRead) => first.prev,
            _ => 0,
        };
        for (i, link) in retained.iter().enumerate() {
            let pos = base + i as Pos + 1;
            if link.prev != hash {
                return Verdict::BrokenAt(pos - 1);
            }
            let plaintext_gone = erased && link.personal && !self.on(Rule::SealedChain);
            let sealed = if plaintext_gone {
                link.sealed ^ PLAINTEXT_GONE
            } else {
                link.sealed
            };
            hash = mix(if self.on(Rule::ChainPrev) { link.prev } else { 0 }, sealed);
            if kept.iter().any(|&(at, head)| at == pos && head != hash) {
                return Verdict::HeadDiffersAt(pos);
            }
        }
        match kept.iter().find(|&&(at, _)| at as usize > links.len()) {
            Some(&(at, _)) => Verdict::Shorter(at),
            None => Verdict::Holds,
        }
    }

    fn stage(&self, s: &mut State, a: Actor, body: Body) {
        let log = &mut s.logs[a];
        let prev = log.entries.last().map_or(0, |e| self.head_of(e));
        log.entries.push(Entry {
            prev,
            sealed: seal(log.entries.len() + 1, &body),
            body,
        });
    }

    fn can_commit(&self, s: &State, a: Actor) -> bool {
        let log = &s.logs[a];
        log.tail_empty() && (a == self.index() || log.entries.len() < self.size.cap)
    }

    /// The feed with this id that may be sent or may end now.
    fn outstanding(&self, out: Outbox, id: Pos) -> Option<Feed> {
        let waiting = out.waiting.filter(|_| !self.on(Rule::Order));
        out.pending
            .filter(|feed| feed.id == id)
            .or(waiting.filter(|feed| feed.id == id))
    }

    fn note_floors(&self, t: &mut State) {
        let served = self.served(t);
        for (rec, row) in &served.rows {
            let floor = t.floor_rows.entry(*rec).or_insert(0);
            t.went_back |= row.pos < *floor;
            *floor = row.pos.max(*floor);
        }
        for (a, (pos, _)) in &served.heads {
            let floor = t.floor_heads.entry(*a).or_insert(0);
            t.went_back |= *pos < *floor;
            *floor = (*pos).max(*floor);
        }
    }

    /// Nothing left to do. Tails and clients come first, since this runs on every state.
    pub fn at_rest(&self, s: &State) -> bool {
        let quick = |a: Actor, log: &Log| {
            log.tail_empty()
                && self
                    .size
                    .actors
                    .get(a)
                    .is_none_or(|spec| log.next as usize == spec.work.len())
        };
        if !s.logs.iter().enumerate().all(|(a, log)| quick(a, log)) {
            return false;
        }
        let mut steps = vec![];
        self.actions(s, &mut steps);
        steps.into_iter().all(|step| self.next_state(s, step).is_none())
    }
}

impl Model for IndexModel {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State {
            logs: vec![Log::default(); self.size.actors.len() + 1],
            wire: BTreeSet::new(),
            version: 1,
            fill: None,
            erased: false,
            losses: 0,
            unknowns: 0,
            periods: 0,
            deploys: 0,
            fill_fails: 0,
            compactions: 0,
            erases: 0,
            floor_rows: BTreeMap::new(),
            floor_heads: BTreeMap::new(),
            went_back: false,
            lost: None,
        }]
    }

    fn actions(&self, s: &State, out: &mut Vec<Step>) {
        for a in 0..self.size.actors.len() {
            out.extend([Step::Move(a), Step::EndUnknown(a), Step::Tick(a)]);
            let log = &s.logs[a];
            let (_, whole) = self.fold(a, &log.entries);
            let (_, view) = self.fold(
                a,
                if self.on(Rule::Confirmed) {
                    log.confirmed_entries()
                } else {
                    &log.entries
                },
            );
            let ids = |o: &Outbox| {
                let waiting = o.waiting.iter().filter(|_| !self.on(Rule::Order));
                o.pending
                    .iter()
                    .chain(waiting)
                    .map(|feed| feed.id)
                    .collect::<Vec<Pos>>()
            };
            out.extend(ids(&whole).into_iter().map(|id| Step::Reply(a, id)));
            out.extend(ids(&view).into_iter().map(|id| Step::Deliver(a, id)));
        }
        out.extend(s.wire.iter().map(|(a, feed)| Step::Receive(*a, feed.id)));
        for a in 0..s.logs.len() {
            out.extend([Step::Confirm(a), Step::LoseTail(a), Step::Compact(a)]);
        }
        out.extend([Step::Erase, Step::Deploy, Step::FillDone, Step::FillFail]);
        for rec in self.records() {
            out.extend([Step::Convert(rec), Step::FillOne(rec)]);
        }
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        let index = self.index();
        match step {
            Step::Move(a) => {
                let &(rec, op) = self.size.actors[a].work.get(s.logs[a].next as usize)?;
                if !self.can_commit(s, a) {
                    return None;
                }
                let body = match self.kind(a) {
                    Kind::HeadOnly => Body::Real,
                    _ => Body::Move {
                        rec,
                        op,
                        shape: s.version,
                    },
                };
                // A delete of what is not there, its create lost with a tail, is refused and writes nothing.
                let refused = op == Op::Delete && Self::content(&s.logs[a].entries).live(rec).is_none();
                if !refused {
                    self.stage(&mut t, a, body);
                }
                t.logs[a].next += 1;
            }
            Step::Confirm(a) => {
                if s.logs[a].tail_empty() {
                    return None;
                }
                t.logs[a].confirmed = s.logs[a].entries.len() as Pos;
                // What the index confirms from here on goes into a new index as well as the old.
                if a == index {
                    if let (Some(fill), Some(Body::Applied { feed, .. })) =
                        (&mut t.fill, s.logs[a].entries.last().map(|e| &e.body))
                    {
                        fill.covered.extend(feed.rows.keys());
                    }
                }
            }
            Step::LoseTail(a) => {
                if s.logs[a].tail_empty() || s.losses >= self.size.losses {
                    return None;
                }
                t.logs[a].entries.pop();
                t.losses += 1;
                t.lost = Some((a, s.logs[a].entries.len() as Pos));
            }
            Step::Deliver(a, id) => {
                let log = &s.logs[a];
                let view = if self.on(Rule::Confirmed) {
                    log.confirmed_entries()
                } else {
                    &log.entries
                };
                let feed = self.outstanding(self.fold(a, view).1, id)?;
                if !t.wire.insert((a, feed)) {
                    return None;
                }
            }
            Step::Receive(a, id) => {
                if !self.can_commit(s, index) || self.served_of(&s.logs[index].entries).seen.contains(&(a, id)) {
                    return None;
                }
                let (_, feed) = s.wire.iter().find(|(from, feed)| *from == a && feed.id == id)?;
                self.stage(
                    &mut t,
                    index,
                    Body::Applied {
                        from: a,
                        feed: feed.clone(),
                    },
                );
            }
            Step::Reply(a, id) => {
                let confirmed = self.served_of(s.logs[index].confirmed_entries());
                if !self.can_commit(s, a) || !confirmed.seen.contains(&(a, id)) {
                    return None;
                }
                self.outstanding(self.fold(a, &s.logs[a].entries).1, id)?;
                self.stage(&mut t, a, Body::Outcome { id, known: true });
            }
            Step::EndUnknown(a) => {
                if !self.can_commit(s, a) || s.unknowns >= self.size.unknowns {
                    return None;
                }
                let feed = self.fold(a, &s.logs[a].entries).1.pending?;
                self.stage(
                    &mut t,
                    a,
                    Body::Outcome {
                        id: feed.id,
                        known: false,
                    },
                );
                t.unknowns += 1;
            }
            Step::Tick(a) => {
                if self.kind(a) != Kind::HeadOnly || !self.can_commit(s, a) || s.periods >= self.size.periods {
                    return None;
                }
                let (_, out) = self.fold(a, &s.logs[a].entries);
                let moved = if self.on(Rule::HeadMoved) {
                    out.head_moved
                } else {
                    out.moved_at_all
                };
                if !moved || out.pending.is_some() {
                    return None;
                }
                self.stage(&mut t, a, Body::HeadFeed);
                t.periods += 1;
            }
            Step::Compact(a) => {
                if s.compactions >= self.size.compactions || s.logs[a].base >= s.logs[a].confirmed {
                    return None;
                }
                t.logs[a].base = s.logs[a].confirmed;
                t.compactions += 1;
            }
            Step::Erase => {
                if s.erases >= self.size.erases {
                    return None;
                }
                t.erased = true;
                t.erases += 1;
            }
            Step::Deploy => {
                let c = (0..index).find(|a| self.kind(*a) == Kind::HeadOnly)?;
                if s.deploys >= self.size.deploys || !self.can_commit(s, c) {
                    return None;
                }
                // The barrier's own model owns how nodes adopt it, so here it takes effect as it commits.
                self.stage(&mut t, c, Body::Real);
                t.logs[c].confirmed = t.logs[c].entries.len() as Pos;
                t.version = 2;
                t.deploys += 1;
                t.fill = Some(Fill::default());
            }
            Step::Convert(rec) => {
                let a = self.owner(rec);
                let content = Self::content(&s.logs[a].entries);
                let unconverted = content
                    .records
                    .get(&rec)
                    .is_some_and(|row| row.0.is_some() && row.1 < s.version);
                if !unconverted || !self.can_commit(s, a) {
                    return None;
                }
                self.stage(&mut t, a, Body::Convert { rec });
            }
            Step::FillOne(rec) => {
                let fill = t.fill.as_mut()?;
                if fill.filled || !self.served(s).rows.contains_key(&rec) || !fill.covered.insert(rec) {
                    return None;
                }
            }
            Step::FillDone => {
                let fill = t.fill.as_mut()?;
                if fill.filled || !self.served(s).rows.keys().all(|rec| fill.covered.contains(rec)) {
                    return None;
                }
                fill.filled = true;
            }
            Step::FillFail => {
                let fill = t.fill.as_mut()?;
                if fill.filled || s.fill_fails >= self.size.fill_fails {
                    return None;
                }
                // A rebuild that fails starts again and publishes nothing, and the old view keeps serving.
                if self.on(Rule::Fill) {
                    fill.covered.clear();
                } else {
                    fill.filled = true;
                }
                t.fill_fails += 1;
            }
        }
        self.note_floors(&mut t);
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        crate::props::all(&self.size)
    }
}

impl Outbox {
    /// Ends the feed with this id, if one is outstanding, and returns it. What waited behind it may now be sent.
    fn end(&mut self, id: Pos) -> Option<Feed> {
        if self.pending.as_ref().is_some_and(|feed| feed.id == id) {
            let ended = self.pending.take();
            self.pending = self.waiting.take();
            ended
        } else if self.waiting.as_ref().is_some_and(|feed| feed.id == id) {
            self.waiting.take()
        } else {
            None
        }
    }
}
