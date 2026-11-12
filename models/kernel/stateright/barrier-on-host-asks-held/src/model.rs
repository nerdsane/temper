//! The barrier for deploys and permission changes on a host that fences at the reply, with what it asks of the runtime
//! as steps of their own. It is `../barrier-on-host`'s pick, step for step, and three things that model takes as given:
//!
//! - The control holder lists node records in a step of its own, after the pointer moves, and answers once every life on
//!   that list has acked. A node may join while a change waits, and a life stores its record before it claims anything.
//!   `../barrier-on-host` checks every life at the moment of the answer, so neither order was ever tested there.
//! - A handler runs between its start and its return. It decides under what its node had adopted when it started, so a
//!   handler still running when its node adopts a change is older work, and the ack waits for it.
//! - Besides a handler's reply (a read, a refusal, a read by id), a node-local task gives replies of its own (a stream
//!   page, a client's wait). It is no handler, so it runs beside them, and its reply goes through the same check.
//!
//! The store takes any epoch's write into that epoch's own area, and a reply leaves only after a reply check, begun once
//! the write is stored, finds the writer still named on the actor's owner record. The model has no clocks, so a takeover
//! can happen at any moment, which is what a stalled node looks like. DESIGN.md says why each rule is there.
//!
//! The held copy (C-11's default: beside `../barrier-on-host-asks`, which is unchanged) gives runtime ask 2's last rule a
//! step of its own, as the second plant round found it had none (`../plant-round-2/RESULTS-2.md`, BA-1): "A handler still
//! running after a fence counts as not ended". There a fenced activation's running handler put its write on the wire in the
//! same step as the fence, so "still running" was always "on the wire". Here it stays with its node, still running, until
//! `OrphanSends` puts its write on its way, and the ack waits for it (`the_ack_waits_for_fenced_handlers`).

use crate::props;
use small::{Rule, Small};
use stateright::{Model, Property};

pub const CONTROL: usize = 0;

pub const ONLY_A_CHECKED_CHANGE_MOVES_THE_POINTER: &str = "only_a_checked_change_moves_the_pointer";
pub const A_NODE_ADOPTS_ONLY_WHAT_THE_POINTER_NAMES: &str = "a_node_adopts_only_what_the_pointer_names";
pub const A_CLAIM_READS_THE_POINTER_BEFORE_IT_SERVES: &str = "a_claim_reads_the_pointer_before_it_serves";
pub const THE_ACK_WAITS_FOR_RUNNING_HANDLERS: &str = "the_ack_waits_for_running_handlers";
pub const THE_ACK_WAITS_FOR_WRITES_ON_THE_WIRE: &str = "the_ack_waits_for_writes_on_the_wire";
pub const THE_ACK_WAITS_FOR_REPLIES_TO_BE_CHECKED: &str = "the_ack_waits_for_replies_to_be_checked";
pub const A_COUNT_NEEDS_THE_OWNERS_STORED_SNAPSHOT: &str = "a_count_needs_the_owners_stored_snapshot";
pub const A_COUNT_NEEDS_THE_OWNERS_ACK: &str = "a_count_needs_the_owners_ack";
pub const A_HAND_OFF_WAITS_FOR_ITS_WRITE: &str = "a_hand_off_waits_for_its_write";
pub const NO_COUNT_OR_ANSWER_BEFORE_THE_SWAP: &str = "no_count_or_answer_before_the_swap";
pub const A_REPLY_CHECKS_THE_OWNER: &str = "a_reply_checks_the_owner";
pub const A_REPLY_WAITS_UNTIL_WHAT_IT_COVERS_IS_STORED: &str = "a_reply_waits_until_what_it_covers_is_stored";
pub const A_REPLY_JOINS_NO_CHECK_ALREADY_PASSED: &str = "a_reply_joins_no_check_already_passed";
pub const A_TASK_REPLY_CHECKS_THE_OWNER: &str = "a_task_reply_checks_the_owner";
pub const A_LIFE_STORES_ITS_RECORD_BEFORE_IT_CLAIMS: &str = "a_life_stores_its_record_before_it_claims";
pub const THE_LIST_IS_READ_AFTER_THE_SWAP: &str = "the_list_is_read_after_the_swap";
pub const THE_LIST_KEEPS_EVERY_LIFE: &str = "the_list_keeps_every_life";
pub const THE_ACK_WAITS_FOR_FENCED_HANDLERS: &str = "the_ack_waits_for_fenced_handlers";

const MOVES: &str = "no_move_written_after_the_answer_under_old_rules_can_commit";
const REPLIES: &str = "no_reply_under_old_rules_passes_its_check_after_the_answer";
const READS: &str = "each_read_decided_after_the_answer_uses_the_new_rules";
const COMMITTED: &str = "nothing_takes_effect_before_its_commit";
const REPLY_KEPT: &str = "each_replied_move_is_in_every_later_restore";

pub const RULES: &[Rule] = &[
    Rule {
        name: ONLY_A_CHECKED_CHANGE_MOVES_THE_POINTER,
        entry: "S-POLICY-04",
        says: "the pointer moves only to a change whose own reply check has passed (G-RELEASED, at the swap)",
        breaks: &[COMMITTED],
        size: "race",
    },
    Rule {
        name: A_NODE_ADOPTS_ONLY_WHAT_THE_POINTER_NAMES,
        entry: "S-POLICY-04",
        says: "a node adopts and a new owner reads only what the pointer names, never a change only stored (G-RELEASED)",
        breaks: &[COMMITTED],
        size: "race",
    },
    Rule {
        name: A_CLAIM_READS_THE_POINTER_BEFORE_IT_SERVES,
        entry: "S-EVOLVE-03, S-CLUSTER-01",
        says: "a new owner reads the pointer once it holds the actor, before it serves it (G-ADOPT)",
        breaks: &[MOVES, REPLIES, READS],
        size: "race",
    },
    Rule {
        name: THE_ACK_WAITS_FOR_RUNNING_HANDLERS,
        entry: "S-CLUSTER-01",
        says: "a node acks only once no handler it started under older rules is still running (G-DRAIN, a handler)",
        breaks: &[MOVES, REPLIES],
        size: "race",
    },
    Rule {
        name: THE_ACK_WAITS_FOR_WRITES_ON_THE_WIRE,
        entry: "S-CLUSTER-01",
        says: "a node acks only once every write it sent under older rules has landed, a fenced activation's too (G-DRAIN, the wire)",
        breaks: &[MOVES],
        size: "race-steal2-notask-noread",
    },
    Rule {
        name: THE_ACK_WAITS_FOR_REPLIES_TO_BE_CHECKED,
        entry: "S-CLUSTER-01",
        says: "a node acks only once every reply it decided under older rules has had its check (G-DRAIN, a reply)",
        breaks: &[REPLIES],
        size: "race",
    },
    Rule {
        name: A_COUNT_NEEDS_THE_OWNERS_STORED_SNAPSHOT,
        entry: "S-CLUSTER-01",
        says: "an actor counts through its owner only once that owner's first snapshot is stored (G-COUNT)",
        breaks: &[MOVES],
        size: "race",
    },
    Rule {
        name: A_COUNT_NEEDS_THE_OWNERS_ACK,
        entry: "S-CLUSTER-01",
        says: "an actor counts through its owner only once that owner has acked (G-COUNT)",
        breaks: &[MOVES, REPLIES, READS],
        size: "race",
    },
    Rule {
        name: A_HAND_OFF_WAITS_FOR_ITS_WRITE,
        entry: "S-CLUSTER-01",
        says: "an actor is handed off clean only with nothing on its way",
        breaks: &[MOVES],
        size: "race",
    },
    Rule {
        name: NO_COUNT_OR_ANSWER_BEFORE_THE_SWAP,
        entry: "S-CLUSTER-01",
        says: "nothing is counted and nothing answered before the pointer has moved",
        breaks: &[MOVES, REPLIES, READS],
        size: "race",
    },
    Rule {
        name: A_REPLY_CHECKS_THE_OWNER,
        entry: "S-CLUSTER-05, section 0",
        says: "a handler's reply leaves only if the owner record still names its node and epoch (G-RECHECK)",
        breaks: &[REPLIES, READS],
        size: "race",
    },
    Rule {
        name: A_REPLY_WAITS_UNTIL_WHAT_IT_COVERS_IS_STORED,
        entry: "S-CLUSTER-05, section 0",
        says: "a reply check begins only once the write it covers is stored (G-STORED)",
        breaks: &[MOVES, REPLY_KEPT],
        size: "race",
    },
    Rule {
        name: A_REPLY_JOINS_NO_CHECK_ALREADY_PASSED,
        entry: "section 0",
        says: "a reply ready after a check passed waits for the next check (G-FREEZE)",
        breaks: &[READS],
        size: "race-slow-nomove",
    },
    Rule {
        name: A_TASK_REPLY_CHECKS_THE_OWNER,
        entry: "S-POLICY-04, S-READ-06, section 0",
        says: "a node-local task's reply, a stream page or a client's wait, leaves only through the same owner check",
        breaks: &[READS],
        size: "race",
    },
    Rule {
        name: A_LIFE_STORES_ITS_RECORD_BEFORE_IT_CLAIMS,
        entry: "S-CLUSTER-01",
        says: "a life's node record is stored before its first claim, so a list read later shows it",
        breaks: &[MOVES, REPLIES, READS],
        size: "race-join-nomove-notask",
    },
    Rule {
        name: THE_LIST_IS_READ_AFTER_THE_SWAP,
        entry: "S-CLUSTER-01",
        says: "the control holder lists node records only once the pointer has moved",
        breaks: &[MOVES, REPLIES, READS],
        size: "race-join-nomove-notask",
    },
    Rule {
        name: THE_LIST_KEEPS_EVERY_LIFE,
        entry: "S-CLUSTER-01",
        says: "the list shows every life whose record was stored, a crashed one too, until its actors are dealt with",
        breaks: &[MOVES],
        size: "base",
    },
    Rule {
        name: THE_ACK_WAITS_FOR_FENCED_HANDLERS,
        entry: "S-CLUSTER-01, DESIGN.md runtime ask 2",
        says: "a node acks only once no handler of a fenced activation, started under older rules, is still running (G-DRAIN, a fenced handler)",
        breaks: &[MOVES],
        size: "race",
    },
];

#[derive(Clone, Debug)]
pub struct Size {
    pub name: String,
    /// Every life the run may have. A restart is a new life, as the host gives each boot its own identity.
    pub nodes: usize,
    /// How many of the lives start later: after a crash, or, with `join`, at any moment.
    pub spares: usize,
    pub join: bool,
    pub actors: usize,
    pub changes: u8,
    pub change_tries: u8,
    pub moves: u8,
    pub reads: u8,
    pub tasks: u8,
    pub steals: u8,
    pub crashes: u8,
    pub handoffs: u8,
    /// The reply leaves in a step of its own after its check, which G-FREEZE needs to be tested.
    pub slow_reply: bool,
}

#[derive(Clone, Debug)]
pub struct Barrier {
    pub size: Size,
    pub without: Option<&'static str>,
}

/// A record in an actor's log. `rules` is the change it was decided under. A change's id is never reused. `late` is
/// ghost: it landed under rules older than the answer.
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

/// A reply that wrote nothing: a handler's or a node-local task's. `stale` is ghost: it was decided after an answer,
/// under older rules.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Reply {
    pub rules: u8,
    pub stale: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Doing {
    Move,
    Change,
    Read,
}

/// A handler between its start and its return. It decides under `rules`, what its node had adopted when it started.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Running {
    pub doing: Doing,
    pub rules: u8,
    pub stale: bool,
}

/// A decided record the node has sent and not yet had a reply check for.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct WrittenRecord {
    pub record: Record,
    pub landed: bool,
}

/// One node's activation of one actor. One handler runs at a time, and the replies it and a task gave wait here for
/// their check.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Hold {
    pub epoch: u8,
    pub stage: Stage,
    pub running: Option<Running>,
    pub written: Option<WrittenRecord>,
    pub read: Option<Reply>,
    pub task: Option<Reply>,
    pub passed_move: Option<Record>,
    pub passed_read: Option<Reply>,
    pub passed_task: Option<Reply>,
    /// On the control actor: the newest change in this holder's view, the newest one whose reply check has passed,
    /// the actors counted for it and the lives listed for it, one bit each (memory, lost with the holder).
    pub view_change: u8,
    pub changes_in_view: u8,
    pub released_change: u8,
    pub counted: u8,
    pub listed: Option<u8>,
}

impl Hold {
    fn new(epoch: u8, stage: Stage) -> Self {
        Hold {
            epoch,
            stage,
            running: None,
            written: None,
            read: None,
            task: None,
            passed_move: None,
            passed_read: None,
            passed_task: None,
            view_change: 0,
            changes_in_view: 0,
            released_change: 0,
            counted: 0,
            listed: None,
        }
    }

    fn passed_open(&self) -> bool {
        self.passed_move.is_some() || self.passed_read.is_some() || self.passed_task.is_some()
    }
}

/// One process life.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Node {
    pub started: bool,
    pub up: bool,
    /// Its node record is stored, so a listing begun from now on shows it.
    pub recorded: bool,
    pub adopted: u8,
    pub acked: u8,
    pub holds: Vec<Option<Hold>>,
    /// Handlers of this life's fenced activations still running (BA-1): each write it will make, not yet on its way. Its
    /// activation is gone, so nothing calls it back; `OrphanSends` is its return. Kept in order, so a state has one form.
    pub orphaned: Vec<Upload>,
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
    pub tasks: u8,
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
    Start { node: usize },
    StoreRecord { node: usize },
    Claim { node: usize, actor: usize },
    Recover { node: usize, actor: usize },
    StartMove { node: usize, actor: usize },
    StartChange { node: usize },
    StartRead { node: usize, actor: usize },
    Return { node: usize, actor: usize },
    DecideTask { node: usize, actor: usize },
    StoreReceive { upload: usize },
    LoseUpload { upload: usize },
    ReplyCheck { node: usize, actor: usize },
    Release { node: usize, actor: usize },
    Publish { node: usize },
    Adopt { node: usize },
    Ack { node: usize },
    ListNodes { node: usize },
    CountActor { node: usize, actor: usize },
    Answer { node: usize },
    HandOff { node: usize, actor: usize },
    Crash { node: usize },
    /// A fenced activation's handler returns, and its write goes on its way.
    OrphanSends { node: usize, orphan: usize },
}

impl Barrier {
    pub fn has(&self, rule: &str) -> bool {
        self.without != Some(rule)
    }

    /// `restore(a)` of protocol 4.9: the list in the snapshot of the newest epoch that has one, then the rest of that area.
    pub fn restore(state: &State, actor: usize) -> Vec<Record> {
        let newest = state.actors[actor]
            .areas
            .iter()
            .rev()
            .find(|area| area.snapshot.is_some());
        let Some(area) = newest else { return vec![] };
        let mut list = area.snapshot.clone().unwrap_or_default();
        list.extend(area.records.iter().copied());
        list
    }

    fn hold(state: &State, node: usize, actor: usize) -> Option<&Hold> {
        state.nodes[node].holds[actor].as_ref()
    }

    /// The hold, if this node is past its snapshot on this actor (protocol: Holder).
    fn serving(state: &State, node: usize, actor: usize) -> Option<&Hold> {
        Self::hold(state, node, actor).filter(|hold| hold.stage == Stage::Serving)
    }

    fn owner_is_serving(state: &State, actor: usize) -> bool {
        let bucket = &state.actors[actor];
        let holds_current =
            |owner: u8| Self::hold(state, owner as usize, actor).is_some_and(|h| h.epoch == bucket.epoch);
        bucket.owner.is_some_and(holds_current)
    }

    /// Every life on this holder's list has acked this change.
    fn every_listed_life_acked(state: &State, hold: &Hold, change: u8) -> bool {
        hold.listed.is_some_and(|mask| {
            state
                .nodes
                .iter()
                .enumerate()
                .all(|(index, node)| mask & (1 << index) == 0 || node.acked >= change)
        })
    }

    /// What a node may read as the current change: only what the pointer names, which only a checked change moves.
    fn readable_change(&self, state: &State) -> u8 {
        if !self.has(A_NODE_ADOPTS_ONLY_WHAT_THE_POINTER_NAMES) {
            let stored = Self::restore(state, CONTROL)
                .iter()
                .filter(|record| record.is_change)
                .map(|record| record.id)
                .max();
            return stored.unwrap_or(0).max(state.pointer);
        }
        state.pointer
    }

    fn snapshot_stored_at(state: &State, actor: usize, epoch: u8) -> bool {
        state.actors[actor]
            .areas
            .iter()
            .any(|area| area.epoch == epoch && area.snapshot.is_some())
    }

    fn send(next: &mut State, node: usize, actor: usize, epoch: u8, what: Written) {
        next.wire.push(Upload {
            actor: actor as u8,
            epoch,
            node: node as u8,
            what,
        });
        next.wire.sort();
    }

    /// What a handler still running when its activation ends will write when it returns, under the rules it started with.
    /// A reply it would give is never given.
    fn orphan_write(next: &mut State, node: usize, actor: usize, hold: &Hold) -> Option<Upload> {
        let running = hold.running.filter(|running| running.doing != Doing::Read)?;
        let record = Record {
            id: next.next_id,
            is_change: running.doing == Doing::Change,
            rules: running.rules,
            late: false,
        };
        next.next_id += 1;
        Some(Upload {
            actor: actor as u8,
            epoch: hold.epoch,
            node: node as u8,
            what: Written::Record(record),
        })
    }

    /// A handler still running when its activation is fenced goes on running, with its node, until it returns
    /// (`OrphanSends`): runtime ask 2, "A handler still running after a fence counts as not ended".
    fn orphan(next: &mut State, node: usize, actor: usize, hold: &Hold) {
        if let Some(upload) = Self::orphan_write(next, node, actor, hold) {
            let orphaned = &mut next.nodes[node].orphaned;
            orphaned.push(upload);
            orphaned.sort();
        }
    }

    /// A crashed life's running handler may still write, as `../barrier-on-host-asks` has it: its write goes on its way
    /// at once, since a life that is down acks nothing and its upload may land at any later moment or never.
    fn orphan_on_the_wire(next: &mut State, node: usize, actor: usize, hold: &Hold) {
        if let Some(upload) = Self::orphan_write(next, node, actor, hold) {
            next.wire.push(upload);
            next.wire.sort();
        }
    }

    /// A fenced activation's handler returns: its write goes on its way under the rules it started with.
    fn orphan_sends(&self, state: &State, node: usize, orphan: usize) -> Option<State> {
        state.nodes[node].orphaned.get(orphan)?;
        let mut next = state.clone();
        let upload = next.nodes[node].orphaned.remove(orphan);
        next.wire.push(upload);
        next.wire.sort();
        Some(next)
    }

    /// The activation ends: a reply check that failed, or a claim of the same actor by the same node. What it wrote
    /// keeps its unknown outcome.
    fn fence(next: &mut State, node: usize, actor: usize) {
        if let Some(hold) = next.nodes[node].holds[actor].take() {
            Self::orphan(next, node, actor, &hold);
        }
    }

    /// A life starts with nothing: a restart after a crash, or, with `join`, a node joining while the others serve.
    fn start(&self, state: &State, node: usize) -> Option<State> {
        let live = self.size.nodes - self.size.spares;
        let full = state.nodes.iter().filter(|other| other.up).count() >= live;
        if state.nodes[node].started || (full && !self.size.join) {
            return None;
        }
        let mut next = state.clone();
        let this = &mut next.nodes[node];
        this.started = true;
        this.up = true;
        this.recorded = self.has(A_LIFE_STORES_ITS_RECORD_BEFORE_IT_CLAIMS);
        Some(next)
    }

    /// Without its rule only: a life's record lands some time after the life began.
    fn store_record(&self, state: &State, node: usize) -> Option<State> {
        let this = &state.nodes[node];
        if self.has(A_LIFE_STORES_ITS_RECORD_BEFORE_IT_CLAIMS) || !this.started || this.recorded {
            return None;
        }
        let mut next = state.clone();
        next.nodes[node].recorded = true;
        Some(next)
    }

    /// Acquire: a conditional write of the owner record, next epoch. A claim from a serving owner is a steal. The host
    /// would wait out the owner's lease; no safety here rests on that wait.
    fn claim(&self, state: &State, node: usize, actor: usize) -> Option<State> {
        let this = &state.nodes[node];
        let bucket = &state.actors[actor];
        let holds_it = Self::hold(state, node, actor).is_some_and(|hold| hold.epoch == bucket.epoch);
        if !this.up || holds_it || (!this.recorded && self.has(A_LIFE_STORES_ITS_RECORD_BEFORE_IT_CLAIMS)) {
            return None;
        }
        let mut next = state.clone();
        if Self::owner_is_serving(state, actor) {
            if state.steals >= self.size.steals {
                return None;
            }
            next.steals += 1;
        }
        Self::fence(&mut next, node, actor);
        let epoch = bucket.epoch + 1;
        next.actors[actor].owner = Some(node as u8);
        next.actors[actor].epoch = epoch;
        next.nodes[node].holds[actor] = Some(Hold::new(epoch, Stage::Claimed));
        Some(next)
    }

    /// Recover with G-ADOPT: once it holds the actor, the node reads the pointer, then restores, then sends its snapshot
    /// as the first record of its epoch.
    fn recover(&self, state: &State, node: usize, actor: usize) -> Option<State> {
        let epoch = Self::hold(state, node, actor)
            .filter(|hold| hold.stage == Stage::Claimed)?
            .epoch;
        let mut next = state.clone();
        if self.has(A_CLAIM_READS_THE_POINTER_BEFORE_IT_SERVES) {
            next.nodes[node].adopted = next.nodes[node].adopted.max(self.readable_change(state));
        }
        let list = Self::restore(state, actor);
        let hold = next.nodes[node].holds[actor].as_mut()?;
        hold.stage = Stage::Snapshotting;
        hold.view_change = list
            .iter()
            .filter(|record| record.is_change)
            .map(|record| record.id)
            .max()
            .unwrap_or(0);
        hold.changes_in_view = list.iter().filter(|record| record.is_change).count() as u8;
        Self::send(&mut next, node, actor, epoch, Written::Snapshot(list));
        Some(next)
    }

    /// A handler starts, under what its node has adopted now.
    fn start_handler(&self, state: &State, node: usize, actor: usize, doing: Doing) -> Option<State> {
        let hold = Self::serving(state, node, actor).filter(|hold| hold.running.is_none())?;
        let mut next = state.clone();
        match doing {
            Doing::Move => {
                if actor == CONTROL || hold.written.is_some() || state.moves >= self.size.moves {
                    return None;
                }
                next.moves += 1;
            }
            // Request at c (4.1): a client's `Change`, tried again if a snapshot dropped an earlier try.
            Doing::Change => {
                if actor != CONTROL
                    || hold.written.is_some()
                    || hold.changes_in_view >= self.size.changes
                    || state.change_tries >= self.size.change_tries
                {
                    return None;
                }
                next.change_tries += 1;
            }
            Doing::Read => {
                if actor == CONTROL || hold.read.is_some() || state.reads >= self.size.reads {
                    return None;
                }
                next.reads += 1;
            }
        }
        let rules = state.nodes[node].adopted;
        let running = Running {
            doing,
            rules,
            stale: rules < state.answered,
        };
        next.nodes[node].holds[actor].as_mut()?.running = Some(running);
        Some(next)
    }

    /// The reply, once a check passed, a reply ready now may join only the next one (G-FREEZE).
    fn joins_a_passed_check(&self, hold: &Hold) -> bool {
        !self.has(A_REPLY_JOINS_NO_CHECK_ALREADY_PASSED) && hold.passed_open()
    }

    /// The handler returns. A move or a change is written and sent at once; a reply waits for its check.
    fn finish(&self, state: &State, node: usize, actor: usize) -> Option<State> {
        let hold = Self::hold(state, node, actor)?;
        let running = hold.running?;
        let (epoch, joins) = (hold.epoch, self.joins_a_passed_check(hold));
        let mut next = state.clone();
        if running.doing == Doing::Read {
            let reply = Reply {
                rules: running.rules,
                stale: running.stale,
            };
            let hold = next.nodes[node].holds[actor].as_mut()?;
            hold.running = None;
            if joins && hold.passed_read.is_none() {
                hold.passed_read = Some(reply);
            } else {
                hold.read = Some(reply);
            }
            return Some(next);
        }
        let record = Record {
            id: next.next_id,
            is_change: running.doing == Doing::Change,
            rules: running.rules,
            late: false,
        };
        next.next_id += 1;
        let hold = next.nodes[node].holds[actor].as_mut()?;
        hold.running = None;
        hold.written = Some(WrittenRecord { record, landed: false });
        Self::send(&mut next, node, actor, epoch, Written::Record(record));
        Some(next)
    }

    /// A node-local task's reply (a stream page, a client's wait), decided under what the node has adopted. It is no
    /// handler, so it runs beside one.
    fn decide_task(&self, state: &State, node: usize, actor: usize) -> Option<State> {
        let hold =
            Self::serving(state, node, actor).filter(|hold| hold.task.is_none() && hold.passed_task.is_none())?;
        if actor == CONTROL || state.tasks >= self.size.tasks {
            return None;
        }
        let rules = state.nodes[node].adopted;
        let reply = Reply {
            rules,
            stale: rules < state.answered,
        };
        let joins = self.joins_a_passed_check(hold);
        let mut next = state.clone();
        next.tasks += 1;
        if !self.has(A_TASK_REPLY_CHECKS_THE_OWNER) {
            next.stale_read_answered |= reply.stale;
            return Some(next);
        }
        let hold = next.nodes[node].holds[actor].as_mut()?;
        if joins {
            hold.passed_task = Some(reply);
        } else {
            hold.task = Some(reply);
        }
        Some(next)
    }

    /// StoreReceive: no epoch check, into the epoch's own area.
    fn store_receive(&self, state: &State, upload: usize) -> Option<State> {
        let landing = state.wire.get(upload)?.clone();
        let (actor, epoch, node) = (landing.actor as usize, landing.epoch, landing.node as usize);
        let mut next = state.clone();
        next.wire.remove(upload);
        let areas = &mut next.actors[actor].areas;
        let place = areas.iter().position(|area| area.epoch >= epoch).unwrap_or(areas.len());
        if areas.get(place).is_none_or(|area| area.epoch != epoch) {
            areas.insert(
                place,
                Area {
                    epoch,
                    snapshot: None,
                    records: vec![],
                },
            );
        }
        let hold = next.nodes[node].holds[actor]
            .as_mut()
            .filter(|hold| hold.epoch == epoch);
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
                    if let Some(written) = hold.written.as_mut().filter(|written| written.record.id == record.id) {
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

    /// Recheck (G-RECHECK): one read of the owner record, begun after what it covers is stored. It passes only if it
    /// names this node and epoch, and it covers every reply ready when it is sent: a write, a handler's reply, a task's.
    fn reply_check(&self, state: &State, node: usize, actor: usize) -> Option<State> {
        let hold = Self::serving(state, node, actor).filter(|hold| !hold.passed_open())?;
        let written = hold.written;
        if written.is_some_and(|w| !w.landed) && self.has(A_REPLY_WAITS_UNTIL_WHAT_IT_COVERS_IS_STORED) {
            return None;
        }
        if written.is_none() && hold.read.is_none() && hold.task.is_none() && hold.view_change == hold.released_change {
            return None;
        }
        let bucket = &state.actors[actor];
        let names_this_holder = bucket.owner == Some(node as u8) && bucket.epoch == hold.epoch;
        let mut next = state.clone();
        if !names_this_holder && self.has(A_REPLY_CHECKS_THE_OWNER) {
            Self::fence(&mut next, node, actor);
            return Some(next);
        }
        let rules = written
            .map(|w| w.record.rules)
            .into_iter()
            .chain(hold.read.map(|r| r.rules))
            .chain(hold.task.map(|r| r.rules));
        next.old_rules_reply_passed |= rules.min().is_some_and(|rules| rules < state.answered);
        if let Some(w) = written {
            next.passed_ids |= 1 << w.record.id;
        }
        let hold = next.nodes[node].holds[actor].as_mut()?;
        hold.passed_move = written.map(|w| w.record).filter(|record| !record.is_change);
        hold.passed_read = hold.read.take();
        hold.passed_task = hold.task.take();
        hold.written = None;
        if hold.released_change != hold.view_change {
            hold.released_change = hold.view_change;
            hold.counted = 0;
            hold.listed = None;
        }
        if self.size.slow_reply {
            return Some(next);
        }
        Self::release(&next, node, actor).or(Some(next))
    }

    /// The reply leaves. Its timing decides nothing: the check above already passed.
    fn release(state: &State, node: usize, actor: usize) -> Option<State> {
        let hold = Self::hold(state, node, actor).filter(|hold| hold.passed_open())?;
        let (passed_move, passed_read, passed_task) = (hold.passed_move, hold.passed_read, hold.passed_task);
        let mut next = state.clone();
        if let Some(record) = passed_move {
            next.replied_ids |= 1 << record.id;
        }
        next.stale_read_answered |= passed_read.is_some_and(|r| r.stale) || passed_task.is_some_and(|r| r.stale);
        let hold = next.nodes[node].holds[actor].as_mut()?;
        hold.passed_move = None;
        hold.passed_read = None;
        hold.passed_task = None;
        Some(next)
    }

    /// The pointer swap: a conditional write of the app's pointer, only after the change's reply check has passed.
    fn publish(&self, state: &State, node: usize) -> Option<State> {
        let hold = Self::hold(state, node, CONTROL)?;
        let change = if self.has(ONLY_A_CHECKED_CHANGE_MOVES_THE_POINTER) {
            hold.released_change
        } else {
            hold.view_change
        };
        if change <= state.pointer {
            return None;
        }
        let mut next = state.clone();
        next.pointer = change;
        Some(next)
    }

    /// Adopt: every handler and task the node starts from here on decides under the pointer's change. Nothing already
    /// started is called back; the ack waits for it.
    fn adopt(&self, state: &State, node: usize) -> Option<State> {
        let readable = self.readable_change(state);
        if !state.nodes[node].up || state.nodes[node].adopted >= readable {
            return None;
        }
        let mut next = state.clone();
        next.nodes[node].adopted = readable;
        Some(next)
    }

    /// Ack with G-DRAIN: nothing this node started under older rules is still running, on its way or waiting for its
    /// check. A fenced activation's write counts too.
    fn ack(&self, state: &State, node: usize) -> Option<State> {
        let this = &state.nodes[node];
        if !this.up || this.acked >= this.adopted {
            return None;
        }
        let change = this.adopted;
        let old = |rules: u8| rules < change;
        let on_the_wire = state.wire.iter().any(|upload| {
            upload.node == node as u8 && matches!(upload.what, Written::Record(record) if old(record.rules))
        });
        let holds = || this.holds.iter().flatten();
        let unchecked = holds().any(|hold| {
            hold.written.is_some_and(|w| old(w.record.rules))
                || hold.read.is_some_and(|r| old(r.rules))
                || hold.task.is_some_and(|r| old(r.rules))
        });
        let running = holds().any(|hold| hold.running.is_some_and(|r| old(r.rules)));
        let fenced_running = this
            .orphaned
            .iter()
            .any(|upload| matches!(upload.what, Written::Record(record) if old(record.rules)));
        if (on_the_wire && self.has(THE_ACK_WAITS_FOR_WRITES_ON_THE_WIRE))
            || (unchecked && self.has(THE_ACK_WAITS_FOR_REPLIES_TO_BE_CHECKED))
            || (running && self.has(THE_ACK_WAITS_FOR_RUNNING_HANDLERS))
            || (fenced_running && self.has(THE_ACK_WAITS_FOR_FENCED_HANDLERS))
        {
            return None;
        }
        let mut next = state.clone();
        next.nodes[node].acked = change;
        Some(next)
    }

    /// The holder lists node records for its released change, once, after the swap. A life that stores its record
    /// later is not on it, and reads the pointer on every claim.
    fn list_nodes(&self, state: &State, node: usize) -> Option<State> {
        let hold = Self::serving(state, node, CONTROL)?;
        let change = hold.released_change;
        if change == 0 || change <= state.answered || hold.listed.is_some() {
            return None;
        }
        if state.pointer < change && self.has(THE_LIST_IS_READ_AFTER_THE_SWAP) {
            return None;
        }
        let keeps_every_life = self.has(THE_LIST_KEEPS_EVERY_LIFE);
        let mask = state
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, life)| life.recorded && (life.up || keeps_every_life))
            .fold(0u8, |mask, (index, _)| mask | (1 << index));
        let mut next = state.clone();
        next.nodes[node].holds[CONTROL].as_mut()?.listed = Some(mask);
        Some(next)
    }

    /// BarrierScan (G-COUNT): an actor counts through its current owner's ack and that owner's stored snapshot, or if
    /// it was handed off clean. Run only while a listed life has not acked.
    fn count_actor(&self, state: &State, node: usize, actor: usize) -> Option<State> {
        let hold = Self::serving(state, node, CONTROL)?;
        let change = hold.released_change;
        if change == 0
            || change <= state.answered
            || hold.counted & (1 << actor) != 0
            || Self::every_listed_life_acked(state, hold, change)
        {
            return None;
        }
        if state.pointer < change && self.has(NO_COUNT_OR_ANSWER_BEFORE_THE_SWAP) {
            return None;
        }
        let bucket = &state.actors[actor];
        if let Some(owner) = bucket.owner {
            let acked = state.nodes[owner as usize].acked >= change || !self.has(A_COUNT_NEEDS_THE_OWNERS_ACK);
            let stored = Self::snapshot_stored_at(state, actor, bucket.epoch)
                || !self.has(A_COUNT_NEEDS_THE_OWNERS_STORED_SNAPSHOT);
            if !acked || !stored {
                return None;
            }
        }
        let mut next = state.clone();
        next.nodes[node].holds[CONTROL].as_mut()?.counted |= 1 << actor;
        Some(next)
    }

    /// Barrier: the answer. Every listed life has acked, or every actor is counted. It reads no owner record: a
    /// replaced holder can only repeat what a passed check already made final.
    fn answer(&self, state: &State, node: usize) -> Option<State> {
        let hold = Self::serving(state, node, CONTROL)?;
        let change = hold.released_change;
        if change <= state.answered || (state.pointer < change && self.has(NO_COUNT_OR_ANSWER_BEFORE_THE_SWAP)) {
            return None;
        }
        let by_acks = Self::every_listed_life_acked(state, hold, change);
        let all_counted = (0..self.size.actors).all(|actor| hold.counted & (1 << actor) != 0);
        if !by_acks && !all_counted {
            return None;
        }
        let mut next = state.clone();
        next.answered = change;
        next.answered_by_acks |= by_acks;
        next.answered_after_takeover |= !by_acks;
        Some(next)
    }

    /// Unload: a clean hand-off to no owner, with nothing running and nothing on its way. c is never unloaded.
    fn hand_off(&self, state: &State, node: usize, actor: usize) -> Option<State> {
        let idle = |h: &&Hold| h.running.is_none() && h.read.is_none() && h.task.is_none() && !h.passed_open();
        let hold = Self::serving(state, node, actor).filter(idle)?;
        let bucket = &state.actors[actor];
        if actor == CONTROL
            || state.handoffs >= self.size.handoffs
            || bucket.owner != Some(node as u8)
            || bucket.epoch != hold.epoch
            || (hold.written.is_some() && self.has(A_HAND_OFF_WAITS_FOR_ITS_WRITE))
        {
            return None;
        }
        let mut next = state.clone();
        next.handoffs += 1;
        next.actors[actor].owner = None;
        next.nodes[node].holds[actor] = None;
        Some(next)
    }

    /// Crash: the life ends. What it has on the wire may still land, and a handler it was running may still write; its
    /// ack stays where it was sent. Some life must be left to carry on.
    fn crash(&self, state: &State, node: usize) -> Option<State> {
        if !state.nodes[node].up || state.crashes >= self.size.crashes {
            return None;
        }
        let can_carry_on = |other: &Node| other.up || !other.started;
        if !state
            .nodes
            .iter()
            .enumerate()
            .any(|(index, other)| index != node && can_carry_on(other))
        {
            return None;
        }
        let mut next = state.clone();
        next.crashes += 1;
        for actor in 0..self.size.actors {
            if let Some(hold) = next.nodes[node].holds[actor].take() {
                Self::orphan_on_the_wire(&mut next, node, actor, &hold);
            }
        }
        // Its fenced activations' handlers, still running, may still write too.
        let orphaned = std::mem::take(&mut next.nodes[node].orphaned);
        next.wire.extend(orphaned);
        next.wire.sort();
        let this = &mut next.nodes[node];
        this.up = false;
        this.adopted = 0;
        Some(next)
    }

    fn apply(&self, state: &State, step: Step) -> Option<State> {
        match step {
            Step::Start { node } => self.start(state, node),
            Step::StoreRecord { node } => self.store_record(state, node),
            Step::Claim { node, actor } => self.claim(state, node, actor),
            Step::Recover { node, actor } => self.recover(state, node, actor),
            Step::StartMove { node, actor } => self.start_handler(state, node, actor, Doing::Move),
            Step::StartChange { node } => self.start_handler(state, node, CONTROL, Doing::Change),
            Step::StartRead { node, actor } => self.start_handler(state, node, actor, Doing::Read),
            Step::Return { node, actor } => self.finish(state, node, actor),
            Step::DecideTask { node, actor } => self.decide_task(state, node, actor),
            Step::StoreReceive { upload } => self.store_receive(state, upload),
            Step::LoseUpload { upload } => self.lose_upload(state, upload),
            Step::ReplyCheck { node, actor } => self.reply_check(state, node, actor),
            Step::Release { node, actor } => Self::release(state, node, actor),
            Step::Publish { node } => self.publish(state, node),
            Step::Adopt { node } => self.adopt(state, node),
            Step::Ack { node } => self.ack(state, node),
            Step::ListNodes { node } => self.list_nodes(state, node),
            Step::CountActor { node, actor } => self.count_actor(state, node, actor),
            Step::Answer { node } => self.answer(state, node),
            Step::HandOff { node, actor } => self.hand_off(state, node, actor),
            Step::Crash { node } => self.crash(state, node),
            Step::OrphanSends { node, orphan } => self.orphan_sends(state, node, orphan),
        }
    }

    fn all_steps(&self, state: &State, out: &mut Vec<Step>) {
        for node in 0..self.size.nodes {
            for actor in 0..self.size.actors {
                out.push(Step::Claim { node, actor });
                out.push(Step::Recover { node, actor });
                out.push(Step::StartMove { node, actor });
                out.push(Step::StartRead { node, actor });
                out.push(Step::Return { node, actor });
                out.push(Step::DecideTask { node, actor });
                out.push(Step::ReplyCheck { node, actor });
                out.push(Step::Release { node, actor });
                out.push(Step::CountActor { node, actor });
                out.push(Step::HandOff { node, actor });
            }
            out.push(Step::Start { node });
            out.push(Step::StoreRecord { node });
            out.push(Step::StartChange { node });
            out.push(Step::Publish { node });
            out.push(Step::Adopt { node });
            out.push(Step::Ack { node });
            out.push(Step::ListNodes { node });
            out.push(Step::Answer { node });
            out.push(Step::Crash { node });
            for orphan in 0..state.nodes[node].orphaned.len() {
                out.push(Step::OrphanSends { node, orphan });
            }
        }
        for upload in 0..state.wire.len() {
            out.push(Step::StoreReceive { upload });
            out.push(Step::LoseUpload { upload });
        }
    }

    /// True if some step can still run. `each_change_is_eventually_answered` reads this, and the `cycles` command shows
    /// no state reaches itself, so every run ends.
    pub fn some_step_is_enabled(&self, state: &State) -> bool {
        let mut steps = Vec::new();
        self.all_steps(state, &mut steps);
        steps.into_iter().any(|step| self.apply(state, step).is_some())
    }
}

impl Model for Barrier {
    type State = State;
    type Action = Step;

    /// The actors start spread over the live nodes at epoch 1, each with its snapshot stored: c on n0, the next actor on
    /// the last live node. This cuts runs only: the same state is reached from an empty bucket with no fault.
    fn init_states(&self) -> Vec<State> {
        let live = self.size.nodes - self.size.spares;
        let starts_on = |actor: usize| if actor == 1 { live - 1 } else { 0 };
        let actors = (0..self.size.actors)
            .map(|actor| ActorInBucket {
                owner: Some(starts_on(actor) as u8),
                epoch: 1,
                areas: vec![Area {
                    epoch: 1,
                    snapshot: Some(vec![]),
                    records: vec![],
                }],
            })
            .collect();
        let nodes = (0..self.size.nodes)
            .map(|node| Node {
                started: node < live,
                up: node < live,
                recorded: node < live,
                adopted: 0,
                acked: 0,
                holds: (0..self.size.actors)
                    .map(|actor| (starts_on(actor) == node).then(|| Hold::new(1, Stage::Serving)))
                    .collect(),
                orphaned: vec![],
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
            tasks: 0,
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
        props::all(self)
    }
}

impl Small for Barrier {
    fn title() -> &'static str {
        "barrier-on-host-asks-held-model"
    }

    fn rules() -> &'static [Rule] {
        RULES
    }

    /// A size is words joined by `-`, each changing `base`: 2 live nodes, c and one actor b, 1 change with 2 tries, 1
    /// move, 1 read, 1 task reply, 1 steal, 1 crash, 1 hand-off. `default` is the size the checks run.
    fn at(size: &str, sets: &[(String, u32)], without: Option<&'static str>) -> Option<Self> {
        let mut chosen = Size {
            name: size.into(),
            nodes: 2,
            spares: 0,
            join: false,
            actors: 2,
            changes: 1,
            change_tries: 2,
            moves: 1,
            reads: 1,
            tasks: 1,
            steals: 1,
            crashes: 1,
            handoffs: 1,
            slow_reply: false,
        };
        // Two words stand for others: `default` for `join-nocrash`, and `race`, where most rules' races run, for `nocrash`.
        let mut words = vec![];
        for word in size.split('-') {
            match word {
                "default" => words.extend(["join", "nocrash"]),
                "race" => words.push("nocrash"),
                other => words.push(other),
            }
        }
        for word in words {
            match word {
                "base" => {}
                // A life that may start while every other life is up: a node joining.
                "join" => {
                    chosen.nodes += 1;
                    chosen.spares += 1;
                    chosen.join = true;
                }
                // A life that starts only after another crashed: a restart.
                "spare" => {
                    chosen.nodes += 1;
                    chosen.spares += 1;
                }
                "n3" => chosen.nodes += 1,
                "g" => chosen.actors = 3,
                "two" => {
                    chosen.changes = 2;
                    chosen.change_tries = 3;
                }
                "m2" => chosen.moves = 2,
                "r2" => chosen.reads = 2,
                "t2" => chosen.tasks = 2,
                "steal2" => chosen.steals = 2,
                "slow" => chosen.slow_reply = true,
                "nocrash" => chosen.crashes = 0,
                "nohandoff" => chosen.handoffs = 0,
                "nomove" => chosen.moves = 0,
                "noread" => chosen.reads = 0,
                "notask" => chosen.tasks = 0,
                // One node at a time: its restart is a second life.
                "one" => {
                    chosen.nodes = 2;
                    chosen.spares = 1;
                    chosen.steals = 0;
                    chosen.handoffs = 0;
                }
                _ => return None,
            }
        }
        for (name, number) in sets {
            let number = u8::try_from(*number).ok()?;
            match name.as_str() {
                "MOVES" => chosen.moves = number,
                "READS" => chosen.reads = number,
                "TASKS" => chosen.tasks = number,
                "STEALS" => chosen.steals = number,
                "CRASHES" => chosen.crashes = number,
                "HANDOFFS" => chosen.handoffs = number,
                _ => return None,
            }
            chosen.name = format!("{} + {name}={number}", chosen.name);
        }
        if chosen.nodes > 8 || chosen.actors > 8 || chosen.spares >= chosen.nodes {
            return None;
        }
        Some(Self { size: chosen, without })
    }

    fn describe(&self) -> String {
        let c = &self.size;
        format!(
            "size {} ({} lives, {} later{}, {} actors, {} change, {} tries, {} moves, {} reads, {} task replies, {} steals, {} crashes, {} hand-offs{}){}",
            c.name,
            c.nodes,
            c.spares,
            if c.join { " and joining" } else { "" },
            c.actors,
            c.changes,
            c.change_tries,
            c.moves,
            c.reads,
            c.tasks,
            c.steals,
            c.crashes,
            c.handoffs,
            if c.slow_reply { ", slow reply" } else { "" },
            self.without.map_or(String::new(), |rule| format!(", without {rule}")),
        )
    }
}
