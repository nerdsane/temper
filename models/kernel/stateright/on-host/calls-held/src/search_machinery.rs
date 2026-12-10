//! What exists only for the search and the properties, kept out of the protocol's steps:
//!
//! 1. the ghost state and the fault counters (3.8), and how a step adds to them;
//! 2. the failed-property bits, which `properties::check_at_this_step` sets;
//! 3. the cache of the log's fold;
//! 4. pruning: `forget_what_nothing_reads` makes states that differ only in what no later step
//!    and no property can read into one state;
//! 5. renaming nodes, so that states that differ only in node names are one state;
//! 6. the cached answer to "is any step enabled here?".
//!
//! Nothing here decides what a step may do.

use crate::calling_module::*;
use crate::model::*;
use stateright::Model;
use std::cell::Cell;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

// ---------------------------------------------------------------- 1. ghost state (3.8)

/// What a step did that a property reads. `properties::check_at_this_step` checks each property
/// at the step that can falsify it, then drops the events: no stored state holds any.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StepEvent {
    /// A client got this receipt: Receipt(k, f, position), with f's op.
    Receipt(RecordKey, ClientMove, Position),
    /// The egress adapter or a handler sent a call: one entry of sends[d][key].
    CallSent { call: CallId, destination: DestinationId, key: CallKey, attempt: Attempt, by: Node },
    /// A StatusReq went on the wire: one entry of sends[d][key].
    StatusAsked(CallKey, Attempt),
    /// A CallAns carrying an answer went on the wire.
    AnswerOnWire(CallKey, Attempt),
    /// A StatusAns saying done went on the wire.
    DoneOnWire(CallKey, Attempt),
}

/// What FromHandlerCode's sends left behind, for H-1a's and W-E1's witnesses.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct HandlerSends { pub calls_sent: Vec<CallId>, pub one_call_went_twice: bool, pub a_sender_then_lost_b: bool }

/// The ghost state (3.8) as the properties read it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct GhostState {
    /// grantee[b][e]: the node each epoch was granted to, by epoch. [0] is the initial epoch.
    pub grantee: Vec<Option<Node>>,
    /// grantedAt[b][e]: the log's length when each epoch was granted.
    pub granted_at: Vec<u8>,
    /// Each client key's first receipt and the position it named.
    pub receipts: Vec<(RecordKey, u8)>,
    /// sends[d1]: the keys sent to an at-most-once destination.
    pub keys_sent_to_at_most_once: Vec<CallKey>,
    pub handler_sends: HandlerSends,
    /// The StatusReqs ever on the wire, per (key, attempt).
    pub status_queries_sent: Vec<(CallKey, Attempt)>,
    /// The CallAns answers ever on the wire, per (key, attempt).
    pub answers_ever_on_wire: Vec<(CallKey, Attempt)>,
    /// The StatusAns dones ever on the wire, per (key, attempt).
    pub dones_ever_on_wire: Vec<(CallKey, Attempt)>,
    /// One bit per property that has failed: see `property_bit`.
    pub failed_properties: u32,
    /// This step's events.
    pub events: Vec<StepEvent>,
}

/// The counters for the check bounds (3.8).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct FaultCounts { pub crashes: u8, pub steals: u8, pub fences: u8, pub drops: u8, pub lapses: u8, pub hangs: u8 }

impl GhostState {
    /// The start of 3.9: only the initial epoch exists.
    pub fn at_the_start() -> GhostState {
        GhostState {
            grantee: vec![None], granted_at: vec![0], receipts: vec![], keys_sent_to_at_most_once: vec![], handler_sends: HandlerSends::default(),
            status_queries_sent: vec![], answers_ever_on_wire: vec![], dones_ever_on_wire: vec![], failed_properties: 0, events: vec![],
        }
    }

    /// Acquire and Fence: grantee[b][e] and grantedAt[b][e] for the new epoch. A handler that sent
    /// a call has now lost b.
    pub fn note_new_epoch(&mut self, grantee: Option<Node>, log_length: usize) {
        self.grantee.push(grantee);
        self.granted_at.push(log_length as u8);
        self.handler_sends.a_sender_then_lost_b |= !self.handler_sends.calls_sent.is_empty();
    }

    /// Sets a property's bit in `failed_properties` if its check did not hold.
    pub fn record_check(&mut self, property_bit: usize, check_held: bool) {
        if !check_held {
            self.failed_properties |= 1 << property_bit;
        }
    }
}

impl KernelState {
    /// Tells the properties what this step did: see `properties::check_at_this_step`.
    pub fn note_for_properties(&mut self, event: StepEvent) {
        self.ghost.events.push(event);
    }
}

// ---------------------------------------------------------------- 2. failed-property bits

/// Each property checked at a step has a bit in `failed_properties`, named by the property. Bits
/// 0 and 8 are not used: SC-1a and S-4 are read off the state.
pub mod property_bit {
    pub const ONE_HOLDER_PER_EPOCH: usize = 1; // SC-1b
    pub const COMMIT_ONLY_UNDER_CURRENT_EPOCH: usize = 2; // SC-2
    pub const ONE_COMMIT_PER_MOVE: usize = 3; // SC-3
    pub const NO_LOST_CONFIRMED_MOVE: usize = 4; // SC-5b
    pub const CHECKED_AT_ITS_POSITION: usize = 5; // S-1a
    pub const RECEIPT_NAMES_ITS_OWN_MOVE: usize = 6; // S-2a
    pub const ONE_FIRST_RECEIPT: usize = 7; // S-2c
    pub const DECIDED_UNDER_LEASE: usize = 9; // LS-1
    pub const CALL_AFTER_CONFIRM: usize = 10; // E-1
    pub const STORED_KEY: usize = 11; // E-2
    pub const ONE_IN_FLIGHT_PER_RECORD: usize = 12; // E-3
    pub const AT_MOST_ONCE_DESTINATION: usize = 13; // E-4
    pub const CALL_OUTCOME_TRUE: usize = 14; // E-5
    pub const QUERY_BEFORE_RESEND: usize = 15; // E-6
    pub const NO_ATTEMPT_BEGUN_AFTER_DONE: usize = 16; // X-1
    pub const ONE_DERIVED_KEY: usize = 17; // H-1a
    pub const UNKNOWN_PUT_TO_QUERY: usize = 18; // D29-2c
    pub const NO_EFFECT_BEFORE_THE_COMMIT: usize = 19; // D29-1
    pub const JOURNALED_WITH_ITS_KEY: usize = 20; // D29-2a
    pub const REPLAYED_FROM_THE_RECORD: usize = 21; // D29-2b
    pub const ONE_EGRESS_PATH: usize = 22; // D29-3
    pub const SPEC_PICKS_THE_MOVE: usize = 23; // D29-4
    pub const DETERMINISTIC_GIVEN_ITS_JOURNAL: usize = 24; // D29-5
    pub const EFFECTS_START_IN_LOG_ORDER: usize = 25; // X-3
    pub const REACHES_EGRESS_AT_LEAST_ONCE: usize = 26; // X-4, calls-held (K-3)
}

/// The state invariant of a property checked at a step: its bit was never set.
pub fn no_step_broke_it<const PROPERTY_BIT: usize>(_: &CallsModel, state: &KernelState) -> bool {
    state.ghost.failed_properties & (1 << PROPERTY_BIT) == 0
}

// ---------------------------------------------------------------- 3. the cache of the log's fold

/// fold(store.log), kept beside the state so that it is folded once per state. It is not
/// part of the state: it hashes to nothing and every two are equal.
#[derive(Clone, Debug, Default)]
pub struct LogFoldCache(pub Arc<FoldedLog>);

impl PartialEq for LogFoldCache {
    fn eq(&self, _: &Self) -> bool { true }
}
impl Eq for LogFoldCache {}
impl Hash for LogFoldCache {
    fn hash<H: Hasher>(&self, _: &mut H) {}
}

// ---------------------------------------------------------------- 4. pruning

impl CallsModel {
    /// Whether some node can still take b: Acquire is free while the owner is not active or is
    /// none, and otherwise needs a steal; a crash of the owner makes it not active, a fence none.
    fn b_can_be_taken_again(&self, state: &KernelState) -> bool {
        let config = &self.config;
        let a_fence_is_left = config.log_design == LogDesign::PerNodeLogSealed && !self.holder_rechecks_before_reply() && state.faults.fences < config.max_fences;
        state.faults.steals < config.max_steals
            || state.faults.crashes < config.max_crashes
            || a_fence_is_left
            || !state.acquire_would_steal()
    }

    /// A bound on the log's length: no run passes it.
    fn longest_log(&self) -> usize {
        let tries = self.config.call_tries as usize;
        let longest_effect = if self.workload_has_a_run() { 2 + MOST_CALLS as usize * (1 + 2 * tries) } else { 2 + 2 * tries };
        1 + self.config.workload.len() * longest_effect
    }

    /// A bound on the epoch: no run passes it.
    fn highest_epoch(&self) -> Epoch {
        2 + self.config.max_crashes + self.config.max_steals + 2 * self.config.max_fences
    }

    /// G-POS refuses this position at every length the log can still have.
    fn position_never_fits(&self, position: Position, log_length: usize) -> bool {
        (log_length..=self.longest_log()).all(|length| !part_fills_next_position(position, length))
    }

    /// G-EPOCH refuses this epoch at every value the store's epoch can still have.
    fn epoch_is_never_current(&self, part_epoch: Epoch, store_epoch: Epoch) -> bool {
        (store_epoch..=self.highest_epoch()).all(|epoch| !part_epoch_is_current(part_epoch, epoch))
    }

    /// Clears what no later step and no property can read, so that states differing only
    /// there are one state. README, reduction 13, says what this rests on.
    pub fn forget_what_nothing_reads(&self, next: &mut KernelState) {
        self.forget_parts_refused_for_good(next);
        self.forget_node_memory_nothing_reads(next);
        let log_fold = Arc::new(fold(self, &next.log));
        next.log_fold = LogFoldCache(log_fold.clone());
        if log_fold.calls.is_empty() { return; }
        // the call as each node will act on it: a Holder from its view, any other node from
        // the log, which Recover loads before the node becomes Holder
        let holder_views: Vec<Option<FoldedLog>> = next.nodes.iter().map(|node| {
            let view_length = node.view_length as usize;
            (node.role == Role::Holder && view_length < next.log.len()).then(|| fold(self, &next.log[..view_length]))
        }).collect();
        for &(call_id, call) in &log_fold.calls {
            self.forget_what_one_call_no_longer_needs(next, &log_fold, call_id, call, &holder_views);
        }
    }

    /// A part StoreReceive refuses for good; recoverTail takes only a part at the log's end.
    fn forget_parts_refused_for_good(&self, next: &mut KernelState) {
        let (log_length, store_epoch) = (next.log.len(), self.epoch_the_log_takes(next));
        let design_recovers_tails = self.design_recovers_tails();
        next.wire.retain(|message| match *message {
            Message::Append(_, part_epoch, position, _) => {
                let refused_by_position = (position as usize) < log_length && self.position_never_fits(position, log_length);
                let refused_by_epoch = !design_recovers_tails && self.epoch_is_never_current(part_epoch, store_epoch);
                !(refused_by_position || refused_by_epoch)
            }
            _ => true,
        });
    }

    /// A Follower's view and lease, a node's attempts once it can never be Holder again, and the
    /// record of a part that can never land.
    fn forget_node_memory_nothing_reads(&self, next: &mut KernelState) {
        let (log_length, store_epoch) = (next.log.len(), self.epoch_the_log_takes(next));
        let can_be_taken_again = self.b_can_be_taken_again(next);
        for node in next.nodes.iter_mut() {
            if node.role == Role::Follower {
                (node.view_length, node.epoch, node.leased) = (0, 0, false); // Acquire and Recover set them before any read
                if !can_be_taken_again {
                    (node.began, node.called, node.queried) = (vec![], vec![], vec![]); // never Holder again
                }
            }
            // a part at the log's end that G-EPOCH refuses for good never lands; Sync reads only its position
            let epoch_is_never_current = self.epoch_is_never_current(node.epoch, store_epoch);
            if let Some((position, record)) = node.inflight.as_mut() {
                if epoch_is_never_current && *position as usize >= log_length {
                    *record = Record { epoch: node.epoch, key: RecordKey::Client(u8::MAX), op: RecordOp::Create, by: record.by, leased: true };
                }
            }
        }
    }

    /// The wire, done, evidence and node memory of one call that no step and no property can
    /// read any more. `call` is the call as the log shows it.
    fn forget_what_one_call_no_longer_needs(&self, next: &mut KernelState, log_fold: &FoldedLog, call_id: CallId, call: CallState, holder_views: &[Option<FoldedLog>]) {
        let late_answer_can_land = !self.status_queries_are_on()
            && call.phase == CallPhase::Failed
            && log_fold.position_of(RecordKey::Late(call_id)).is_none();
        let call_is_over = call.has_ended() && !late_answer_can_land;
        let mut as_seen = vec![call];
        as_seen.extend(holder_views.iter().filter_map(|view| view.as_ref().and_then(|folded| folded.call(call_id))));
        let started_somewhere = |attempt: Attempt| as_seen.iter().any(|seen| seen.phase == CallPhase::Started(attempt));
        let waiting_somewhere = |attempt: Attempt| as_seen.iter().any(|seen| seen.waits_for_status_of(attempt));
        let done_can_still_be_read = !self.calls_use_egress()
            || (!call_is_over && self.status_queries_are_on() && self.destination(call.destination).has_status_query);
        let key_is_done = contains_sorted(&next.done, &(call.destination, call.key));

        next.wire.retain(|message| match *message {
            Message::CallAns(key, attempt, result) if key == call.key => {
                started_somewhere(attempt) || (late_answer_can_land && result == CallResult::Answer)
            }
            Message::CallReq(_, key, attempt) if key == call.key => {
                started_somewhere(attempt) || late_answer_can_land || (done_can_still_be_read && !key_is_done)
            }
            Message::StatusReq(_, key, attempt) | Message::StatusAns(key, attempt, _) if key == call.key => {
                waiting_somewhere(attempt)
            }
            _ => true,
        });
        if !done_can_still_be_read {
            next.done.retain(|entry| entry.1 != call.key);
        }

        // the evidence E-5 and E-6 read when a record of this call lands, which needs the log
        // at the attempt the record is for
        let ghost = &mut next.ghost;
        ghost.answers_ever_on_wire.retain(|&(key, attempt)| key != call.key || call.phase == CallPhase::Started(attempt));
        ghost.dones_ever_on_wire.retain(|&(key, attempt)| key != call.key || call.waits_for_status_of(attempt));
        ghost.status_queries_sent.retain(|&(key, attempt)| key != call.key || (call.phase == CallPhase::Idle && call.tries == attempt));

        // E-4 reads a key's earlier send only while another can follow: a began entry for this call
        let some_node_can_still_send = next.nodes.iter().any(|node| node.began.iter().any(|entry| entry.0 == call_id));
        if call_is_over && !some_node_can_still_send {
            next.ghost.keys_sent_to_at_most_once.retain(|key| *key != call.key);
        }

        for (node_index, node) in next.nodes.iter_mut().enumerate() {
            // views only grow, so once an attempt is past in this view it stays past: the call
            // ended, a later attempt began, or this attempt ended
            let in_view = holder_views[node_index].as_ref().and_then(|folded| folded.call(call_id)).unwrap_or(call);
            let attempt_is_past = |attempt: Attempt| {
                in_view.has_ended()
                    || in_view.tries > attempt
                    || (in_view.tries == attempt && !matches!(in_view.phase, CallPhase::Started(_)))
            };
            let began_for_nothing: Vec<(CallId, Attempt)> = node.began.iter().copied().filter(|&(began_call, attempt)| {
                began_call == call_id
                    && attempt_is_past(attempt)
                    && !node_began_attempt_and_sees_it_started(node, &in_view, call_id, attempt)
            }).collect();
            node.began.retain(|entry| !began_for_nothing.contains(entry));
            node.called.retain(|&(called_call, attempt)| called_call != call_id || !attempt_is_past(attempt));
            // G-QUERY reads queried = j only while the call is idle at j with last unknown
            let query_is_spent = |attempt: Attempt| {
                in_view.has_ended()
                    || in_view.tries > attempt
                    || (in_view.tries == attempt && in_view.phase == CallPhase::Idle && in_view.last != Some(CallResult::Unknown))
            };
            node.queried.retain(|&(queried_call, attempt)| queried_call != call_id || !query_is_spent(attempt));
        }
    }

    // ------------------------------------------------------------ 5. renaming nodes

    /// Nodes are interchangeable: rename them in an order read off the state. Any renaming
    /// is sound; a more canonical one only merges more states.
    pub fn rename_nodes_in_canonical_order(&self, mut state: KernelState) -> KernelState {
        let mut order: Vec<usize> = (0..state.nodes.len()).collect();
        order.sort_by(|&first, &second| {
            let (a, b) = (&state.nodes[first], &state.nodes[second]);
            (a.role, a.epoch, a.view_length, a.inflight, a.leased, &a.began, &a.called, &a.queried)
                .cmp(&(b.role, b.epoch, b.view_length, b.inflight, b.leased, &b.began, &b.called, &b.queried))
        });
        let mut new_name = vec![0u8; order.len()];
        order.iter().enumerate().for_each(|(new, &old)| new_name[old] = new as u8);
        if new_name.iter().enumerate().all(|(old, &new)| old as u8 == new) { return state; }
        let rename_in_record = |record: Record| Record { by: new_name[record.by as usize], ..record };
        state.nodes = order.iter().map(|&old| NodeState {
            inflight: state.nodes[old].inflight.map(|(position, record)| (position, rename_in_record(record))),
            ..state.nodes[old].clone()
        }).collect();
        state.log = state.log.iter().map(|&record| rename_in_record(record)).collect();
        state.wire = state.wire.iter().map(|&message| match message {
            Message::Append(sender, epoch, position, record) => {
                Message::Append(new_name[sender as usize], epoch, position, rename_in_record(record))
            }
            _ => message,
        }).collect();
        state.wire.sort();
        state.owner = state.owner.map(|owner| new_name[owner as usize]);
        state.ghost.grantee = state.ghost.grantee.iter().map(|grantee| grantee.map(|node| new_name[node as usize])).collect();
        state
    }

    // ------------------------------------------------------------ 6. is any step enabled?

    /// No step is enabled. Each thread keeps the last answer, keyed by the state's
    /// fingerprint, since a check asks it for several properties of one state.
    pub fn no_step_is_enabled(&self, state: &KernelState) -> bool {
        thread_local! { static LAST_ANSWER: Cell<(u64, bool)> = const { Cell::new((0, false)) }; }
        let mut hasher = DefaultHasher::new();
        state.hash(&mut hasher);
        let fingerprint = hasher.finish() | 1;
        let remembered = LAST_ANSWER.with(|last| {
            let (key, answer) = last.get();
            (key == fingerprint).then_some(answer)
        });
        if let Some(answer) = remembered { return answer; }
        let mut actions = Vec::new();
        self.actions(state, &mut actions);
        let answer = actions.into_iter().all(|action| self.next_state(state, action).is_none());
        LAST_ANSWER.with(|last| last.set((fingerprint, answer)));
        answer
    }
}
