//! The calls model: outside calls through the egress door, kernel protocol section 4.6,
//! in full, with the rest of the kernel reduced to what those steps read and what can
//! change it, and calling modules as durable functions (decisions 28 to 30, S-MODULE-11).
//! README.md lists each reduction with its citation. The main case is the fence at the reply:
//! FENCE = RecheckOwnerBeforeReply, the sizes named reply-*.
//!
//! The file follows the protocol: the constants (2), the records and their fold (3.2), the
//! state (3.3 to 3.6), the guards, then one function per step (4). A step reads as a list of
//! plain conditions, with the protocol's guard name (G-...) beside the condition it names, so
//! a plant is a one-line change. G-EPOCH, G-POS and G-BEGIN are functions that the pruning
//! calls too, so a plant of one changes both. What exists only for the search (ghost state,
//! failed-property bits, pruning, renaming nodes) is in search_machinery.rs. What only a calling
//! module's run needs is in calling_module.rs, so that a reversal of decision 28 deletes it whole.
//!
//! The order of a type's fields and variants is part of the model: the wire and the renaming of
//! nodes sort by it, and a state is hashed field by field. Moving one can change a state count.
//!
//! calls-held, beside ../calls (C-11's default: new beside old), adds one step: a destination's
//! status query may stop answering for good (`StatusQueryHangs`, bounded by MAX_HANGS, 0 unless a
//! size names it), after which only QueryTimeout ends the wait (K-4 of the second plant round,
//! ../../plant-round-2/RESULTS-2.md). With MAX_HANGS 0 no state changes. Its other additions, K-1
//! to K-3, are properties, in properties.rs.

use crate::calling_module::*;
use crate::properties;
use crate::search_machinery::{FaultCounts, GhostState, LogFoldCache, StepEvent};
use stateright::{Model, Property};
use std::borrow::Cow;
use std::sync::Arc;

pub type Node = u8;
pub type Epoch = u8;
/// A position in the log.
pub type Position = u8;
/// An attempt's number j, from 1. A handler's send under FromHandlerCode is attempt 0.
pub type Attempt = u8;
/// A destination's index in Config::destinations.
pub type DestinationId = u8;
/// A client key: 1 is k1.
pub type ClientKey = u8;
/// A request's index in CallsModel::client_requests.
pub type RequestIndex = u8;
/// A door call's place in its run, from 1 (S-MODULE-11). 0 is a plain call, or the run itself.
pub type Place = u8;
/// A digest of a door call's request. A plain call has none: 0.
pub type RequestDigest = u8;
/// A call's key, which is also its id q (3.1, 3.2, R-13): a digest of the move's actor, the move's
/// key, the commit's position in that actor's log and the step, stored in the commit. A calling
/// module's call adds its place in the run, which that call's attempts share (S-MODULE-11). This
/// slice has one actor and one effect per move, so the actor and the step are the same in every
/// key and are left out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CallKey { pub client_key: ClientKey, pub position: Position, pub place: Place }
pub type CallId = CallKey;
/// A run's id is the key its Run move stored.
pub type RunId = CallKey;

impl CallKey {
    /// The key of a run's door call: the effect's stored key plus its place.
    pub fn at_place(self, place: Place) -> CallKey { CallKey { place, ..self } }
    /// Both keys come from one move: a run and its door calls count as one effect in flight.
    pub fn is_of_the_same_move(&self, other: &CallKey) -> bool {
        self.client_key == other.client_key && self.position == other.position
    }
}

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

/// FENCE: AtAppend | RecheckOwnerBeforeReply (DIFF-03). The second value needs NEW_OWNER_SNAPSHOT's
/// second, BeforeFirstReply, so it brings it. It is the runtime's fence and this model's main case.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Fence { #[default] AtAppend, RecheckOwnerBeforeReply }

/// LOG_DESIGN: PerNodeLogSealed | ZoneFollowers | Raft
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum LogDesign { #[default] PerNodeLogSealed, ZoneFollowers, Raft }

// ---------------------------------------------------------------- 2.1 constants

/// A destination's declarations (3.6). `honours_keys` changes only `performed`, which nothing
/// reads (README, reduction 11); it is kept so that the label names the declarations run.
#[derive(Clone, Copy, Debug)]
pub struct Destination { pub name: &'static str, pub honours_keys: bool, pub has_status_query: bool, pub at_most_once: bool }

/// Which properties a run checks: the safety ones, liveness as quiescence or under fairness, or
/// the safety ones and quiescence in one search.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckKind { Safety, Quiescence, Fair, SafetyAndQuiescence }

/// The constants of a run.
#[derive(Clone, Debug)]
pub struct Config {
    /// The size's name, as the label prints it.
    pub size: String,
    /// NODES = {n0 ..}
    pub nodes: u8,
    /// DESTS
    pub destinations: Vec<Destination>,
    /// Request k(i+1) is the i-th of these.
    pub workload: Vec<ClientMove>,
    /// CALL_TRIES
    pub call_tries: u8,
    pub max_crashes: u8,
    pub max_steals: u8,
    /// Another actor's takeover fencing b (README, reduction 9).
    pub max_fences: u8,
    pub max_drops: u8,
    /// An active node's lease running out or being revoked.
    pub max_lapses: u8,
    /// A destination's status query that stops answering for good (K-4), so a query asked of it
    /// ends only by QueryTimeout. 0 unless a size names it.
    pub max_hangs: u8,
    /// Start at 3.9, with Create(B) as request k0.
    pub start_empty: bool,
    pub outside_call: OutsideCall,
    pub call_unknown: CallUnknown,
    pub takeover: Takeover,
    pub fence: Fence,
    pub log_design: LogDesign,
    pub check: CheckKind,
}

// ---------------------------------------------------------------- 3.2 records and fold

/// How an attempt ended: `res` in End(q, j, res). AnswerMore is an answer that tells a paging
/// module there is another page; only a run's first call gets one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CallResult { Answer, Transient, Unknown, AnswerMore }

/// What a status query answered. Failed is read as NotDone (4.6), so NotDone stands for both.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum StatusResult { Done, NotDone }

/// calls[q].state in 3.2's fold.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CallPhase { Idle, Started(Attempt), Answered, Failed, Unknown }

/// What a run's function returned. RequestDiffered is the kernel's, not the function's: a replay
/// asked for something other than its journal holds (S-MODULE-11).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum RunResult { Complete, Incomplete, RequestDiffered }

/// The move the spec picks for a run's result (decision 29's fourth rule).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SpecMove { TakeTheAnswer, TakeTheFailurePath }

/// What a client asks for. A move's key is made when a holder stages it, from the position it fills.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ClientMove { Create, Call(DestinationId), Run(DestinationId) }

/// A record's `op`. Late is LateAnswer(q) of 3.10. Run asks for a calling module's run. DoorCall
/// journals a run's call's start and first attempt, with its request's digest. RunEnd journals
/// the run's final outcome with the move it feeds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum RecordOp {
    Create,
    Call(DestinationId, CallKey),
    Begin(CallId, Attempt),
    End(CallId, Attempt, CallResult),
    Settle(CallId),
    Late(CallId),
    Unsettled(CallId),
    Run(DestinationId, RunId),
    DoorCall(CallId, RequestDigest),
    RunEnd(RunId, RunResult, SpecMove),
}

/// A record's key: a client key, or the fixed digest of a call step's cause (3.2). A DoorCall's
/// key is that of its Begin(q, 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum RecordKey { Client(ClientKey), Begin(CallId, Attempt), End(CallId, Attempt), Settle(CallId), Late(CallId), Unsettled(CallId), RunEnd(RunId) }

/// A record (3.2). `by` and `leased` are ghost, for the properties only.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Record { pub epoch: Epoch, pub key: RecordKey, pub op: RecordOp, pub by: Node, pub leased: bool }

impl Record {
    /// This record journals the start of attempt j of call q: its Begin, or for a door call's
    /// first attempt, its DoorCall.
    pub fn starts_attempt(&self, call_id: CallId, attempt: Attempt) -> bool {
        self.op == RecordOp::Begin(call_id, attempt) || (attempt == 1 && matches!(self.op, RecordOp::DoorCall(started, _) if started == call_id))
    }

    /// The fingerprint's op (3.2): what the client asked for, for a client move.
    pub fn client_move(&self) -> Option<ClientMove> {
        match self.op {
            RecordOp::Create => Some(ClientMove::Create),
            RecordOp::Call(destination, _) => Some(ClientMove::Call(destination)),
            RecordOp::Run(destination, _) => Some(ClientMove::Run(destination)),
            _ => None,
        }
    }
}

/// One entry of calls in 3.2's fold. `last` is the result of the last End.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CallState { pub destination: DestinationId, pub key: CallKey, pub tries: u8, pub phase: CallPhase, pub last: Option<CallResult>, pub request: RequestDigest }

impl CallState {
    /// In flight: started, or idle with tries >= 1, waiting for its next attempt (3.2).
    pub fn is_in_flight(&self) -> bool {
        matches!(self.phase, CallPhase::Started(_)) || (self.phase == CallPhase::Idle && self.tries >= 1)
    }
    pub fn has_ended(&self) -> bool {
        matches!(self.phase, CallPhase::Answered | CallPhase::Failed | CallPhase::Unknown)
    }
    /// Idle after `attempt` ended unknown: Query, GotStatus and Settle act on this.
    pub fn waits_for_status_of(&self, attempt: Attempt) -> bool {
        self.phase == CallPhase::Idle && self.tries == attempt && self.last == Some(CallResult::Unknown)
    }
    /// What the door's function returns to a run's function, once this call has its final
    /// outcome: the reply, failed or unknown. A status query's done with no body reaches it as
    /// unknown (S-MODULE-11).
    pub fn reply_to_the_function(&self) -> Option<DoorReply> {
        match (self.phase, self.last) {
            (CallPhase::Answered, Some(CallResult::AnswerMore)) => Some(DoorReply::MorePages),
            (CallPhase::Answered, Some(CallResult::Answer)) => Some(DoorReply::LastPage),
            (CallPhase::Answered, _) | (CallPhase::Unknown, _) => Some(DoorReply::Unknown),
            (CallPhase::Failed, _) => Some(DoorReply::Failed),
            _ => None,
        }
    }
}

/// fold(L): the parts of 3.2's fold the calls read. B is the one record; it starts absent.
#[derive(Clone, Debug, Default)]
pub struct FoldedLog { pub b_is_open: bool, pub seen: Vec<(RecordKey, usize)>, pub calls: Vec<(CallId, CallState)>, pub runs: Vec<(RunId, RunState)> }

impl FoldedLog {
    /// The position `seen` holds for a key.
    pub fn position_of(&self, key: RecordKey) -> Option<usize> {
        self.seen.iter().find(|entry| entry.0 == key).map(|entry| entry.1)
    }
    pub fn call(&self, call_id: CallId) -> Option<CallState> {
        self.calls.iter().find(|entry| entry.0 == call_id).map(|entry| entry.1)
    }
    fn call_mut(&mut self, call_id: CallId) -> Option<&mut CallState> {
        self.calls.iter_mut().find(|entry| entry.0 == call_id).map(|entry| &mut entry.1)
    }
    /// One round of fold(L)'s loop (3.2): applies the record at `position`.
    pub fn apply(&mut self, model: &CallsModel, position: usize, record: &Record) {
        if self.position_of(record.key).is_none() {
            self.seen.push((record.key, position));
        }
        match record.op {
            RecordOp::Create => self.b_is_open = true,
            RecordOp::Call(destination, key) => {
                let call = CallState { destination, key, tries: 0, phase: CallPhase::Idle, last: None, request: 0 };
                self.calls.push((key, call));
            }
            RecordOp::Run(destination, run) => self.runs.push((run, RunState { destination, result: None })),
            RecordOp::DoorCall(call_id, request) => {
                let destination = self.run(call_id.at_place(0)).map_or(0, |run| run.destination);
                let call = CallState { destination, key: call_id, tries: 1, phase: CallPhase::Started(1), last: None, request };
                self.calls.push((call_id, call));
            }
            RecordOp::RunEnd(run, result, _) => if let Some(entry) = self.runs.iter_mut().find(|entry| entry.0 == run) {
                entry.1.result = Some(result);
            },
            RecordOp::Begin(call_id, attempt) => if let Some(call) = self.call_mut(call_id) {
                (call.phase, call.tries) = (CallPhase::Started(attempt), attempt);
            },
            RecordOp::End(call_id, attempt, result) => if let Some(call) = self.call_mut(call_id) {
                (call.last, call.phase) = (Some(result), model.phase_after_end(call.destination, attempt, result));
            },
            RecordOp::Settle(call_id) => if let Some(call) = self.call_mut(call_id) { call.phase = CallPhase::Answered },
            RecordOp::Unsettled(call_id) => if let Some(call) = self.call_mut(call_id) { call.phase = CallPhase::Unknown },
            RecordOp::Late(_) => {} // the answer is recorded beside the failed outcome
        }
    }
}

/// fold(L) (3.2).
pub fn fold(model: &CallsModel, log: &[Record]) -> FoldedLog {
    let mut folded = FoldedLog::default();
    for (position, record) in log.iter().enumerate() {
        folded.apply(model, position, record);
    }
    folded
}

/// valid(S, r) (3.2): the check of a record at the position it fills.
pub fn record_is_valid(model: &CallsModel, folded: &FoldedLog, record: &Record) -> bool {
    if folded.position_of(record.key).is_some() { return false; } // G-DEDUP
    match record.op {
        RecordOp::Create => !folded.b_is_open,
        RecordOp::Call(..) | RecordOp::Run(..) => folded.b_is_open && matches!(record.key, RecordKey::Client(_)),
        RecordOp::Begin(call_id, attempt) => {
            let next_attempt_of_an_idle_call = folded.call(call_id).is_some_and(|call| {
                call.phase == CallPhase::Idle && attempt == call.tries + 1 && attempt <= model.config.call_tries
            });
            next_attempt_of_an_idle_call && !folded.another_effect_is_in_flight(call_id) // G-ONE
        }
        RecordOp::DoorCall(call_id, _) => {
            let run_is_open = folded.run(call_id.at_place(0)).is_some_and(|run| run.result.is_none());
            let earlier_places_have_ended = (1..call_id.place).all(|place| {
                folded.call(call_id.at_place(place)).is_some_and(|call| call.has_ended())
            });
            run_is_open && earlier_places_have_ended && folded.call(call_id).is_none() && !folded.another_effect_is_in_flight(call_id) // G-ONE
        }
        RecordOp::RunEnd(run, ..) => {
            let run_is_open = folded.run(run).is_some_and(|state| state.result.is_none());
            run_is_open && folded.calls.iter().all(|(call_id, call)| !call_id.is_of_the_same_move(&run) || call.has_ended())
        }
        RecordOp::End(call_id, attempt, _) => {
            folded.call(call_id).is_some_and(|call| call.phase == CallPhase::Started(attempt))
        }
        RecordOp::Settle(call_id) => {
            folded.call(call_id).is_some_and(|call| call.phase == CallPhase::Idle && call.last == Some(CallResult::Unknown))
        }
        RecordOp::Unsettled(call_id) => folded.call(call_id).is_some_and(|call| {
            call.phase == CallPhase::Idle && call.tries == model.config.call_tries && call.last == Some(CallResult::Unknown)
        }),
        RecordOp::Late(call_id) => folded.call(call_id).is_some_and(|call| call.phase == CallPhase::Failed),
    }
}

// ---------------------------------------------------------------- 3.3 - 3.6 state

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Role { Follower, Recovering, Holder }

/// The wire (3.5): Append(n, e, p, r) is one part; the rest are the egress door's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Message {
    Append(Node, Epoch, Position, Record),
    CallReq(DestinationId, CallKey, Attempt),
    CallAns(CallKey, Attempt, CallResult),
    StatusReq(DestinationId, CallKey, Attempt),
    StatusAns(CallKey, Attempt, StatusResult),
}

/// Each node (3.4). Crash restarts the node at once (README), so every node is up. `view_length`
/// is len(view[n][b]): the view is store.log[0..view_length] (S-3, proven). `leased` is
/// clock(n) < lease[n].L. `inflight` is the one part whose fate the node does not know yet, with
/// its position. `began`, `called` and `queried` are the attempts of 3.4, as (call, attempt).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct NodeState {
    pub role: Role,
    pub epoch: Epoch,
    pub view_length: u8,
    pub inflight: Option<(Position, Record)>,
    pub leased: bool,
    pub began: Vec<(CallId, Attempt)>,
    pub called: Vec<(CallId, Attempt)>,
    pub queried: Vec<(CallId, Attempt)>,
}

impl NodeState {
    /// Recovering or Holder, the roles the protocol groups together in Sync, Acquire and SC-1.
    pub fn is_active(&self) -> bool { matches!(self.role, Role::Recovering | Role::Holder) }

    /// A Follower with its memory empty: the start of every node (3.9), and a node after Crash.
    pub fn with_empty_memory() -> NodeState {
        NodeState { role: Role::Follower, epoch: 0, view_length: 0, inflight: None, leased: false, began: vec![], called: vec![], queried: vec![] }
    }
}

/// The store's log, epoch and owner (3.3), the nodes (3.4), the wire (3.5, a set, kept sorted)
/// and done[d] as (destination, key) (3.6). Under FENCE's second value `log` is restore(b) and
/// `highest_snap_epoch` names the highest area that starts with a Snap (4.9): README, reduction 14.
/// `log_fold`, `ghost` and `faults` exist for the search and the properties: search_machinery.rs
/// says what each holds.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct KernelState {
    pub log: Vec<Record>,
    pub log_fold: LogFoldCache,
    pub epoch: Epoch,
    pub owner: Option<Node>,
    pub highest_snap_epoch: Epoch,
    pub nodes: Vec<NodeState>,
    pub wire: Vec<Message>,
    pub done: Vec<(DestinationId, CallKey)>,
    pub ghost: GhostState,
    pub faults: FaultCounts,
}

impl KernelState {
    /// fold(store.log).
    pub fn folded_log(&self) -> &FoldedLog { &self.log_fold.0 }

    /// Holder(n, b) (4): every node is up here.
    pub fn is_holder(&self, node: Node) -> bool { self.nodes[node as usize].role == Role::Holder }

    /// Acquire counts toward MAX_STEALS when the owner is Recovering or Holder (4.1).
    pub fn acquire_would_steal(&self) -> bool {
        self.owner.is_some_and(|owner| {
            let owner_node = &self.nodes[owner as usize];
            owner_node.is_active() && owner_node.epoch == self.epoch
        })
    }

    /// The key the log's Call or Run move of this call stored, with the call's place in its run.
    pub fn stored_key_of_call(&self, call_id: CallId) -> Option<CallKey> {
        self.log.iter().find_map(|record| match record.op {
            RecordOp::Call(_, key) if key == call_id => Some(key),
            RecordOp::Run(_, run) if run.is_of_the_same_move(&call_id) => Some(run.at_place(call_id.place)),
            _ => None,
        })
    }

    /// The destination the log's Call or Run move of this call declared.
    pub fn declared_destination_of_call(&self, call_id: CallId) -> Option<DestinationId> {
        self.log.iter().find_map(|record| match record.op {
            RecordOp::Call(destination, key) if key == call_id => Some(destination),
            RecordOp::Run(destination, run) if run.is_of_the_same_move(&call_id) => Some(destination),
            _ => None,
        })
    }
}

/// Adds to a sorted set.
pub fn insert_sorted<T: Ord>(set: &mut Vec<T>, item: T) {
    if let Err(place) = set.binary_search(&item) {
        set.insert(place, item);
    }
}

/// Looks in a sorted set.
pub fn contains_sorted<T: Ord>(set: &[T], item: &T) -> bool { set.binary_search(item).is_ok() }

/// Only a door call before the module's last can be answered with another page to fetch.
fn answer_can_ask_for_more(call_id: CallId) -> bool { call_id.place >= 1 && call_id.place < MOST_CALLS }

// ---------------------------------------------------------------- guards used outside one step

/// G-EPOCH: each part's epoch is its actor's current epoch.
pub fn part_epoch_is_current(part_epoch: Epoch, store_epoch: Epoch) -> bool {
    part_epoch == store_epoch // G-EPOCH
}

/// G-POS: each part fills exactly its actor's next position.
pub fn part_fills_next_position(position: Position, log_length: usize) -> bool {
    position as usize == log_length // G-POS
}

/// G-BEGIN: send only an attempt this node began, whose Begin its view shows started.
pub fn node_began_attempt_and_sees_it_started(node_state: &NodeState, call_in_view: &CallState, call_id: CallId, attempt: Attempt) -> bool {
    contains_sorted(&node_state.began, &(call_id, attempt)) && call_in_view.phase == CallPhase::Started(attempt) // G-BEGIN
}

// ---------------------------------------------------------------- 4. steps

/// One step. Request names a workload entry. StoreReceive's bool: the reply is delivered.
/// Recover's message: the part recoverTail takes (ZoneFollowers, Raft). Perform's result: Answer
/// or AnswerMore is perform and answer, Unknown perform and reply nothing, Transient perform
/// nothing and answer transient. AnswerStatus's bool: the query fails. Crash includes Restart.
/// Fence is another actor's takeover sealing b's owner's stream. Reload is Unload then Load
/// (README). Recheck acts under FENCE's second value only. StartDoorCall and FinishRun are a
/// run's function asking its actor to journal (S-MODULE-11).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    Request(Node, RequestIndex),
    StoreReceive(Message, bool),
    Sync(Node),
    Acquire(Node),
    Fence,
    Recover(Node, Option<Message>),
    Reload(Node),
    Recheck(Node),
    Begin(Node, CallId),
    SendCall(Node, CallId, Attempt),
    Perform(Message, CallResult),
    EndCall(Node, CallId, Attempt, CallResult),
    Query(Node, CallId),
    AnswerStatus(Message, bool),
    /// The destinations' status query stops answering for good (K-4): a counted fault.
    StatusQueryHangs,
    GotStatus(Node, CallId, Message),
    QueryTimeout(Node, CallId),
    LateAnswer(Node, CallId, Message),
    StartDoorCall(Node, RunId),
    FinishRun(Node, RunId),
    Renew(Node),
    Lapse(Node),
    Crash(Node),
    Drop(Message),
}

pub struct CallsModel {
    pub config: Config,
    /// `--sym`: rename nodes after every step.
    pub rename_nodes: bool,
    /// The client requests: k0 is Create(B), a request only when the run starts empty.
    pub client_requests: Vec<(ClientKey, ClientMove)>,
}

impl CallsModel {
    pub fn new(config: Config, rename_nodes: bool) -> Self {
        let create = config.start_empty.then_some((0, ClientMove::Create));
        let calls = config.workload.iter().enumerate().map(|(index, &client_move)| (index as u8 + 1, client_move));
        let client_requests = create.into_iter().chain(calls).collect();
        CallsModel { config, rename_nodes, client_requests }
    }

    pub fn destination(&self, destination: DestinationId) -> Destination {
        self.config.destinations[destination as usize]
    }

    /// At most once, as CALL_UNKNOWN reads it: no destination is, under FailureAtTimeout.
    pub fn is_at_most_once(&self, destination: DestinationId) -> bool {
        self.destination(destination).at_most_once && self.config.call_unknown == CallUnknown::StaysUnknown
    }

    /// CALL_UNKNOWN's first value: G-QUERY and Query are on.
    pub fn status_queries_are_on(&self) -> bool { self.config.call_unknown == CallUnknown::StaysUnknown }

    /// OUTSIDE_CALL's first value: Begin, SendCall, EndCall and Query run.
    pub fn calls_go_through_the_door(&self) -> bool {
        self.config.outside_call == OutsideCall::KernelAfterConfirm
    }

    /// Whether the workload calls a destination that passes this test.
    pub fn workload_calls(&self, test: fn(&CallsModel, DestinationId) -> bool) -> bool {
        self.config.workload.iter().any(|client_move| match *client_move {
            ClientMove::Call(destination) | ClientMove::Run(destination) => test(self, destination),
            ClientMove::Create => false,
        })
    }

    /// Whether the workload asks for a calling module's run.
    pub fn workload_has_a_run(&self) -> bool {
        self.config.workload.iter().any(|client_move| matches!(client_move, ClientMove::Run(_)))
    }

    /// FENCE's second value: the store takes any epoch's write, and a holder rechecks before replying.
    pub fn holder_rechecks_before_reply(&self) -> bool { self.config.fence == Fence::RecheckOwnerBeforeReply }

    /// recoverTail stages something only under these designs, and under FENCE's second value
    /// a new owner stages only its Snap: a write it finds is in its list or dropped (4.9).
    pub fn design_recovers_tails(&self) -> bool {
        self.config.log_design != LogDesign::PerNodeLogSealed && !self.holder_rechecks_before_reply()
    }

    /// The epoch whose area becomes the log: the store's current one (G-EPOCH). Under FENCE's
    /// second value the store takes any epoch's write, but one in an older area than the highest
    /// that starts with a Snap lands where no restore reads it, so here it changes nothing.
    pub fn epoch_the_log_takes(&self, state: &KernelState) -> Epoch {
        if self.holder_rechecks_before_reply() { state.highest_snap_epoch } else { state.epoch }
    }

    /// The key a Call move stores: from its actor and log position (3.2), so that a key that
    /// commits again after its window gets a new one. FromHandlerCode's own rule derives it
    /// from the client key alone (3.10).
    pub fn key_of_call_move(&self, client_key: ClientKey, position: Position) -> CallKey {
        match self.config.outside_call {
            OutsideCall::KernelAfterConfirm => CallKey { client_key, position, place: 0 },
            OutsideCall::FromHandlerCode => CallKey { client_key, position: 0, place: 0 },
        }
    }

    /// The record a client move becomes when it is staged at this position.
    fn record_op_of(&self, client_move: ClientMove, client_key: ClientKey, position: Position) -> RecordOp {
        match client_move {
            ClientMove::Create => RecordOp::Create,
            ClientMove::Call(destination) => RecordOp::Call(destination, self.key_of_call_move(client_key, position)),
            ClientMove::Run(destination) => RecordOp::Run(destination, self.key_of_call_move(client_key, position)),
        }
    }

    /// fold(view[n][b]): a view at the log's end shares the state's fold of the log.
    pub fn view_fold<'a>(&self, state: &'a KernelState, node: Node) -> Cow<'a, FoldedLog> {
        let view_length = state.nodes[node as usize].view_length as usize;
        if view_length == state.log.len() {
            Cow::Borrowed(state.folded_log())
        } else {
            Cow::Owned(fold(self, &state.log[..view_length]))
        }
    }

    /// End's fold (3.2), with CALL_UNKNOWN's second value (3.10). An unknown End on the last
    /// attempt at a destination with a status query waits for that attempt's query (R-23).
    pub fn phase_after_end(&self, destination: DestinationId, attempt: Attempt, result: CallResult) -> CallPhase {
        let at_most_once = self.is_at_most_once(destination);
        let last_attempt = attempt >= self.config.call_tries;
        let has_status_query = self.destination(destination).has_status_query;
        match result {
            CallResult::Answer | CallResult::AnswerMore => CallPhase::Answered,
            CallResult::Transient if at_most_once => CallPhase::Failed,
            CallResult::Unknown if at_most_once => CallPhase::Unknown,
            _ if !last_attempt => CallPhase::Idle,
            _ if !self.status_queries_are_on() => CallPhase::Failed,
            CallResult::Unknown if has_status_query => CallPhase::Idle,
            _ => CallPhase::Unknown,
        }
    }

    /// Serving(n, b) (4). loaded, pend and G-CP hold in this slice (README).
    pub(crate) fn is_serving(&self, state: &KernelState, node: Node) -> bool {
        let this_node = &state.nodes[node as usize];
        let nothing_in_flight = this_node.inflight.is_none();
        let lease_is_live = this_node.leased; // G-LEASE
        state.is_holder(node) && nothing_in_flight && lease_is_live
    }

    /// stage(n, b, r) (4): one part, sent as its own Append (4.10's cut for MAX_BATCH = 1).
    pub(crate) fn stage(&self, state: &KernelState, node: Node, key: RecordKey, op: RecordOp) -> Option<KernelState> {
        let this_node = &state.nodes[node as usize];
        let nothing_in_flight = this_node.inflight.is_none();
        let lease_is_live = this_node.leased; // G-LEASE
        if !(nothing_in_flight && lease_is_live) { return None; }
        let record = Record { epoch: this_node.epoch, key, op, by: node, leased: this_node.leased };
        if !record_is_valid(self, &self.view_fold(state, node), &record) { return None; }
        let position = this_node.view_length;
        let mut next = state.clone();
        insert_sorted(&mut next.wire, Message::Append(node, this_node.epoch, position, record));
        next.nodes[node as usize].inflight = Some((position, record));
        Some(next)
    }

    /// confirmed(n, a, p, r) (4.1): what a holder does once the store accepted a record.
    fn confirmed(&self, next: &mut KernelState, node: Node, position: Position, record: Record) {
        if let Some(client_move) = record.client_move() {
            next.note_for_properties(StepEvent::Receipt(record.key, client_move, position)); // G-ACK
        }
        if let RecordOp::Begin(call_id, attempt) = record.op {
            insert_sorted(&mut next.nodes[node as usize].began, (call_id, attempt));
        }
        if let RecordOp::DoorCall(call_id, _) = record.op {
            insert_sorted(&mut next.nodes[node as usize].began, (call_id, 1));
        }
    }

    /// G-QUERY (4.6): resend after an unknown only once that attempt's status query was asked.
    fn status_was_asked_if_resend_needs_it(&self, state: &KernelState, node: Node, call: &CallState, call_id: CallId, attempt: Attempt) -> bool {
        !self.status_queries_are_on()
            || attempt == 1
            || call.last != Some(CallResult::Unknown)
            || !self.destination(call.destination).has_status_query
            || contains_sorted(&state.nodes[node as usize].queried, &(call_id, attempt - 1))
    }

    /// EndCall's evidence for its result (4.6): an answer on the wire; or for unknown, a sent
    /// attempt with no answer, or an attempt this node neither began nor sent.
    fn has_evidence_for_end(&self, state: &KernelState, node: Node, call_id: CallId, call: &CallState, attempt: Attempt, result: CallResult) -> bool {
        let this_node = &state.nodes[node as usize];
        match result {
            CallResult::Unknown => {
                let answered = state.wire.iter().any(|message| {
                    matches!(*message, Message::CallAns(key, answered_attempt, _)
                        if key == call.key && answered_attempt == attempt)
                });
                let this_node_began = contains_sorted(&this_node.began, &(call_id, attempt));
                let this_node_called = contains_sorted(&this_node.called, &(call_id, attempt));
                (this_node_called && !answered) || (!this_node_began && !this_node_called)
            }
            _ => contains_sorted(&state.wire, &Message::CallAns(call.key, attempt, result)),
        }
    }

    /// recoverTail (4.9): the step that makes this kind of record would stage it on this node now.
    fn step_of_record_would_stage(&self, state: &KernelState, node: Node, record: &Record) -> bool {
        let log_fold = state.folded_log();
        match record.op {
            RecordOp::Create | RecordOp::Call(..) | RecordOp::Run(..) => true, // Request's rule is valid's, checked by stage
            RecordOp::Begin(call_id, attempt) => self.calls_go_through_the_door() && log_fold.call(call_id).is_some_and(|call| {
                self.status_was_asked_if_resend_needs_it(state, node, &call, call_id, attempt)
            }),
            RecordOp::End(call_id, attempt, result) => self.calls_go_through_the_door() && log_fold.call(call_id).is_some_and(|call| {
                self.has_evidence_for_end(state, node, call_id, &call, attempt, result)
            }),
            RecordOp::Settle(call_id) => log_fold.call(call_id).is_some_and(|call| {
                contains_sorted(&state.wire, &Message::StatusAns(call.key, call.tries, StatusResult::Done))
            }),
            RecordOp::Unsettled(call_id) => log_fold.call(call_id).is_some_and(|call| {
                self.status_was_asked_if_resend_needs_it(state, node, &call, call_id, call.tries + 1)
            }),
            RecordOp::DoorCall(call_id, request) => {
                log_fold.replay_the_function(call_id.at_place(0)) == Replay::CallsTheDoor { place: call_id.place, request }
            }
            RecordOp::RunEnd(run, result, _) => log_fold.replay_the_function(run) == Replay::Returned(result),
            RecordOp::Late(call_id) => log_fold.call(call_id).is_some_and(|call| {
                state.wire.iter().any(|message| {
                    matches!(*message, Message::CallAns(key, _, CallResult::Answer) if key == call.key)
                })
            }),
        }
    }

    /// FromHandlerCode (3.10): the node sends the call during the check, before the append.
    fn send_from_handler(&self, next: &mut KernelState, node: Node, op: RecordOp) {
        if let (OutsideCall::FromHandlerCode, RecordOp::Call(destination, key)) = (self.config.outside_call, op) {
            insert_sorted(&mut next.wire, Message::CallReq(destination, key, 0));
            next.note_for_properties(StepEvent::CallSent { call: key, destination, key, attempt: 0, by: node });
        }
    }

    /// GotStatus (not done) and QueryTimeout: queried[n][q] := the attempt whose query has ended.
    fn status_query_has_ended(&self, state: &KernelState, node: Node, call_id: CallId, attempt: Attempt) -> KernelState {
        let mut next = state.clone();
        next.nodes[node as usize].queried.retain(|entry| entry.0 != call_id);
        insert_sorted(&mut next.nodes[node as usize].queried, (call_id, attempt));
        next
    }

    /// The state after one step, or None when the step's guards do not hold.
    pub fn take_step(&self, state: &KernelState, action: Action) -> Option<KernelState> {
        match action {
            // 4.1 the log, reduced to one actor b
            Action::Request(node, request) => self.request(state, node, request),
            Action::StoreReceive(part, reply_delivered) => self.store_receive(state, part, reply_delivered),
            Action::Sync(node) => self.sync(state, node),
            Action::Acquire(node) => self.acquire(state, node),
            Action::Fence => self.fence(state),
            Action::Reload(node) => self.reload(state, node),
            Action::Recover(node, tail_part) => self.recover(state, node, tail_part),
            Action::Recheck(node) => self.recheck(state, node),
            // 4.6 outside calls through the egress door
            Action::Begin(node, call_id) => self.begin(state, node, call_id),
            Action::SendCall(node, call_id, attempt) => self.send_call(state, node, call_id, attempt),
            Action::Perform(request, how) => self.perform(state, request, how),
            Action::EndCall(node, call_id, attempt, result) => self.end_call(state, node, call_id, attempt, result),
            Action::Query(node, call_id) => self.query(state, node, call_id),
            Action::AnswerStatus(query, query_fails) => self.answer_status(state, query, query_fails),
            Action::StatusQueryHangs => self.status_query_hangs(state),
            Action::GotStatus(node, call_id, answer) => self.got_status(state, node, call_id, answer),
            Action::QueryTimeout(node, call_id) => self.query_timeout(state, node, call_id),
            Action::LateAnswer(node, call_id, answer) => self.late_answer(state, node, call_id, answer),
            // S-MODULE-11 a calling module's run
            Action::StartDoorCall(node, run) => self.start_door_call(state, node, run),
            Action::FinishRun(node, run) => self.finish_run(state, node, run),
            // leases and faults (4.5, 4.8), reduced
            Action::Renew(node) => self.renew(state, node),
            Action::Lapse(node) => self.lapse(state, node),
            Action::Crash(node) => self.crash(state, node),
            Action::Drop(message) => self.drop_message(state, message),
        }
    }

    // ------------------------------------------------------------ 4.1 the log, reduced to one actor b

    /// Request (4.1, 3.10): a client request reaches a node.
    fn request(&self, state: &KernelState, node: Node, request: RequestIndex) -> Option<KernelState> {
        let (client_key, client_move) = self.client_requests[request as usize];
        let key = RecordKey::Client(client_key);
        if !self.is_serving(state, node) { return None; } // Serving
        if let Some(first_position) = self.view_fold(state, node).position_of(key) {
            // a repeat; one principal, one op per key: G-FP matches
            let this_node = &state.nodes[node as usize];
            if self.holder_rechecks_before_reply() && this_node.epoch != state.epoch { return None; } // G-RECHECK
            let mut next = state.clone();
            next.note_for_properties(StepEvent::Receipt(key, client_move, first_position as u8)); // the first receipt
            return Some(next);
        }
        let op = self.record_op_of(client_move, client_key, state.nodes[node as usize].view_length);
        let mut next = self.stage(state, node, key, op)?; // a refused request commits nothing: dropped
        self.send_from_handler(&mut next, node, op);
        Some(next)
    }

    /// StoreReceive (4.1): the store takes a part; the part stays on the wire.
    fn store_receive(&self, state: &KernelState, part: Message, reply_delivered: bool) -> Option<KernelState> {
        let Message::Append(sender, part_epoch, position, record) = part else { return None };
        if !contains_sorted(&state.wire, &part) { return None; }
        if !part_epoch_is_current(part_epoch, self.epoch_the_log_takes(state)) { return None; } // G-EPOCH: refused, no change
        if !part_fills_next_position(position, state.log.len()) { return None; } // G-POS: refused, no change
        let a_drop_is_left = state.faults.drops < self.config.max_drops;
        if !reply_delivered && !a_drop_is_left { return None; } // a lost reply counts toward MAX_DROPS
        let mut next = state.clone();
        next.log.push(record);
        if self.holder_rechecks_before_reply() { return Some(next); } // the holder hears of it at Recheck
        next.faults.drops += !reply_delivered as u8; // the reply is lost
        let sender_node = &mut next.nodes[sender as usize];
        let sender_waits_for_this_part =
            sender_node.is_active() && sender_node.epoch == part_epoch && sender_node.inflight == Some((position, record));
        if reply_delivered && sender_waits_for_this_part {
            (sender_node.view_length, sender_node.inflight) = (position + 1, None);
            self.confirmed(&mut next, sender, position, record);
        }
        Some(next)
    }

    /// Sync (4.1): the holder re-reads the store.
    fn sync(&self, state: &KernelState, node: Node) -> Option<KernelState> {
        let this_node = &state.nodes[node as usize];
        if !this_node.is_active() { return None; }
        let epoch_is_stale = state.epoch != this_node.epoch;
        let rechecks = self.holder_rechecks_before_reply();
        let own_part_is_stored = this_node.inflight.is_some_and(|(position, _)| state.log.len() > position as usize);
        if rechecks && !epoch_is_stale && own_part_is_stored { return None; } // only Recheck answers for it (4.9)
        let mut next = state.clone();
        next.nodes[node as usize].view_length = state.log.len() as u8; // load(b)
        if let Some((position, record)) = this_node.inflight {
            let position_is_filled = state.log.len() > position as usize;
            if position_is_filled {
                let it_landed = state.log[position as usize] == record;
                if it_landed && !rechecks { self.confirmed(&mut next, node, position, record); } // G-ACK
                next.nodes[node as usize].inflight = None;
            } else if !epoch_is_stale {
                insert_sorted(&mut next.wire, Message::Append(node, this_node.epoch, position, record)); // G-SETTLE: the same part again
            }
        }
        if epoch_is_stale {
            (next.nodes[node as usize].role, next.nodes[node as usize].inflight) = (Role::Follower, None);
        }
        Some(next)
    }

    /// Acquire (4.1): takeover, one conditional write on b's epoch record.
    fn acquire(&self, state: &KernelState, node: Node) -> Option<KernelState> {
        let this_node = &state.nodes[node as usize];
        let already_holds_this_epoch = this_node.is_active() && this_node.epoch == state.epoch;
        if already_holds_this_epoch { return None; }
        let is_steal = state.acquire_would_steal();
        let a_steal_is_left = state.faults.steals < self.config.max_steals;
        if is_steal && !a_steal_is_left { return None; } // counts toward MAX_STEALS
        let mut next = state.clone();
        (next.epoch, next.owner) = (state.epoch + 1, Some(node)); // G-BUMP; seal(old) fences other actors, not b (README)
        next.ghost.note_new_epoch(Some(node), state.log.len());
        let taker = &mut next.nodes[node as usize];
        (taker.epoch, taker.role, taker.inflight) = (next.epoch, Role::Recovering, None);
        taker.leased |= self.config.max_lapses == 0; // no lapse in this run: every renewal has landed
        next.faults.steals += is_steal as u8;
        Some(next)
    }

    /// Fence (4.9, PerNodeLogSealed): taking another actor g from b's owner m seals m's stream and
    /// moves b to an epoch granted to no one. The protocol charges it a steal, or m's earlier
    /// crash; here it is one of MAX_FENCES and costs nothing else, which allows more.
    fn fence(&self, state: &KernelState) -> Option<KernelState> {
        let design_has_streams = self.config.log_design == LogDesign::PerNodeLogSealed && !self.holder_rechecks_before_reply();
        let b_has_an_owner = state.owner.is_some();
        let a_fence_is_left = state.faults.fences < self.config.max_fences;
        if !design_has_streams { return None; }
        if !b_has_an_owner { return None; }
        if !a_fence_is_left { return None; }
        let mut next = state.clone();
        (next.epoch, next.owner, next.faults.fences) = (state.epoch + 1, None, state.faults.fences + 1);
        next.ghost.note_new_epoch(None, state.log.len());
        Some(next)
    }

    /// Unload then Load (4.2), one step: while Serving, with no call in its view that has not
    /// ended, the view is load(b) again and the node stays Holder, with no epoch check.
    fn reload(&self, state: &KernelState, node: Node) -> Option<KernelState> {
        if !self.is_serving(state, node) { return None; } // Serving
        let view_is_behind = state.nodes[node as usize].view_length as usize != state.log.len();
        if !view_is_behind { return None; }
        let view = self.view_fold(state, node);
        let every_call_in_view_ended = view.calls.iter().all(|(_, call)| call.has_ended());
        let every_run_in_view_ended = view.runs.iter().all(|(_, run)| run.result.is_some());
        if !every_call_in_view_ended { return None; }
        if !every_run_in_view_ended { return None; }
        let mut next = state.clone();
        next.nodes[node as usize].view_length = state.log.len() as u8; // G-LOAD
        Some(next)
    }

    /// Recover (4.1): load the actor before serving it. `tail_part` is the part recoverTail takes.
    fn recover(&self, state: &KernelState, node: Node, tail_part: Option<Message>) -> Option<KernelState> {
        let this_node = &state.nodes[node as usize];
        let is_recovering = this_node.role == Role::Recovering;
        let nothing_in_flight = this_node.inflight.is_none();
        if !is_recovering { return None; }
        if !nothing_in_flight { return None; }
        let mut loaded = state.clone();
        loaded.nodes[node as usize].view_length = state.log.len() as u8; // G-LOAD
        if state.epoch != this_node.epoch {
            loaded.nodes[node as usize].role = Role::Follower;
            return tail_part.is_none().then_some(loaded);
        }
        // G-ADOPT holds: no change is in this slice (README).
        match tail_part {
            None => {
                if self.holder_rechecks_before_reply() {
                    // NEW_OWNER_SNAPSHOT's second value: its Snap(restore(b)) starts its area, and
                    // this same read finds its epoch current: one store call here (README, reduction 14)
                    if !this_node.leased { return None; } // G-LEASE: stage's guard, for the Snap
                    loaded.highest_snap_epoch = this_node.epoch;
                }
                loaded.nodes[node as usize].role = Role::Holder;
                Some(loaded)
            }
            Some(part) => self.recover_tail(state, &loaded, node, part),
        }
    }

    /// recoverTail (4.9, ZoneFollowers and Raft): restage a part an older holder left at the
    /// log's end. The node stays Recovering.
    fn recover_tail(&self, state: &KernelState, loaded: &KernelState, node: Node, part: Message) -> Option<KernelState> {
        let Message::Append(_, part_epoch, position, record) = part else { return None };
        let design_recovers_tails = self.design_recovers_tails();
        let fills_the_logs_end = position as usize == state.log.len();
        let is_from_an_older_epoch = part_epoch < state.nodes[node as usize].epoch;
        if !design_recovers_tails { return None; }
        if !contains_sorted(&state.wire, &part) { return None; }
        if !fills_the_logs_end { return None; }
        if !is_from_an_older_epoch { return None; }
        if !self.step_of_record_would_stage(state, node, &record) { return None; }
        let mut next = self.stage(loaded, node, record.key, record.op)?;
        self.send_from_handler(&mut next, node, record.op);
        Some(next)
    }

    /// Recheck (4.9, FENCE's second value): a separate step after the record is stored. It reads
    /// the epoch record and finds the node's own epoch: only now the answer, or the go-ahead that
    /// fills `began`, leaves. The node's slot stays taken until now (README, reduction 15).
    fn recheck(&self, state: &KernelState, node: Node) -> Option<KernelState> {
        if !self.holder_rechecks_before_reply() { return None; }
        let this_node = &state.nodes[node as usize];
        let (position, record) = this_node.inflight?;
        let epoch_is_still_ours = this_node.epoch == state.epoch; // G-RECHECK
        let record_is_stored = state.log.get(position as usize) == Some(&record);
        if !epoch_is_still_ours { return None; }
        if !record_is_stored { return None; }
        let mut next = state.clone();
        (next.nodes[node as usize].view_length, next.nodes[node as usize].inflight) = (position + 1, None);
        self.confirmed(&mut next, node, position, record);
        Some(next)
    }

    // ------------------------------------------------------------ 4.6 outside calls through the egress door

    /// Begin (4.6): journal the start of the next attempt, or Unsettled after the last.
    fn begin(&self, state: &KernelState, node: Node, call_id: CallId) -> Option<KernelState> {
        if !self.calls_go_through_the_door() { return None; } // OUTSIDE_CALL
        if !self.is_serving(state, node) { return None; } // Serving
        let call = self.view_fold(state, node).call(call_id)?;
        let attempt = call.tries + 1;
        if call.phase != CallPhase::Idle { return None; }
        if !self.status_was_asked_if_resend_needs_it(state, node, &call, call_id, attempt) { return None; } // G-QUERY
        if call.tries == self.config.call_tries {
            // idle here only after an unknown End where the destination has a status query (3.2)
            return self.stage(state, node, RecordKey::Unsettled(call_id), RecordOp::Unsettled(call_id));
        }
        self.stage(state, node, RecordKey::Begin(call_id, attempt), RecordOp::Begin(call_id, attempt)) // valid: G-ONE and j <= CALL_TRIES
    }

    /// SendCall (4.6): the door sends an attempt this node itself began.
    fn send_call(&self, state: &KernelState, node: Node, call_id: CallId, attempt: Attempt) -> Option<KernelState> {
        if !self.calls_go_through_the_door() { return None; } // OUTSIDE_CALL
        if !state.is_holder(node) { return None; } // Holder
        let call = self.view_fold(state, node).call(call_id)?;
        if !node_began_attempt_and_sees_it_started(&state.nodes[node as usize], &call, call_id, attempt) { return None; } // G-BEGIN
        let mut next = state.clone();
        insert_sorted(&mut next.wire, Message::CallReq(call.destination, call.key, attempt)); // G-KEY: the key its commit stored
        next.nodes[node as usize].began.retain(|entry| *entry != (call_id, attempt));
        insert_sorted(&mut next.nodes[node as usize].called, (call_id, attempt));
        next.note_for_properties(StepEvent::CallSent { call: call_id, destination: call.destination, key: call.key, attempt, by: node });
        Some(next)
    }

    /// Perform (4.6): the destination performs a request, answers it, or both.
    fn perform(&self, state: &KernelState, request: Message, how: CallResult) -> Option<KernelState> {
        let Message::CallReq(destination, key, attempt) = request else { return None };
        if !contains_sorted(&state.wire, &request) { return None; }
        let it_performs = how != CallResult::Transient;
        let it_replies = how != CallResult::Unknown;
        let mut next = state.clone();
        if it_performs {
            insert_sorted(&mut next.done, (destination, key)); // performed[d][key] is read by nothing (README)
        }
        if it_replies {
            insert_sorted(&mut next.wire, Message::CallAns(key, attempt, how));
            if matches!(how, CallResult::Answer | CallResult::AnswerMore) {
                next.note_for_properties(StepEvent::AnswerOnWire(key, attempt));
            }
        }
        Some(next)
    }

    /// EndCall (4.6): journal how an attempt ended.
    fn end_call(&self, state: &KernelState, node: Node, call_id: CallId, attempt: Attempt, result: CallResult) -> Option<KernelState> {
        if !self.calls_go_through_the_door() { return None; } // OUTSIDE_CALL
        if !self.is_serving(state, node) { return None; } // Serving
        let call = self.view_fold(state, node).call(call_id)?;
        if call.phase != CallPhase::Started(attempt) { return None; }
        if !self.has_evidence_for_end(state, node, call_id, &call, attempt, result) { return None; }
        self.stage(state, node, RecordKey::End(call_id, attempt), RecordOp::End(call_id, attempt, result))
    }

    /// Query (4.6): ask the destination's status query before a resend.
    fn query(&self, state: &KernelState, node: Node, call_id: CallId) -> Option<KernelState> {
        if !self.calls_go_through_the_door() { return None; } // OUTSIDE_CALL
        if !self.status_queries_are_on() { return None; } // CALL_UNKNOWN
        if !state.is_holder(node) { return None; } // Holder
        let call = self.view_fold(state, node).call(call_id)?;
        if !self.destination(call.destination).has_status_query { return None; }
        if self.is_at_most_once(call.destination) { return None; }
        if !call.waits_for_status_of(call.tries) { return None; }
        let status_request = Message::StatusReq(call.destination, call.key, call.tries);
        let already_asked = contains_sorted(&state.wire, &status_request);
        if already_asked { return None; }
        let mut next = state.clone();
        insert_sorted(&mut next.wire, status_request);
        next.note_for_properties(StepEvent::StatusAsked(call.key, call.tries));
        Some(next)
    }

    /// AnswerStatus (4.6): the destination's status query answers, unless it has stopped for good.
    fn answer_status(&self, state: &KernelState, query: Message, query_fails: bool) -> Option<KernelState> {
        let Message::StatusReq(destination, key, attempt) = query else { return None };
        if !contains_sorted(&state.wire, &query) { return None; }
        if state.faults.hangs > 0 { return None; } // the query hangs: no answer ever comes (K-4)
        // GotStatus takes failed as it takes not done (4.6), so one message stands for both
        let key_is_done = contains_sorted(&state.done, &(destination, key));
        let answer = if !query_fails && key_is_done { StatusResult::Done } else { StatusResult::NotDone };
        let mut next = state.clone();
        insert_sorted(&mut next.wire, Message::StatusAns(key, attempt, answer));
        if answer == StatusResult::Done {
            next.note_for_properties(StepEvent::DoneOnWire(key, attempt));
        }
        Some(next)
    }

    /// A fault (K-4): the destinations' status query stops answering for good, as a query that
    /// times out at every try does. S-DOOR-12: "a query that fails, leaves the outcome unknown and
    /// the resend goes ahead with the same key"; QueryTimeout is what ends the wait then. Enabled
    /// once a query is asked, so that it costs no state before one is.
    fn status_query_hangs(&self, state: &KernelState) -> Option<KernelState> {
        if state.faults.hangs >= self.config.max_hangs { return None; }
        if !state.wire.iter().any(|message| matches!(message, Message::StatusReq(..))) { return None; }
        let mut next = state.clone();
        next.faults.hangs += 1;
        Some(next)
    }

    /// GotStatus (4.6): the holder reads the answer for the attempt its call waits on.
    fn got_status(&self, state: &KernelState, node: Node, call_id: CallId, answer: Message) -> Option<KernelState> {
        let Message::StatusAns(key, attempt, result) = answer else { return None };
        if !self.calls_go_through_the_door() { return None; } // OUTSIDE_CALL
        if !state.is_holder(node) { return None; } // Holder
        if !contains_sorted(&state.wire, &answer) { return None; }
        let call = self.view_fold(state, node).call(call_id)?;
        let call_waits_for_this_answer = call.waits_for_status_of(attempt) && call.key == key;
        if !call_waits_for_this_answer { return None; }
        if result == StatusResult::Done {
            return self.stage(state, node, RecordKey::Settle(call_id), RecordOp::Settle(call_id));
        }
        Some(self.status_query_has_ended(state, node, call_id, attempt))
    }

    /// QueryTimeout (4.6): a query with no answer; the clock decides only when.
    fn query_timeout(&self, state: &KernelState, node: Node, call_id: CallId) -> Option<KernelState> {
        if !self.calls_go_through_the_door() { return None; } // OUTSIDE_CALL
        if !state.is_holder(node) { return None; } // Holder
        let call = self.view_fold(state, node).call(call_id)?;
        let query_is_on_the_wire = contains_sorted(&state.wire, &Message::StatusReq(call.destination, call.key, call.tries));
        if !query_is_on_the_wire { return None; }
        Some(self.status_query_has_ended(state, node, call_id, call.tries))
    }

    /// LateAnswer (3.10, FailureAtTimeout): journal an answer that came after the call failed.
    fn late_answer(&self, state: &KernelState, node: Node, call_id: CallId, answer: Message) -> Option<KernelState> {
        let Message::CallAns(key, _, CallResult::Answer) = answer else { return None };
        if self.status_queries_are_on() { return None; } // CALL_UNKNOWN
        if !self.calls_go_through_the_door() { return None; } // OUTSIDE_CALL
        if !self.is_serving(state, node) { return None; } // Serving
        if !contains_sorted(&state.wire, &answer) { return None; }
        if self.view_fold(state, node).call(call_id)?.key != key { return None; }
        self.stage(state, node, RecordKey::Late(call_id), RecordOp::Late(call_id))
    }

    // ------------------------------------------------------------ leases and faults (4.5, 4.8), reduced

    /// Renew (4.5, reduction 3): an active node's lease is live again.
    fn renew(&self, state: &KernelState, node: Node) -> Option<KernelState> {
        let this_node = &state.nodes[node as usize];
        if !this_node.is_active() { return None; }
        if this_node.leased { return None; }
        let mut next = state.clone();
        next.nodes[node as usize].leased = true;
        Some(next)
    }

    /// Lapse (4.5, reduction 3): an active node's lease runs out or is revoked. A counted fault.
    fn lapse(&self, state: &KernelState, node: Node) -> Option<KernelState> {
        let this_node = &state.nodes[node as usize];
        let a_lapse_is_left = state.faults.lapses < self.config.max_lapses;
        if !this_node.is_active() { return None; }
        if !this_node.leased { return None; }
        if !a_lapse_is_left { return None; }
        let mut next = state.clone();
        next.nodes[node as usize].leased = false;
        next.faults.lapses += 1;
        Some(next)
    }

    /// Crash, with Restart (4.8): the node comes back at once with its memory lost.
    fn crash(&self, state: &KernelState, node: Node) -> Option<KernelState> {
        let a_crash_is_left = state.faults.crashes < self.config.max_crashes;
        if !a_crash_is_left { return None; }
        let mut next = state.clone();
        next.nodes[node as usize] = NodeState::with_empty_memory();
        next.faults.crashes += 1;
        Some(next)
    }

    /// Drop (4.8): a message leaves the wire. A counted fault.
    fn drop_message(&self, state: &KernelState, message: Message) -> Option<KernelState> {
        let a_drop_is_left = state.faults.drops < self.config.max_drops;
        if !contains_sorted(&state.wire, &message) { return None; }
        if !a_drop_is_left { return None; }
        let mut next = state.clone();
        next.wire.retain(|other| *other != message);
        next.faults.drops += 1;
        Some(next)
    }
}

impl Model for CallsModel {
    type State = KernelState;
    type Action = Action;

    /// 3.9, or the cut (README): n0 Holder of b at epoch 1, leased, with Create(B) committed.
    fn init_states(&self) -> Vec<KernelState> {
        let mut state = KernelState {
            log: vec![], log_fold: LogFoldCache::default(), epoch: 0, owner: None, highest_snap_epoch: 0,
            nodes: vec![NodeState::with_empty_memory(); self.config.nodes as usize], wire: vec![], done: vec![],
            ghost: GhostState::at_the_start(), faults: FaultCounts::default(),
        };
        if !self.config.start_empty {
            state.log.push(Record { epoch: 1, key: RecordKey::Client(0), op: RecordOp::Create, by: 0, leased: true });
            (state.epoch, state.owner) = (1, Some(0));
            state.highest_snap_epoch = if self.holder_rechecks_before_reply() { 1 } else { 0 };
            state.ghost.grantee = vec![None, Some(0)];
            state.ghost.granted_at = vec![0, 0];
            state.ghost.receipts = vec![(RecordKey::Client(0), 0)];
            state.nodes[0] = NodeState { role: Role::Holder, epoch: 1, view_length: 1, leased: true, ..NodeState::with_empty_memory() };
        }
        state.log_fold = LogFoldCache(Arc::new(fold(self, &state.log)));
        vec![state]
    }

    /// Every step that might be enabled here; `take_step` decides which are.
    fn actions(&self, state: &KernelState, out: &mut Vec<Action>) {
        let request_count = self.client_requests.len() as u8;
        for node in 0..self.config.nodes {
            let this_node = &state.nodes[node as usize];
            out.extend((0..request_count).map(|request| Action::Request(node, request)));
            out.extend([Action::Sync(node), Action::Acquire(node), Action::Recover(node, None), Action::Reload(node), Action::Recheck(node)]);
            out.extend([Action::Renew(node), Action::Lapse(node), Action::Crash(node)]);
            if this_node.role == Role::Recovering && self.design_recovers_tails() {
                let parts = state.wire.iter().filter(|message| matches!(message, Message::Append(..)));
                out.extend(parts.map(|&part| Action::Recover(node, Some(part))));
            }
            if this_node.role != Role::Holder { continue; }
            let view = self.view_fold(state, node);
            for &(run, _) in &view.runs {
                out.extend([Action::StartDoorCall(node, run), Action::FinishRun(node, run)]);
            }
            for &(call_id, call) in &view.calls {
                out.extend([Action::Begin(node, call_id), Action::Query(node, call_id), Action::QueryTimeout(node, call_id)]);
                if let CallPhase::Started(attempt) = call.phase {
                    out.push(Action::SendCall(node, call_id, attempt));
                    out.extend([CallResult::Answer, CallResult::Transient, CallResult::Unknown].map(|result| Action::EndCall(node, call_id, attempt, result)));
                    if answer_can_ask_for_more(call_id) {
                        out.push(Action::EndCall(node, call_id, attempt, CallResult::AnswerMore));
                    }
                }
                for &message in &state.wire {
                    match message {
                        Message::StatusAns(key, ..) if key == call.key => out.push(Action::GotStatus(node, call_id, message)),
                        Message::CallAns(key, _, CallResult::Answer) if key == call.key && !self.status_queries_are_on() => out.push(Action::LateAnswer(node, call_id, message)),
                        _ => {}
                    }
                }
            }
        }
        out.push(Action::Fence);
        out.push(Action::StatusQueryHangs);
        for &message in &state.wire {
            match message {
                Message::Append(..) => {
                    out.push(Action::StoreReceive(message, true));
                    if !self.holder_rechecks_before_reply() { out.push(Action::StoreReceive(message, false)); }
                }
                Message::CallReq(_, key, _) => {
                    out.extend([CallResult::Answer, CallResult::Unknown, CallResult::Transient].map(|how| Action::Perform(message, how)));
                    if answer_can_ask_for_more(key) { out.push(Action::Perform(message, CallResult::AnswerMore)); }
                }
                Message::StatusReq(..) => out.extend([Action::AnswerStatus(message, false), Action::AnswerStatus(message, true)]),
                _ => {}
            }
            out.push(Action::Drop(message));
        }
    }

    /// A step that changes nothing is a stutter, not a transition.
    fn next_state(&self, state: &KernelState, action: Action) -> Option<KernelState> {
        let mut next = self.take_step(state, action)?;
        properties::check_at_this_step(self, state, &mut next);
        self.forget_what_nothing_reads(&mut next);
        if next == *state { return None; }
        Some(if self.rename_nodes { self.rename_nodes_in_canonical_order(next) } else { next })
    }

    fn properties(&self) -> Vec<Property<Self>> {
        properties::for_the_checker(self)
    }
}
