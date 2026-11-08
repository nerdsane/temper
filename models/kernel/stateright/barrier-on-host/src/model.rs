//! The barrier for deploys and permission changes on a host that fences at the reply.
//!
//! It follows kernel-protocol.md 4.5 and the second value of FENCE in 4.9: the store takes any
//! epoch's write into that epoch's own area, and a reply leaves only after a reply check, begun
//! once the write is stored, finds the writer still named on the actor's owner record. DESIGN.md
//! says why the steps are these. The model has no clocks: nothing here may rest on one, so a
//! takeover and a lapse can happen at any moment, which is what a stalled node looks like.

use crate::props;
use stateright::{Model, Property};

pub const CONTROL: usize = 0;

/// The candidates of DESIGN.md. The first is the pick; the others are here to be compared.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Design {
    /// (a), with revocation meaning: take the node's actors away, new owners' snapshots stored.
    AcksOrTakeover,
    /// (a), with revocation meaning: count the node lost from its lease record, as 4.5 does.
    AcksOrLeaseLapse,
    /// (b): a revocation flag on the node record, read by the reply check.
    AcksOrRevocationFlag,
    /// (c): the reply check also reads the pointer and refuses work under an older change.
    VersionAtReply,
}

/// One guard taken out, to show a property catches its loss. Each is a one-line change here.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Plant {
    AdoptStoredChange,
    PublishBeforeCheck,
    AckWithoutDrain,
    ServeWithoutReadingPointer,
    CountWithoutSnapshot,
    CountOwnerWithoutAck,
    ReplyWithoutOwnerCheck,
    ReplyBeforeStored,
    ReadJoinsPassedCheck,
    HandOffWithWriteOnTheWay,
    AnswerBeforePublish,
}

#[derive(Clone, Debug)]
pub struct Config {
    pub size: String,
    pub nodes: usize,
    /// How many of the nodes start only after another has crashed: a restart is a new life.
    pub spares: usize,
    pub actors: usize,
    pub changes: u8,
    pub change_tries: u8,
    pub moves: u8,
    pub reads: u8,
    pub steals: u8,
    pub crashes: u8,
    pub handoffs: u8,
    pub design: Design,
    /// A new owner drops moves written under older rules from the tail it restores.
    pub drop_old_rules_tail: bool,
    /// An ack also waits until a later snapshot has settled each of the node's fenced writes.
    pub settle_fenced_writes: bool,
    /// The reply leaves in a step of its own after its check. Off, it leaves with the check: a
    /// stricter test of the properties, since the ghost updates at the earlier moment.
    pub slow_reply: bool,
    pub plant: Option<Plant>,
}

/// A record in an actor's log. `rules` is the change it was decided under (the protocol's cp).
/// A change's id is never reused. `late` is ghost: it landed under rules older than the answer.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct Record {
    pub id: u8,
    pub is_change: bool,
    pub rules: u8,
    pub late: bool,
}

/// One epoch's own files: its snapshot, which a new owner stores first, and the records after it.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Area {
    pub epoch: u8,
    pub snapshot: Option<Vec<Record>>,
    pub records: Vec<Record>,
}

/// What the bucket holds for one actor: its owner record and its areas, oldest first.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ActorInBucket {
    pub owner: Option<u8>,
    pub epoch: u8,
    pub areas: Vec<Area>,
}

#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub enum Written {
    Snapshot(Vec<Record>),
    Record(Record),
}

/// A write on its way to the bucket. It can land at any later moment, even after its node crashed.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct Upload {
    pub actor: u8,
    pub epoch: u8,
    pub node: u8,
    pub what: Written,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Stage {
    Claimed,
    Snapshotting,
    Serving,
}

/// A decided read. `stale` is ghost: it was decided after an answer, under older rules.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct DecidedRead {
    pub rules: u8,
    pub stale: bool,
}

/// A decided record the node has sent and not yet had a reply check for.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct WrittenRecord {
    pub record: Record,
    pub landed: bool,
}

/// One node's activation of one actor.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Hold {
    pub epoch: u8,
    pub stage: Stage,
    pub written: Option<WrittenRecord>,
    pub read: Option<DecidedRead>,
    pub passed_move: Option<Record>,
    pub passed_read: Option<DecidedRead>,
    /// On the control actor: the newest change in this holder's view, and the newest one whose
    /// reply check has passed, and the actors counted for it (memory, lost with the holder).
    pub view_change: u8,
    pub changes_in_view: u8,
    pub released_change: u8,
    pub counted: u8,
}

impl Hold {
    fn new(epoch: u8, stage: Stage) -> Self {
        Hold {
            epoch,
            stage,
            written: None,
            read: None,
            passed_move: None,
            passed_read: None,
            view_change: 0,
            changes_in_view: 0,
            released_change: 0,
            counted: 0,
        }
    }
}

/// One process life. A restart is a new node, as the host gives each boot its own identity.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Node {
    pub started: bool,
    pub up: bool,
    pub adopted: u8,
    pub acked: u8,
    pub revoked: bool,
    pub holds: Vec<Option<Hold>>,
    /// Older-rules writes whose reply check failed: (actor, epoch). Only with settle_fenced_writes.
    pub fenced_writes: Vec<(u8, u8)>,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct State {
    pub actors: Vec<ActorInBucket>,
    pub nodes: Vec<Node>,
    pub wire: Vec<Upload>,
    /// The app's pointer object: the newest change whose reply check has passed.
    pub pointer: u8,
    pub next_id: u8,
    pub change_tries: u8,
    pub moves: u8,
    pub reads: u8,
    pub steals: u8,
    pub crashes: u8,
    pub handoffs: u8,
    // Ghost state, read only by the properties.
    pub answered: u8,
    pub passed_ids: u16,
    pub replied_ids: u16,
    pub old_rules_reply_passed: bool,
    pub stale_read_answered: bool,
    pub answered_by_acks: bool,
    pub answered_after_takeover: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    Claim { node: usize, actor: usize },
    Recover { node: usize, actor: usize },
    DecideMove { node: usize, actor: usize },
    DecideChange { node: usize },
    DecideRead { node: usize, actor: usize },
    StoreReceive { upload: usize },
    LoseUpload { upload: usize },
    ReplyCheck { node: usize, actor: usize },
    Release { node: usize, actor: usize },
    Publish { node: usize },
    Adopt { node: usize },
    Ack { node: usize },
    CountActor { node: usize, actor: usize },
    Lapse { node: usize, lost: usize },
    Answer { node: usize },
    HandOff { node: usize, actor: usize },
    Crash { node: usize },
    Restart { node: usize },
}

pub struct BarrierOnHost {
    pub config: Config,
}

impl BarrierOnHost {
    fn planted(&self, plant: Plant) -> bool {
        self.config.plant == Some(plant)
    }

    fn is_flagged(&self, node: &Node) -> bool {
        self.config.design == Design::AcksOrRevocationFlag && node.revoked
    }

    /// `restore(a)` of 4.9: the list in the snapshot of the newest epoch that has one, then the
    /// rest of that area. `drop_below` is 0 unless the tail-dropping variant is on.
    pub fn restore(&self, state: &State, actor: usize, drop_below: u8) -> Vec<Record> {
        let newest = state.actors[actor].areas.iter().rev().find(|area| area.snapshot.is_some());
        let Some(area) = newest else { return vec![] };
        let mut list = area.snapshot.clone().unwrap_or_default();
        list.extend(area.records.iter().filter(|record| record.is_change || record.rules >= drop_below));
        list
    }

    /// What a restore made now would carry, under the tail-dropping variant if it is on.
    pub fn next_restore(&self, state: &State, actor: usize) -> Vec<Record> {
        self.restore(state, actor, if self.config.drop_old_rules_tail { state.pointer } else { 0 })
    }

    fn hold<'a>(&self, state: &'a State, node: usize, actor: usize) -> Option<&'a Hold> {
        state.nodes[node].holds[actor].as_ref()
    }

    /// The hold, if this node is past its snapshot on this actor (protocol: Holder).
    fn serving<'a>(&self, state: &'a State, node: usize, actor: usize) -> Option<&'a Hold> {
        self.hold(state, node, actor).filter(|hold| hold.stage == Stage::Serving)
    }

    fn owner_is_serving(&self, state: &State, actor: usize) -> bool {
        let bucket = &state.actors[actor];
        let holds_current = |owner: u8| self.hold(state, owner as usize, actor).is_some_and(|h| h.epoch == bucket.epoch);
        bucket.owner.is_some_and(holds_current)
    }

    fn every_started_node_acked(&self, state: &State, change: u8) -> bool {
        state.nodes.iter().all(|node| !node.started || node.acked >= change)
    }

    /// What a node may read as the current change: only a change whose reply check has passed
    /// (G-RELEASED, this file's answer to P4 and R-20).
    fn readable_change(&self, state: &State) -> u8 {
        if self.planted(Plant::AdoptStoredChange) {
            let restored = self.restore(state, CONTROL, 0);
            let stored = restored.iter().filter(|record| record.is_change).map(|record| record.id).max();
            return stored.unwrap_or(0).max(state.pointer);
        }
        state.pointer
    }

    fn snapshot_stored_above(&self, state: &State, actor: u8, epoch: u8) -> bool {
        state.actors[actor as usize].areas.iter().any(|area| area.epoch > epoch && area.snapshot.is_some())
    }

    /// A reply check that fails ends the activation; what it wrote keeps its unknown outcome.
    fn fence(&self, next: &mut State, node: usize, actor: usize) {
        let Some(hold) = next.nodes[node].holds[actor].take() else { return };
        if self.config.settle_fenced_writes && hold.written.is_some() {
            next.nodes[node].fenced_writes.push((actor as u8, hold.epoch));
            next.nodes[node].fenced_writes.sort();
        }
    }

    fn send(&self, next: &mut State, node: usize, actor: usize, epoch: u8, what: Written) {
        next.wire.push(Upload { actor: actor as u8, epoch, node: node as u8, what });
        next.wire.sort();
    }

    /// Acquire: a conditional write of the owner record, next epoch. A claim from a serving owner
    /// is a steal. The host would wait out the owner's lease; no safety here rests on that wait.
    fn claim(&self, state: &State, node: usize, actor: usize) -> Option<State> {
        let bucket = &state.actors[actor];
        let holds_it = self.hold(state, node, actor).is_some_and(|hold| hold.epoch == bucket.epoch);
        if !state.nodes[node].up || holds_it || self.is_flagged(&state.nodes[node]) {
            return None;
        }
        let mut next = state.clone();
        if self.owner_is_serving(state, actor) {
            if state.steals >= self.config.steals {
                return None;
            }
            next.steals += 1;
        }
        self.fence(&mut next, node, actor);
        let epoch = bucket.epoch + 1;
        next.actors[actor].owner = Some(node as u8);
        next.actors[actor].epoch = epoch;
        next.nodes[node].holds[actor] = Some(Hold::new(epoch, Stage::Claimed));
        Some(next)
    }

    /// Recover with G-ADOPT: once it holds the actor, the node reads the pointer, then restores,
    /// then sends its snapshot as the first record of its epoch (NEW_OWNER_SNAPSHOT's second value).
    fn recover(&self, state: &State, node: usize, actor: usize) -> Option<State> {
        let epoch = self.hold(state, node, actor).filter(|hold| hold.stage == Stage::Claimed)?.epoch;
        let mut next = state.clone();
        if !self.planted(Plant::ServeWithoutReadingPointer) {
            next.nodes[node].adopted = next.nodes[node].adopted.max(self.readable_change(state));
        }
        let cut = if self.config.drop_old_rules_tail { next.nodes[node].adopted } else { 0 };
        let list = self.restore(state, actor, cut);
        let hold = next.nodes[node].holds[actor].as_mut()?;
        hold.stage = Stage::Snapshotting;
        hold.view_change = list.iter().filter(|record| record.is_change).map(|record| record.id).max().unwrap_or(0);
        hold.changes_in_view = list.iter().filter(|record| record.is_change).count() as u8;
        self.send(&mut next, node, actor, epoch, Written::Snapshot(list));
        Some(next)
    }

    /// `stage` for an ordinary move: decided under what the node has adopted, written at once.
    fn decide_move(&self, state: &State, node: usize, actor: usize) -> Option<State> {
        let hold = self.serving(state, node, actor).filter(|hold| hold.written.is_none())?;
        if actor == CONTROL || state.moves >= self.config.moves {
            return None;
        }
        let epoch = hold.epoch;
        let record = Record { id: state.next_id, is_change: false, rules: state.nodes[node].adopted, late: false };
        let mut next = state.clone();
        next.moves += 1;
        next.next_id += 1;
        next.nodes[node].holds[actor].as_mut()?.written = Some(WrittenRecord { record, landed: false });
        self.send(&mut next, node, actor, epoch, Written::Record(record));
        Some(next)
    }

    /// Request at c (4.1): a client's `Change`, tried again if a snapshot dropped an earlier try.
    fn decide_change(&self, state: &State, node: usize) -> Option<State> {
        let hold = self.serving(state, node, CONTROL).filter(|hold| hold.written.is_none())?;
        if hold.changes_in_view >= self.config.changes || state.change_tries >= self.config.change_tries {
            return None;
        }
        let epoch = hold.epoch;
        let record = Record { id: state.next_id, is_change: true, rules: state.nodes[node].adopted, late: false };
        let mut next = state.clone();
        next.change_tries += 1;
        next.next_id += 1;
        next.nodes[node].holds[CONTROL].as_mut()?.written = Some(WrittenRecord { record, landed: false });
        self.send(&mut next, node, CONTROL, epoch, Written::Record(record));
        Some(next)
    }

    /// ReadDecide. It joins no reply check already passed (G-FREEZE).
    fn decide_read(&self, state: &State, node: usize, actor: usize) -> Option<State> {
        let hold = self.serving(state, node, actor).filter(|hold| hold.read.is_none())?;
        if actor == CONTROL || state.reads >= self.config.reads {
            return None;
        }
        let adopted = state.nodes[node].adopted;
        let read = DecidedRead { rules: adopted, stale: adopted < state.answered };
        let joins_passed_check =
            self.planted(Plant::ReadJoinsPassedCheck) && hold.passed_move.is_some() && hold.passed_read.is_none();
        let mut next = state.clone();
        next.reads += 1;
        let hold = next.nodes[node].holds[actor].as_mut()?;
        if joins_passed_check {
            hold.passed_read = Some(read);
        } else {
            hold.read = Some(read);
        }
        Some(next)
    }

    /// StoreReceive under FENCE's second value: no epoch check, into the epoch's own area.
    fn store_receive(&self, state: &State, upload: usize) -> Option<State> {
        let landing = state.wire.get(upload)?.clone();
        let (actor, epoch, node) = (landing.actor as usize, landing.epoch, landing.node as usize);
        let mut next = state.clone();
        next.wire.remove(upload);
        let areas = &mut next.actors[actor].areas;
        let place = areas.iter().position(|area| area.epoch >= epoch).unwrap_or(areas.len());
        if areas.get(place).is_none_or(|area| area.epoch != epoch) {
            areas.insert(place, Area { epoch, snapshot: None, records: vec![] });
        }
        let hold = next.nodes[node].holds[actor].as_mut().filter(|hold| hold.epoch == epoch);
        match landing.what {
            Written::Snapshot(list) => {
                next.actors[actor].areas[place].snapshot = Some(list);
                if let Some(hold) = hold {
                    hold.stage = Stage::Serving;
                }
            }
            Written::Record(mut record) => {
                record.late = record.rules < state.answered;
                next.actors[actor].areas[place].records.push(record);
                if let Some(hold) = hold {
                    if let Some(written) = hold.written.as_mut() {
                        written.landed = true;
                    }
                    if record.is_change {
                        hold.view_change = record.id;
                        hold.changes_in_view += 1;
                    }
                }
            }
        }
        Some(next)
    }

    /// A crashed node's write may never land. A live node's upload is retried until it is stored.
    fn lose_upload(&self, state: &State, upload: usize) -> Option<State> {
        if state.nodes[state.wire.get(upload)?.node as usize].up {
            return None;
        }
        let mut next = state.clone();
        next.wire.remove(upload);
        Some(next)
    }

    /// Recheck (G-RECHECK): one read of the owner record, begun after what it covers is stored.
    /// It passes only if it names this node and epoch. Reads, refusals and moves all pass here.
    fn reply_check(&self, state: &State, node: usize, actor: usize) -> Option<State> {
        let hold = self.serving(state, node, actor).filter(|h| h.passed_move.is_none() && h.passed_read.is_none())?;
        let written = hold.written;
        if written.is_some_and(|w| !w.landed) && !self.planted(Plant::ReplyBeforeStored) {
            return None;
        }
        if written.is_none() && hold.read.is_none() && hold.view_change == hold.released_change {
            return None;
        }
        let bucket = &state.actors[actor];
        let names_this_holder = bucket.owner == Some(node as u8) && bucket.epoch == hold.epoch;
        let owner_passes = names_this_holder || self.planted(Plant::ReplyWithoutOwnerCheck);
        let flag_passes = !self.is_flagged(&state.nodes[node]);
        let oldest_rules = written.map(|w| w.record.rules).into_iter().chain(hold.read.map(|r| r.rules)).min();
        let version_passes =
            self.config.design != Design::VersionAtReply || oldest_rules.is_none_or(|rules| rules >= state.pointer);
        let mut next = state.clone();
        if !(owner_passes && flag_passes && version_passes) {
            self.fence(&mut next, node, actor);
            return Some(next);
        }
        next.old_rules_reply_passed |= oldest_rules.is_some_and(|rules| rules < state.answered);
        if let Some(w) = written {
            next.passed_ids |= 1 << w.record.id;
        }
        let hold = next.nodes[node].holds[actor].as_mut()?;
        hold.passed_move = written.map(|w| w.record).filter(|record| !record.is_change);
        hold.passed_read = hold.read.take();
        hold.written = None;
        if hold.released_change != hold.view_change {
            hold.released_change = hold.view_change;
            hold.counted = 0;
        }
        if self.config.slow_reply {
            return Some(next);
        }
        self.release(&next, node, actor).or(Some(next))
    }

    /// The reply leaves. Its timing decides nothing: the check above already passed.
    fn release(&self, state: &State, node: usize, actor: usize) -> Option<State> {
        let hold = self.hold(state, node, actor).filter(|h| h.passed_move.is_some() || h.passed_read.is_some())?;
        let (passed_move, passed_read) = (hold.passed_move, hold.passed_read);
        let mut next = state.clone();
        if let Some(record) = passed_move {
            next.replied_ids |= 1 << record.id;
        }
        next.stale_read_answered |= passed_read.is_some_and(|read| read.stale);
        let hold = next.nodes[node].holds[actor].as_mut()?;
        hold.passed_move = None;
        hold.passed_read = None;
        Some(next)
    }

    /// The pointer swap: a conditional write of the app's pointer, only after the change's reply
    /// check has passed, so it names a change that is in every later restore (G-RELEASED).
    fn publish(&self, state: &State, node: usize) -> Option<State> {
        let hold = self.hold(state, node, CONTROL)?;
        let change = if self.planted(Plant::PublishBeforeCheck) { hold.view_change } else { hold.released_change };
        if change <= state.pointer {
            return None;
        }
        let mut next = state.clone();
        next.pointer = change;
        Some(next)
    }

    /// Adopt: the node decides everything from here on under the pointer's change. Work already
    /// decided is not called back; the ack waits for it.
    fn adopt(&self, state: &State, node: usize) -> Option<State> {
        let readable = self.readable_change(state);
        if !state.nodes[node].up || state.nodes[node].adopted >= readable {
            return None;
        }
        let mut next = state.clone();
        next.nodes[node].adopted = readable;
        Some(next)
    }

    /// Ack with G-DRAIN: nothing this node decided under older rules is still on its way, so it
    /// has landed, and each of its replies has had its check. A fenced write's upload counts too.
    fn ack(&self, state: &State, node: usize) -> Option<State> {
        let this = &state.nodes[node];
        if self.config.design == Design::VersionAtReply || !this.up || this.acked >= this.adopted {
            return None;
        }
        let change = this.adopted;
        let write_on_its_way = state.wire.iter().any(|upload| {
            upload.node == node as u8 && matches!(upload.what, Written::Record(record) if record.rules < change)
        });
        let reply_waiting = this.holds.iter().flatten().any(|hold| {
            hold.written.is_some_and(|w| w.record.rules < change) || hold.read.is_some_and(|read| read.rules < change)
        });
        if (write_on_its_way || reply_waiting) && !self.planted(Plant::AckWithoutDrain) {
            return None;
        }
        if this.fenced_writes.iter().any(|&(actor, epoch)| !self.snapshot_stored_above(state, actor, epoch)) {
            return None;
        }
        let mut next = state.clone();
        next.nodes[node].acked = change;
        next.nodes[node].fenced_writes.clear();
        Some(next)
    }

    /// BarrierScan under FENCE's second value (G-COUNT): an actor counts through its current
    /// owner's ack and that owner's stored snapshot, or if it was handed off clean. Run only if a
    /// node is missing: one read of the owner record and one of the snapshot's name, per actor.
    fn count_actor(&self, state: &State, node: usize, actor: usize) -> Option<State> {
        let hold = self.serving(state, node, CONTROL)?;
        let change = hold.released_change;
        let already = hold.counted & (1 << actor) != 0;
        if self.config.design != Design::AcksOrTakeover
            || change == 0
            || already
            || self.every_started_node_acked(state, change)
        {
            return None;
        }
        if state.pointer < change && !self.planted(Plant::AnswerBeforePublish) {
            return None;
        }
        let bucket = &state.actors[actor];
        if let Some(owner) = bucket.owner {
            let owner_acked = state.nodes[owner as usize].acked >= change || self.planted(Plant::CountOwnerWithoutAck);
            let snapshot_stored = bucket.areas.iter().any(|area| area.epoch == bucket.epoch && area.snapshot.is_some());
            if !owner_acked || !(snapshot_stored || self.planted(Plant::CountWithoutSnapshot)) {
                return None;
            }
        }
        let mut next = state.clone();
        next.nodes[node].holds[CONTROL].as_mut()?.counted |= 1 << actor;
        Some(next)
    }

    /// LapseScan, without its clock: the candidates that count a node lost by its record alone.
    fn lapse(&self, state: &State, node: usize, lost: usize) -> Option<State> {
        let change = self.serving(state, node, CONTROL)?.released_change;
        let counts_by_record = matches!(self.config.design, Design::AcksOrLeaseLapse | Design::AcksOrRevocationFlag);
        let target = &state.nodes[lost];
        if !counts_by_record
            || lost == node
            || change == 0
            || state.pointer < change
            || target.revoked
            || !target.started
            || target.acked >= change
        {
            return None;
        }
        let mut next = state.clone();
        next.nodes[lost].revoked = true;
        Some(next)
    }

    /// Barrier: the answer. Every node has acked, or every actor is counted (the pick). It reads no
    /// owner record: a replaced holder can only repeat what a passed check already made final.
    fn answer(&self, state: &State, node: usize) -> Option<State> {
        let hold = self.serving(state, node, CONTROL)?;
        let change = hold.released_change;
        if change <= state.answered || (state.pointer < change && !self.planted(Plant::AnswerBeforePublish)) {
            return None;
        }
        let all_acked = self.every_started_node_acked(state, change);
        let all_counted = (0..self.config.actors).all(|actor| hold.counted & (1 << actor) != 0);
        let allowed = match self.config.design {
            Design::AcksOrTakeover => all_acked || all_counted,
            Design::AcksOrLeaseLapse | Design::AcksOrRevocationFlag => {
                state.nodes.iter().all(|other| !other.started || other.acked >= change || other.revoked)
            }
            Design::VersionAtReply => true,
        };
        if !allowed {
            return None;
        }
        let mut next = state.clone();
        next.answered = change;
        next.answered_by_acks |= all_acked;
        next.answered_after_takeover |= !all_acked;
        Some(next)
    }

    /// Unload: a clean hand-off to no owner, with nothing still on its way. c is never unloaded.
    fn hand_off(&self, state: &State, node: usize, actor: usize) -> Option<State> {
        let idle = |h: &&Hold| h.read.is_none() && h.passed_move.is_none() && h.passed_read.is_none();
        let hold = self.serving(state, node, actor).filter(idle)?;
        let bucket = &state.actors[actor];
        if actor == CONTROL
            || state.handoffs >= self.config.handoffs
            || bucket.owner != Some(node as u8)
            || bucket.epoch != hold.epoch
        {
            return None;
        }
        if hold.written.is_some() && !self.planted(Plant::HandOffWithWriteOnTheWay) {
            return None;
        }
        let mut next = state.clone();
        next.handoffs += 1;
        next.actors[actor].owner = None;
        next.nodes[node].holds[actor] = None;
        Some(next)
    }

    /// Crash: the life ends. What it has on the wire may still land; its ack stays where it was sent.
    /// Some node must be left to carry on, and a flagged node cannot until it restarts as a new
    /// life: a run with none left says nothing about the barrier.
    fn crash(&self, state: &State, node: usize) -> Option<State> {
        if !state.nodes[node].up || state.crashes >= self.config.crashes {
            return None;
        }
        let can_carry_on = |other: &Node| (other.up && !self.is_flagged(other)) || !other.started;
        if !state.nodes.iter().enumerate().any(|(index, other)| index != node && can_carry_on(other)) {
            return None;
        }
        let mut next = state.clone();
        next.crashes += 1;
        let this = &mut next.nodes[node];
        this.up = false;
        this.adopted = 0;
        this.fenced_writes.clear();
        this.holds.iter_mut().for_each(|hold| *hold = None);
        Some(next)
    }

    /// Restart: a new life starts with nothing. It reads the pointer on every claim.
    fn restart(&self, state: &State, node: usize) -> Option<State> {
        let live_nodes = self.config.nodes - self.config.spares;
        if state.nodes[node].started || state.nodes.iter().filter(|other| other.up).count() >= live_nodes {
            return None;
        }
        let mut next = state.clone();
        next.nodes[node].started = true;
        next.nodes[node].up = true;
        Some(next)
    }

    fn apply(&self, state: &State, step: Step) -> Option<State> {
        match step {
            Step::Claim { node, actor } => self.claim(state, node, actor),
            Step::Recover { node, actor } => self.recover(state, node, actor),
            Step::DecideMove { node, actor } => self.decide_move(state, node, actor),
            Step::DecideChange { node } => self.decide_change(state, node),
            Step::DecideRead { node, actor } => self.decide_read(state, node, actor),
            Step::StoreReceive { upload } => self.store_receive(state, upload),
            Step::LoseUpload { upload } => self.lose_upload(state, upload),
            Step::ReplyCheck { node, actor } => self.reply_check(state, node, actor),
            Step::Release { node, actor } => self.release(state, node, actor),
            Step::Publish { node } => self.publish(state, node),
            Step::Adopt { node } => self.adopt(state, node),
            Step::Ack { node } => self.ack(state, node),
            Step::CountActor { node, actor } => self.count_actor(state, node, actor),
            Step::Lapse { node, lost } => self.lapse(state, node, lost),
            Step::Answer { node } => self.answer(state, node),
            Step::HandOff { node, actor } => self.hand_off(state, node, actor),
            Step::Crash { node } => self.crash(state, node),
            Step::Restart { node } => self.restart(state, node),
        }
    }

    fn all_steps(&self, state: &State, out: &mut Vec<Step>) {
        for node in 0..self.config.nodes {
            for actor in 0..self.config.actors {
                out.push(Step::Claim { node, actor });
                out.push(Step::Recover { node, actor });
                out.push(Step::DecideMove { node, actor });
                out.push(Step::DecideRead { node, actor });
                out.push(Step::ReplyCheck { node, actor });
                out.push(Step::Release { node, actor });
                out.push(Step::CountActor { node, actor });
                out.push(Step::HandOff { node, actor });
            }
            for lost in 0..self.config.nodes {
                out.push(Step::Lapse { node, lost });
            }
            out.push(Step::DecideChange { node });
            out.push(Step::Publish { node });
            out.push(Step::Adopt { node });
            out.push(Step::Ack { node });
            out.push(Step::Answer { node });
            out.push(Step::Crash { node });
            out.push(Step::Restart { node });
        }
        for upload in 0..state.wire.len() {
            out.push(Step::StoreReceive { upload });
            out.push(Step::LoseUpload { upload });
        }
    }

    /// True if some step can still run. L-7 reads this. `--check=cycles` shows no state reaches
    /// itself, so every run ends, and a run that ends with a change unanswered is a failure.
    pub fn some_step_is_enabled(&self, state: &State) -> bool {
        let mut steps = Vec::new();
        self.all_steps(state, &mut steps);
        steps.into_iter().any(|step| self.apply(state, step).is_some())
    }
}

impl Model for BarrierOnHost {
    type State = State;
    type Action = Step;

    /// The actors start spread over the live nodes at epoch 1, each with its snapshot stored: c on
    /// n0, the next actor on the last live node. This cuts runs only: the same state is reached
    /// from an empty bucket with no fault, and it spends no steal to show a node holding b alone.
    fn init_states(&self) -> Vec<State> {
        let live_nodes = self.config.nodes - self.config.spares;
        let starts_on = |actor: usize| if actor == 1 { live_nodes - 1 } else { 0 };
        let actors = (0..self.config.actors)
            .map(|actor| ActorInBucket {
                owner: Some(starts_on(actor) as u8),
                epoch: 1,
                areas: vec![Area { epoch: 1, snapshot: Some(vec![]), records: vec![] }],
            })
            .collect();
        let nodes = (0..self.config.nodes)
            .map(|node| Node {
                started: node < live_nodes,
                up: node < live_nodes,
                adopted: 0,
                acked: 0,
                revoked: false,
                holds: (0..self.config.actors)
                    .map(|actor| (starts_on(actor) == node).then(|| Hold::new(1, Stage::Serving)))
                    .collect(),
                fenced_writes: vec![],
            })
            .collect();
        vec![State {
            actors,
            nodes,
            wire: vec![],
            pointer: 0,
            next_id: 1,
            change_tries: 0,
            moves: 0,
            reads: 0,
            steals: 0,
            crashes: 0,
            handoffs: 0,
            answered: 0,
            passed_ids: 0,
            replied_ids: 0,
            old_rules_reply_passed: false,
            stale_read_answered: false,
            answered_by_acks: false,
            answered_after_takeover: false,
        }]
    }

    fn actions(&self, state: &State, out: &mut Vec<Step>) {
        self.all_steps(state, out);
    }

    fn next_state(&self, state: &State, step: Step) -> Option<State> {
        self.apply(state, step)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        props::all(&self.config)
    }
}
