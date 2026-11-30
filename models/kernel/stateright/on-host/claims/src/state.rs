//! What the claims model's state is (kernel protocol 3) and its constants (2.1, 2.2). Nothing here
//! acts on the state: the steps are in model.rs, what only the search needs in bookkeeping.rs and
//! search.rs.
//!
//! The order of the fields and of the enum variants is part of the state, so do not reorder them:
//! the derived Ord keeps the wire sorted, and the checker's fingerprint hashes fields in this order.

pub type Node = u8;
pub type Epoch = u8;
/// A position in an actor's log. A log's length is the position it fills next.
pub type Position = u8;
/// The key k a client sends with a request.
pub type ClientKey = u8;
/// An index into the fixed workload (`Config::workload`).
pub type WorkItem = u8;
/// A reading of a node's clock, or its offset from true time (0 unless WINDOW is set).
pub type ClockTime = i8;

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
/// FENCE: AtAppend | RecheckOwnerBeforeReply (DIFF-03). The second value, the main case of this model,
/// needs NEW_OWNER_SNAPSHOT = BeforeFirstReply (2.2), so it brings that too. LOG_DESIGN does not apply
/// under it: the three designs refine a store that fences, and this store does not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fence { AtAppend, RecheckOwnerBeforeReply }

// ------------------------------------------------------------------ switches that are not 2.2 choices
// Each is a reading of the protocol text or a candidate fix; a result that switches one names it.

/// ADOPT: F4Default (4.5, G-DRAIN, the protocol since 1 November, Verus finding F4: Adopt clears inflight
/// only when it holds a part Adopt drops) | AsWritten (the text before it: whenever it drops a part for a)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdoptRule { F4Default, AsWritten }
/// GOTCLAIM_SEEN: Unexpired | ExpiredOrNot, the two readings of GotClaim's "k not in its seen" (4.4)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeenReading { Unexpired, ExpiredOrNot }
/// FIX: FreshRepeat (4.4, the protocol since 1 November: G-FRESH, then a repeat answered as Request
/// would) | Fresh (G-FRESH alone, not the protocol) | Off (neither: the text before; RESULTS.md, finding 1)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GotClaimFix { FreshRepeat, Fresh, Off }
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
pub enum ClaimIdForm { Slot, NoSlot }
/// RECHECK: On (G-RECHECK, 4.9: under FENCE's second value a node answers, replies or sends only after a
/// read of the epoch record finds its own epoch) | Off (not the protocol: the store's write is enough).
/// Off shows what the fence at the reply is for; it acts in no step under FENCE's first value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecheckRule { On, Off }

// ------------------------------------------------------------------ 3.1 the app, reduced

/// g holds record P, b holds record B (each actor here has its one record of type T), the registry
/// actor reg holds T's unique key, the control actor c holds the uses of one one-time grant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Actor { G, B, Registry, Control }
impl Actor {
    pub fn index(self) -> usize { self as usize }
}

/// A slot: value i of the unique key at reg, or use i of the grant at c.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Slot { Value(u8), Use(u8) }
impl Slot {
    /// The holder actor h that keeps this slot's claim (4.4).
    pub fn holder_actor(self) -> Actor { if matches!(self, Slot::Value(_)) { Actor::Registry } else { Actor::Control } }
    pub fn index(self) -> usize { match self { Slot::Value(i) | Slot::Use(i) => i as usize } }
}

/// A claim id ck: digest(a, k, h, s, epoch, p) of the claiming attempt (4.1 Request); the holder actor
/// h is the slot's. Under CLAIM_ID = NoSlot, the slot is always Value(0): digest(a, k, epoch, p).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ClaimId { pub actor: Actor, pub key: ClientKey, pub epoch: Epoch, pub position: Position, pub slot: Slot }

/// A client operation on the actor's own record: Create(the value it gives, if any), Close, Spend(use).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ClientOp { Create(Option<u8>), Close, Spend(u8) }

/// The GiveUp(x, u) message of actor `from`'s Close, whose client key is `key`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct GiveUpId { pub from: Actor, pub key: ClientKey }

// ------------------------------------------------------------------ 3.2 records

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum RecordOp {
    Client(ClientOp, Option<ClaimId>), // a client move, with the claim it carries
    Claim(ClaimId, Slot),
    Bind(ClaimId),
    Release(ClaimId),
    Abandon(ClaimId),
    Apply(GiveUpId),   // reg decides a GiveUp; allowed(GiveUp) is true, so every decision is Apply
    Outcome(GiveUpId), // the sender journals the GiveUp's outcome, applied
    Snap(Epoch, Position), // FENCE's second value: the first record of an epoch's area; the restored list it carries is that area and length
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum RecordKey {
    Client(ClientKey),
    Claim(ClaimId),
    Abandon(ClaimId),
    Bind(ClaimId),
    Release(ClaimId),
    Decide(GiveUpId),
    Outcome(GiveUpId),
    Snap(Epoch),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Record {
    pub epoch: Epoch,
    pub key: RecordKey,
    pub op: RecordOp,
    pub at: ClockTime,     // the holder's clock (0 unless WINDOW is set)
    pub under_lease: bool, // ghost, for LS-1
}
impl Record {
    /// The record's fingerprint f: the client operation it commits, if it is a client move.
    pub fn fingerprint(&self) -> Option<ClientOp> {
        if let RecordOp::Client(op, _) = self.op { Some(op) } else { None }
    }
    /// The claim this client move carries, with the slot it claims.
    pub fn carried_claim(&self) -> Option<(ClaimId, Slot)> {
        match self.op {
            RecordOp::Client(ClientOp::Create(Some(value)), Some(claim)) => Some((claim, Slot::Value(value))),
            RecordOp::Client(ClientOp::Spend(use_index), Some(claim)) => Some((claim, Slot::Use(use_index))),
            _ => None,
        }
    }
}

/// The actor's one record, as fold reads it. Open(the value it gives, the claim its create carries).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum RecordState { Absent, Open(Option<u8>, Option<ClaimId>), Closed }

/// S.hold[s]: what a holder actor's log says about one slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Hold { Free, Claimed(ClaimId), Bound(ClaimId) }
impl Hold {
    pub fn claim(self) -> Option<ClaimId> {
        match self { Hold::Free => None, Hold::Claimed(claim) | Hold::Bound(claim) => Some(claim) }
    }
}

/// One entry of the dedup index: key -> (position, fingerprint, at).
#[derive(Clone, Copy, Debug)]
pub struct SeenEntry { pub key: RecordKey, pub position: Position, pub fingerprint: Option<ClientOp>, pub at: ClockTime }

/// The GiveUp of this actor's Close, and whether its outcome is still to come.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OwnGiveUp { pub id: GiveUpId, pub pending: bool }

/// fold(L) (3.2), the parts the claim steps read.
#[derive(Clone, Debug)]
pub struct FoldedLog {
    pub record: RecordState,
    pub seen: Vec<SeenEntry>,
    pub give_up: Option<OwnGiveUp>,
    pub carried: Vec<ClaimId>,
    pub abandoned: Vec<ClaimId>,
    pub hold: [Hold; 2], // reg: [u]; c: the uses
}

// ------------------------------------------------------------------ 3.3 to 3.5 state

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub enum Role { #[default] Follower, Recovering, Holder }

/// inflight[n][a]: the one part of an append whose fate the node does not know yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Inflight { pub position: Position, pub record: Record }

/// pend[n][a]: the claim, and the workload item waiting for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PendingClaim { pub claim: ClaimId, pub item: WorkItem }

/// A node's per-actor state. The view is a length: by S-3 and SC-6 (both proven in Verus) the
/// state it folds to is that of store.log[a][0..view_len), whatever snapshot it was loaded from.
/// Under FENCE's second value the list has no one log to sit in: it is `view_area`'s list, cut at view_len.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct NodeActor {
    pub role: Role,
    pub epoch: Epoch,
    pub view_len: Position,
    pub inflight: Option<Inflight>,
    pub pending_claim: Option<PendingClaim>,
    pub view_area: Epoch,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct NodeState {
    pub up: bool,
    pub leased: bool,
    pub clock_offset: ClockTime,
    pub actors: [NodeActor; 4], // indexed by Actor
}

/// store.area[a][e] (3.10, FENCE's second value): what the store took for one epoch. Its first record is
/// the epoch's Snap. An area with no record is not kept.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct StoreArea { pub epoch: Epoch, pub records: Vec<Record> }

/// What the store keeps for one actor: its log, its epoch and the node that owns it. Under FENCE's
/// second value `areas` is what the store holds, oldest epoch first, and `log` is restore(a), computed
/// from it, so that every property that names store.log[a] reads restore(a), as 5.1 says.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct ActorInStore { pub log: Vec<Record>, pub epoch: Epoch, pub owner: Option<Node>, pub areas: Vec<StoreArea> }

impl ActorInStore {
    /// The records the store took for this epoch.
    pub fn area(&self, epoch: Epoch) -> &[Record] {
        self.areas.iter().find(|area| area.epoch == epoch).map_or(&[], |area| &area.records)
    }
    /// The highest epoch's area that starts with a Snap (4.9). Every kept area does, by G-POS.
    pub fn restored_area(&self) -> Epoch { self.areas.last().map_or(0, |area| area.epoch) }
    /// The length of the list the epoch's Snap carries.
    pub fn snap_length(&self, epoch: Epoch) -> Position {
        match self.area(epoch).first().map(|record| record.op) {
            Some(RecordOp::Snap(_, length)) => length,
            _ => 0,
        }
    }
    /// The list an area stands for, cut at this length: the Snap's list, then the rest of the area.
    /// Positions are positions in this list; the Snap itself has none.
    pub fn list_of(&self, epoch: Epoch, length: Position) -> Vec<Record> {
        let records = self.area(epoch);
        let Some(RecordOp::Snap(earlier_area, carried)) = records.first().map(|record| record.op) else { return vec![] };
        let mut list = self.list_of(earlier_area, carried);
        let own_records = (length as usize).saturating_sub(carried as usize).min(records.len() - 1);
        list.extend_from_slice(&records[1..1 + own_records]);
        list
    }
    /// restore(a) (4.9): the whole list of the restored area.
    pub fn restore(&self) -> Vec<Record> { self.list_of(self.restored_area(), Position::MAX) }
}

/// The attempt number t of R-21 (`asked[n][a]`, 3.4) is kept as one bit: true while t is the number of
/// the latest attempt with its claim id. GotClaim only tests t2 = t against `pend`, whose attempt is
/// the latest with its claim id, and the attempts with one claim id are made one after another by the
/// one node that holds its epoch (SC-1(a), proven in Verus); so the bit loses nothing. Under
/// ATTEMPT_TAKEN = Off no step reads it, and the proposed S-2(g) reads it as whether the answer is true of
/// the latest attempt (bookkeeping.rs).
pub const LATEST_ATTEMPT: bool = true;
pub const OLDER_ATTEMPT: bool = false;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ClaimResult { Granted, Taken(Actor, bool), Released } // Taken's bool: LATEST_ATTEMPT or OLDER_ATTEMPT

/// What a CheckAnswer says.
pub const BOUND: bool = true;
pub const ABANDONED: bool = false;

/// wire (3.5), with the protocol's names: ClaimRequest is ClaimReq, ClaimAnswer is ClaimAns,
/// CheckAnswer is CheckAns, GiveUp is Msg and GiveUpReply is MsgReply.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Message {
    Append(Node, Actor, Epoch, Position, Record), // one part; MAX_BATCH = 1
    ClaimRequest(ClaimId, Slot, bool),            // bool: LATEST_ATTEMPT or OLDER_ATTEMPT (R-21)
    ClaimAnswer(ClaimId, ClaimResult),
    Check(ClaimId),
    CheckAnswer(ClaimId, bool), // bool: BOUND or ABANDONED
    GiveUp(GiveUpId),
    GiveUpReply(GiveUpId), // applied
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ConflictReason { Different, Exists, HeldBy(Actor) }

/// An answer to a client: (actor, key, operation, ...).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Answer {
    Receipt(Actor, ClientKey, ClientOp, Position),
    Conflict(Actor, ClientKey, ClientOp, ConflictReason),
    Refused(Actor, ClientKey, ClientOp, Position, ClockTime), // ..., L, the clock it was decided at
}

/// A set kept as a sorted Vec.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Set<T>(pub Vec<T>);
impl<T> Default for Set<T> {
    fn default() -> Self { Set(Vec::new()) }
}
impl<T: Ord + Copy> Set<T> {
    pub fn contains(&self, item: &T) -> bool { self.0.binary_search(item).is_ok() }
    pub fn insert(&mut self, item: T) {
        if let Err(place) = self.0.binary_search(&item) { self.0.insert(place, item) }
    }
    pub fn remove(&mut self, item: &T) {
        if let Ok(place) = self.0.binary_search(item) { self.0.remove(place); }
    }
    pub fn iter(&self) -> std::slice::Iter<'_, T> { self.0.iter() }
}

/// The whole state of one run of the kernel, reduced to what the claim steps read.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct KernelState {
    pub store: Vec<ActorInStore>, // indexed by Actor
    pub nodes: Vec<NodeState>,
    pub wire: Set<Message>,
    pub now: u8,
    pub answers: Set<Answer>,
    pub still_retried: u8, // liveness: workload items still retried (bit i)
    pub excused: u8,       // liveness: creates answered in a way that breaks L-8's premise (bit i)
    pub second_round_from: [Option<u8>; 3], // ROUNDS 2: reg's log length when item i's client began its second round
    pub sends_used: [u8; 6],                // CLIENT_RETRY's second value: send ids used per item
    pub bounded_steps_taken: [u8; 7],       // indexed by CRASHES .. SKEWS below
    pub broken_conditions: u8,              // ghost: the bits in bookkeeping.rs
    pub give_up_reply_lost: bool,           // ghost, for M-3's witness: a GiveUp's reply was lost
    pub rechecked: Set<(Actor, RecordKey)>, // ghost, FENCE's second value: the records whose Recheck found their epoch current
}

/// The kinds of step a check bound limits.
pub const CRASHES: usize = 0;
pub const STEALS: usize = 1;
pub const DROPS: usize = 2;
pub const LAPSES: usize = 3;
pub const ADOPTS: usize = 4;
pub const RELOADS: usize = 5;
pub const SKEWS: usize = 6;

impl KernelState {
    pub fn store_of(&self, actor: Actor) -> &ActorInStore { &self.store[actor.index()] }
    pub fn log_of(&self, actor: Actor) -> &[Record] { &self.store[actor.index()].log }
    pub fn node(&self, node: Node) -> &NodeState { &self.nodes[node as usize] }
    pub fn node_mut(&mut self, node: Node) -> &mut NodeState { &mut self.nodes[node as usize] }
    pub fn node_actor(&self, node: Node, actor: Actor) -> NodeActor { self.node(node).actors[actor.index()] }
    pub fn node_actor_mut(&mut self, node: Node, actor: Actor) -> &mut NodeActor {
        &mut self.node_mut(node).actors[actor.index()]
    }
}

// ------------------------------------------------------------------ constants

/// Which question a run asks: safety properties, liveness goals where a run ends, or under fairness.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckKind { Safety, Quiescence, Fair }

#[derive(Clone, Debug)]
pub struct Config {
    pub size: String,
    pub nodes: u8,
    pub actors: Vec<Actor>,
    pub grant_uses: u8,                              // GRANT_USES
    pub values: u8,                                  // VALUES: u, and in one size a second value
    pub workload: Vec<(Actor, ClientKey, ClientOp)>, // the fixed workload
    pub records_start_open: bool,                    // P and B start open
    pub start_held: bool,                            // start with every actor held at epoch 1 (README, reduction 12)
    pub window: Option<ClockTime>,                   // WINDOW (none: keys never expire, and there is no time)
    pub skew: ClockTime,
    pub max_time: u8,
    pub bounded_step_limits: [u8; 7], // bounds, indexed as KernelState::bounded_steps_taken
    pub max_log: u8,                  // most records in one actor's log (a check bound; safety only)
    pub max_sends: u8,
    pub unique_key: UniqueKey,
    pub client_retry: ClientRetry,
    pub msg_send: MsgSend,
    pub takeover: Takeover,
    pub log_design: LogDesign,
    pub fence: Fence,
    pub recheck: RecheckRule,
    pub adopt: AdoptRule,
    pub gotclaim_seen: SeenReading,
    pub fix: GotClaimFix,
    pub grant: GrantRule,
    pub attempt_taken: AttemptTaken,
    pub claim_id: ClaimIdForm,
    pub rounds: u8, // liveness: rounds of retries per request (1, or 2: a client may send again after an answer)
    pub check: CheckKind,
}
