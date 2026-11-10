//! Sections 3.3 to 3.5 of the protocol: the store, each node and the wire. State the search
//! needs but no protocol step reads (ghost fields, state identity) is explained in search.rs.
//!
//! The order of the fields and enum variants here is part of the search: it decides how the
//! wire sorts and which renaming of nodes symmetry keeps (search.rs, R17), so moving one can
//! move a state count.

use crate::config::*;
use crate::records::*;
use crate::search::WitnessGhost;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Role { Follower, Recovering, Holder }

/// inflight[n][a] (3.4): the one part of an append whose fate the node does not know yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct InFlightPart { pub position: Position, pub record: Record }

/// One node's state for one actor. Its view is the first `view.length` records of what it
/// loaded, of which those before `snapshot_position` (j0) came through a snapshot (R3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ActorOnNode {
    pub role: Role,
    pub epoch: Epoch,
    pub snapshot_position: Position,
    pub view: View,
    pub in_flight: Option<InFlightPart>,
}

impl ActorOnNode {
    pub const FOLLOWER: ActorOnNode =
        ActorOnNode { role: Role::Follower, epoch: 0, snapshot_position: 0, view: EMPTY_VIEW, in_flight: None };

    pub fn is_recovering_or_holder(&self) -> bool {
        self.role != Role::Follower
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeState {
    pub up: bool,
    pub clock_offset: Time,
    pub adopted_version: Version,
    pub last_poll: Time, // CHANGE_TAKES_EFFECT = WithinPollPeriod: its clock at its last poll
    pub actors: [ActorOnNode; 3],
}

/// store.area[a][e] (4.9): one epoch's records under FENCE's second value. Its first record is
/// the Snap of that epoch's owner, so an area exists once its Snap has landed, and `records` is
/// the list that Snap carries followed by the rest of the area. Positions are positions in it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Area {
    pub epoch: Epoch,
    pub records: Vec<Record>,
}

/// The store's state for one actor (3.3). Under FENCE's second value `log` stays empty, and an
/// actor's history is restore(a), the records of its last area (`history`).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct ActorStore {
    pub log: Vec<Record>,
    pub areas: Vec<Area>, // sorted by epoch
    pub epoch: Epoch,
    pub owner: Option<Node>,
    pub snapshot_position: Position, // store.snapPos; store.snapState is fold(log[0..snapPos)) (R3)
    pub base: Position,
    pub put_times: Vec<Time>, // ghost putAt, kept only under CHANGE_TAKES_EFFECT = WithinPollPeriod
}

impl ActorStore {
    /// store.log[a]; under FENCE's second value restore(a) (4.9): the list in the Snap that starts
    /// the highest epoch's area that starts with one, followed by the rest of that area.
    pub fn history(&self) -> &[Record] {
        self.areas.last().map_or(&self.log, |area| &area.records)
    }
    pub fn area(&self, epoch: Epoch) -> Option<&Area> {
        self.areas.iter().find(|area| area.epoch == epoch)
    }
    /// load(a) (3.3): what a node reads to load the actor. The view stands for the records as
    /// they are now, so a part that lands later is not in it.
    pub fn load(&self) -> View {
        View { area_epoch: self.areas.last().map_or(0, |area| area.epoch), length: self.history().len() as Position }
    }
    /// The records a view stands for.
    pub fn records_of(&self, view: View) -> &[Record] {
        let records: &[Record] = if view.area_epoch == 0 { &self.log } else { self.area(view.area_epoch).map_or(&[], |area| &area.records) };
        &records[..view.length as usize]
    }
    /// Later owners' Snaps have made this epoch's area one no restore reads.
    pub fn is_cut_off(&self, epoch: Epoch) -> bool {
        self.areas.last().is_some_and(|area| area.epoch > epoch)
    }
    /// The next restore cannot lose what is in this one: the current epoch's Snap is stored.
    pub fn history_is_settled(&self) -> bool {
        self.areas.is_empty() || self.areas.last().is_some_and(|area| area.epoch == self.epoch)
    }
}

/// One entry of the wire (3.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum WireEntry {
    Append { node: Node, actor: Actor, epoch: Epoch, position: Position, record: Record }, // one part per append (R10)
    Message(Message),
    Reply(Message, MessageOutcome), // MsgReply
}

#[derive(Clone, Debug)]
pub struct KernelState {
    pub now: Time,
    pub control_version: Version, // fold(load(c)).ver: changes c has committed (CHANGES 1)
    pub change_requested: bool, // the Change was requested by MAX_TIME and its commit has not landed (R5)
    pub other_app_version: Version, // store.ver2
    pub stores: [ActorStore; 3],
    pub nodes: Vec<NodeState>,
    pub wire: Vec<WireEntry>, // a set, kept sorted
    // counters for the check bounds
    pub crashes: u8,
    pub steals: u8,
    pub drops: u8,
    pub skews: u8,
    pub deploys: u8,
    // ghost state, explained in search.rs
    pub kernel_sends: Vec<MessageId>, // every kernel send of a message (MSG_SEND = AtMostOnce)
    pub change_confirmed_at: Time, // true time of the change's confirm (WithinPollPeriod)
    pub wire_violations: u8, // BAD_REPLY, BAD_MESSAGE
    // MU-1's ghosts of the truth (plant round 2's MF-1), as message id bits (search.rs, id_bit), in
    // state identity always, since a property reads them: each message the sender has journaled
    // unknown, set where its Outcome record is confirmed, and each message a receiver decided after
    // that, set where the decision is made (stage, and a refusal that commits nothing)
    pub unknown_journaled: u64,
    pub decided_after_unknown: u64,
    pub witness: WitnessGhost,
    pub witness_ghost_in_identity: bool, // WITNESS=exact
    pub real_epochs_in_identity: bool,   // WITNESS=epochs (size e4)
}

impl KernelState {
    pub fn is_up(&self, node: Node) -> bool {
        self.nodes[node as usize].up
    }
    pub fn node(&self, node: Node) -> &NodeState {
        &self.nodes[node as usize]
    }
    pub fn node_mut(&mut self, node: Node) -> &mut NodeState {
        &mut self.nodes[node as usize]
    }
    pub fn store(&self, actor: Actor) -> &ActorStore {
        &self.stores[actor as usize]
    }
    pub fn store_mut(&mut self, actor: Actor) -> &mut ActorStore {
        &mut self.stores[actor as usize]
    }
    pub fn actor_on(&self, node: Node, actor: Actor) -> &ActorOnNode {
        &self.nodes[node as usize].actors[actor as usize]
    }
    pub fn actor_on_mut(&mut self, node: Node, actor: Actor) -> &mut ActorOnNode {
        &mut self.nodes[node as usize].actors[actor as usize]
    }
    /// What the properties call store.log[a]: under FENCE's second value, restore(a) (5.1).
    pub fn log_of(&self, actor: Actor) -> &[Record] {
        self.stores[actor as usize].history()
    }
    /// The node is Recovering or Holder under the actor's current epoch.
    pub fn has_current_epoch(&self, node: Node, actor: Actor) -> bool {
        let local = self.actor_on(node, actor);
        local.is_recovering_or_holder() && local.epoch == self.store(actor).epoch
    }
    /// clock(n) (3.7).
    pub fn clock_of(&self, node: Node) -> Time {
        self.now + self.node(node).clock_offset
    }
    pub fn on_wire(&self, entry: &WireEntry) -> bool {
        self.wire.binary_search(entry).is_ok()
    }
    /// Adds to the wire: adding what is already there changes nothing (3.5).
    pub fn send(&mut self, entry: WireEntry) {
        if let Err(i) = self.wire.binary_search(&entry) {
            self.wire.insert(i, entry);
        }
    }
    /// G-LOAD: the view is load(a), from the store.
    pub fn load_view_from_store(&mut self, node: Node, actor: Actor) {
        let store = self.store(actor);
        let (snapshot_position, view) = (store.snapshot_position, store.load());
        let local = self.actor_on_mut(node, actor);
        (local.snapshot_position, local.view) = (snapshot_position, view);
    }
}
