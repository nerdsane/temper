//! Section 5's properties that the steps of 4.6 and the reduced rest can break, each with
//! its witness from section 6, the five rules of decision 29 (D29-1 to D29-5), and the size
//! witnesses that show what a run reached.
//!
//! A property over the log, the receipts or the sends is checked at the step that can
//! falsify it, by `check_at_this_step`, and a failure sets its bit in the ghost
//! `failed_properties`. That is the state invariant itself: the log only grows at its end
//! (SC-5(a), proven), a receipt and a send are events, and every prefix of the log was once the
//! whole log, checked when its last record landed. The other properties are read off the state.
//!
//! No property calls a step's check: S-1(a) uses its own copy of valid
//! (`record_is_valid_by_the_protocol`), and W-SC1 reads G-EPOCH only to say which part the store
//! would refuse. Some properties cannot fail unless a step is changed, and are kept to catch
//! such a change: S-1(a) (stage checks valid), LS-1 (stage checks the lease), H-1a (Request
//! stores the key it sends), D29-3 (SendCall is the only door here), D29-4 (a run's result has
//! no move in it) and D29-5 (the module is a function of its replies). The race models under
//! races/ show what each of those rules stops.
//!
//! calls-held adds what the second plant round found unread (../../plant-round-2/RESULTS-2.md,
//! on-host/calls): E-5 reads a page with more as it reads a last page (K-1); D29-5 replays the
//! function through its own copy of what the kernel hands back, not the step's (K-2); X-4, S-DOOR-12's
//! first words at an at-most-once destination, read from the ghost of what was sent (K-3).

use crate::calling_module::*;
use crate::model::*;
use crate::search_machinery::property_bit::*;
use crate::search_machinery::{GhostState, StepEvent, no_step_broke_it};
use stateright::Property;

/// One property. `holds` is what a check evaluates at every state.
pub struct PropertyEntry {
    pub id: &'static str,
    pub holds: fn(&CallsModel, &KernelState) -> bool,
    pub witnesses: &'static [&'static str],
    pub applies: fn(&CallsModel) -> bool,
}

/// A witness. One `for_information` shows what the run reached, and no property rests on it.
pub struct WitnessEntry {
    pub id: &'static str,
    pub text: &'static str,
    pub reached_at: fn(&CallsModel, &KernelState) -> bool,
    pub for_information: bool,
}

// ---------------------------------------------------------------- checks at the step that can break them

/// Checks this step's landed record, receipts and sends, then drops the events.
pub fn check_at_this_step(model: &CallsModel, state: &KernelState, next: &mut KernelState) {
    if next.log.len() > state.log.len() {
        check_landed_record(model, state, next);
    }
    let requests_came_through_the_door = every_new_request_came_through_the_door(state, next);
    next.ghost.record_check(ONE_DOOR, requests_came_through_the_door);
    for event in std::mem::take(&mut next.ghost.events) {
        match event {
            StepEvent::Receipt(key, client_move, position) => check_receipt(next, key, client_move, position),
            StepEvent::CallSent { call, destination, key, attempt, by } => {
                check_send(model, state, next, call, destination, key, attempt, by)
            }
            StepEvent::StatusAsked(key, attempt) => insert_sorted(&mut next.ghost.status_queries_sent, (key, attempt)),
            StepEvent::AnswerOnWire(key, attempt) => insert_sorted(&mut next.ghost.answers_ever_on_wire, (key, attempt)),
            StepEvent::DoneOnWire(key, attempt) => insert_sorted(&mut next.ghost.dones_ever_on_wire, (key, attempt)),
        }
    }
}

/// D29-3, part one: a request new on the wire was sent by this step's door.
fn every_new_request_came_through_the_door(state: &KernelState, next: &KernelState) -> bool {
    next.wire.iter().all(|message| {
        let Message::CallReq(destination, key, attempt) = *message else { return true };
        let sent_by_this_step = next.ghost.events.iter().any(|event| {
            matches!(*event, StepEvent::CallSent { destination: sent_to, key: sent_key, attempt: sent_attempt, .. }
                if (sent_to, sent_key, sent_attempt) == (destination, key, attempt))
        });
        contains_sorted(&state.wire, message) || sent_by_this_step
    })
}

/// SC-1(b), SC-2, SC-3, S-1(a), LS-1, E-3, E-5, E-6, D29-2(c), D29-4, D29-5 and X-3, at the record that just landed.
fn check_landed_record(model: &CallsModel, state: &KernelState, next: &mut KernelState) {
    let position = state.log.len();
    let record = next.log[position];
    let before = state.folded_log();
    let after = fold(model, &next.log);
    let ghost = &mut next.ghost;
    ghost.record_check(ONE_HOLDER_PER_EPOCH, record_is_by_its_epochs_grantee(ghost, &record));
    let commits_under_a_good_epoch = if model.holder_rechecks_before_reply() {
        record_is_not_older_than_the_latest_snap(state, &record)
    } else {
        record_commits_under_the_current_epoch(ghost, position, &record)
    };
    ghost.record_check(COMMIT_ONLY_UNDER_CURRENT_EPOCH, commits_under_a_good_epoch);
    ghost.record_check(ONE_COMMIT_PER_MOVE, before.position_of(record.key).is_none());
    ghost.record_check(CHECKED_AT_ITS_POSITION, record_is_valid_by_the_protocol(model, before, &record));
    ghost.record_check(DECIDED_UNDER_LEASE, record.leased);
    ghost.record_check(ONE_IN_FLIGHT_PER_RECORD, at_most_one_effect_is_in_flight(&after));
    if let RecordOp::End(call_id, attempt, CallResult::Unknown) = record.op {
        ghost.record_check(UNKNOWN_PUT_TO_QUERY, !unknown_end_skipped_the_status_query(model, &after, call_id));
        if let Some(call) = after.call(call_id) {
            if model.is_at_most_once(call.destination) && call.phase == CallPhase::Unknown {
                ghost.record_check(REACHES_THE_DOOR_AT_LEAST_ONCE, unknown_end_follows_a_send_or_a_takeover(ghost, &next.log, &call, call_id, attempt, &record));
            }
        }
    }
    if let RecordOp::Begin(call_id, _) | RecordOp::End(call_id, _, _) | RecordOp::Settle(call_id) | RecordOp::Unsettled(call_id) = record.op {
        if let Some(call) = before.call(call_id) {
            ghost.record_check(CALL_OUTCOME_TRUE, call_outcome_is_true(ghost, &call, &record));
            if matches!(record.op, RecordOp::Begin(..) | RecordOp::Unsettled(_)) {
                ghost.record_check(QUERY_BEFORE_RESEND, status_was_asked_before_resend(model, ghost, &call));
            }
        }
    }
    if let RecordOp::Begin(call_id, 1) | RecordOp::DoorCall(call_id, _) = record.op {
        ghost.record_check(EFFECTS_START_IN_LOG_ORDER, !an_earlier_effect_has_not_ended(before, call_id));
    }
    if let RecordOp::DoorCall(call_id, _) = record.op {
        ghost.record_check(DETERMINISTIC_GIVEN_ITS_JOURNAL, function_asks_for_this_given_its_journal(before, call_id.at_place(0), &record));
        ghost.record_check(ONE_DOOR, call_id.place <= MOST_CALLS); // the contract's most calls, enforced at run time
    }
    if let RecordOp::RunEnd(run, result, picked_move) = record.op {
        ghost.record_check(DETERMINISTIC_GIVEN_ITS_JOURNAL, function_asks_for_this_given_its_journal(before, run, &record));
        ghost.record_check(SPEC_PICKS_THE_MOVE, picked_move == the_specs_table(result));
        ghost.record_check(CALL_OUTCOME_TRUE, before.run(run).is_some_and(|state| state.result.is_none()));
    }
}

/// FENCE's second value replaces SC-2: no restore that follows a later owner's first Snap holds a
/// record the replaced owner wrote after that Snap (2.2).
fn record_is_not_older_than_the_latest_snap(state: &KernelState, record: &Record) -> bool {
    record.epoch >= state.highest_snap_epoch
}

/// SC-1(b): a record was sent by the node its epoch was granted to.
fn record_is_by_its_epochs_grantee(ghost: &GhostState, record: &Record) -> bool {
    ghost.grantee.get(record.epoch as usize) == Some(&Some(record.by))
}

/// SC-2: a record's epoch was granted by the time its position was filled, and no later epoch
/// was granted by then.
fn record_commits_under_the_current_epoch(ghost: &GhostState, position: usize, record: &Record) -> bool {
    let granted_at = &ghost.granted_at;
    let its_epoch_was_granted = granted_at.get(record.epoch as usize).is_some_and(|&at| at as usize <= position);
    its_epoch_was_granted
        && (1..granted_at.len()).all(|epoch| granted_at[epoch] as usize > position || record.epoch as usize >= epoch)
}

/// E-3: at most one effect of the record is in flight, a calling module's whole run counting as one.
fn at_most_one_effect_is_in_flight(folded: &FoldedLog) -> bool {
    let plain_calls = folded.calls.iter().filter(|(call_id, call)| call_id.place == 0 && call.is_in_flight()).count();
    let runs = folded.runs.iter().filter(|(run, state)| {
        state.result.is_none() && folded.calls.iter().any(|(call_id, _)| call_id.is_of_the_same_move(run))
    }).count();
    plain_calls + runs <= 1
}

/// D29-2(c) fails when an unknown outcome ends a call before its status query is asked. At a
/// destination that also declares at most once the query is not asked (R-23).
fn unknown_end_skipped_the_status_query(model: &CallsModel, after: &FoldedLog, call_id: CallId) -> bool {
    after.call(call_id).is_some_and(|call| {
        call.phase == CallPhase::Unknown && model.destination(call.destination).has_status_query && !model.is_at_most_once(call.destination)
    })
}

/// X-3 fails when an effect starts while one earlier in the log, which `position` orders, has not ended.
fn an_earlier_effect_has_not_ended(folded: &FoldedLog, call_id: CallId) -> bool {
    let earlier_call = folded.calls.iter().any(|(other, call)| other.position < call_id.position && !call.has_ended());
    let earlier_run = folded.runs.iter().any(|(run, state)| run.position < call_id.position && state.result.is_none());
    earlier_call || earlier_run
}

/// D29-4: the spec's table, written again, so that a change to the step is not also a change to the property.
fn the_specs_table(result: RunResult) -> SpecMove {
    if result == RunResult::Complete { SpecMove::TakeTheAnswer } else { SpecMove::TakeTheFailurePath }
}

/// X-4 (calls-held, K-3): S-DOOR-12, "Every outside effect a committed move asks for reaches the
/// door at least once", at an at-most-once destination, where an unknown end is final: the call's
/// key was sent, read from the ghost `keys_sent_to_at_most_once` that SendCall's own event fills, or
/// a takeover came between its start and its send, which is F4's route (the attempt's start was
/// journaled under an older epoch than its unknown end, so a later holder found a start with no end,
/// R-7) and is excused here as F4's proposed wording excuses it: "unless every attempt it may make
/// was journaled by a holder lost before its send, when it ends unknown". So an unknown end by the
/// holder that journaled the start, which never sent it, fails: an unload that loses the go-ahead.
fn unknown_end_follows_a_send_or_a_takeover(ghost: &GhostState, log: &[Record], call: &CallState, call_id: CallId, attempt: Attempt, end: &Record) -> bool {
    let sent = contains_sorted(&ghost.keys_sent_to_at_most_once, &call.key);
    let start_epoch = log.iter().find(|record| record.starts_attempt(call_id, attempt)).map(|start| start.epoch);
    let a_takeover_came_between = start_epoch.is_some_and(|epoch| epoch < end.epoch);
    sent || a_takeover_came_between
}

/// D29-5's own copy of what the kernel hands a run's function back for a door call's final outcome
/// (calls-held, K-2), so that a change to the step's `reply_to_the_function` is not also a change to
/// the property. S-MODULE-11: "the door's function returns the reply, failed, refused or unknown, and
/// a status query's done with no body reaches the module as unknown".
fn reply_the_function_is_handed(call: &CallState) -> Option<DoorReply> {
    match (call.phase, call.last) {
        (CallPhase::Answered, Some(CallResult::AnswerMore)) => Some(DoorReply::MorePages),
        (CallPhase::Answered, Some(CallResult::Answer)) => Some(DoorReply::LastPage),
        (CallPhase::Answered, _) | (CallPhase::Unknown, _) => Some(DoorReply::Unknown),
        (CallPhase::Failed, _) => Some(DoorReply::Failed),
        _ => None,
    }
}

/// D29-5: run the function again on the journal this record extends. Each request it makes matches
/// the journal, and this record is what it does next.
fn function_asks_for_this_given_its_journal(before: &FoldedLog, run: RunId, record: &Record) -> bool {
    let mut replies = vec![];
    for place in 1..=MOST_CALLS {
        let Some(call) = before.call(run.at_place(place)) else { break };
        if paging_module(&replies) != ModuleStep::CallTheDoor(call.request) { return false; }
        let Some(reply) = reply_the_function_is_handed(&call) else { return false };
        replies.push(reply);
    }
    match record.op {
        RecordOp::DoorCall(call_id, request) => call_id.place as usize == replies.len() + 1 && paging_module(&replies) == ModuleStep::CallTheDoor(request),
        RecordOp::RunEnd(_, result, _) => paging_module(&replies) == ModuleStep::Return(result),
        _ => false,
    }
}

/// E-5: a final outcome stays final, and a call is answered only from the destination. A page with
/// more is an answer too (calls-held, K-1; S-MODULE-11: "the kernel hands back each journaled reply").
fn call_outcome_is_true(ghost: &GhostState, call: &CallState, record: &Record) -> bool {
    let has_evidence = match record.op {
        RecordOp::End(_, attempt, CallResult::Answer | CallResult::AnswerMore) => contains_sorted(&ghost.answers_ever_on_wire, &(call.key, attempt)),
        RecordOp::Settle(_) => contains_sorted(&ghost.dones_ever_on_wire, &(call.key, call.tries)),
        _ => true,
    };
    !call.has_ended() && has_evidence
}

/// E-6: a Begin after an unknown outcome, or an Unsettled, follows the latest attempt's status query.
fn status_was_asked_before_resend(model: &CallsModel, ghost: &GhostState, call: &CallState) -> bool {
    let follows_an_unknown = call.tries >= 1 && call.last == Some(CallResult::Unknown);
    let has_status_query = model.destination(call.destination).has_status_query;
    let was_asked = contains_sorted(&ghost.status_queries_sent, &(call.key, call.tries));
    !follows_an_unknown || !has_status_query || was_asked
}

/// SC-5(b), S-2(a) and S-2(c), at a receipt.
fn check_receipt(next: &mut KernelState, key: RecordKey, client_move: ClientMove, position: Position) {
    let record_there = next.log.get(position as usize).copied();
    let ghost = &mut next.ghost;
    ghost.record_check(NO_LOST_CONFIRMED_MOVE, record_there.is_some_and(|record| record.key == key));
    ghost.record_check(RECEIPT_NAMES_ITS_OWN_MOVE, record_there.is_some_and(|record| record.client_move() == Some(client_move)));
    match ghost.receipts.iter().find(|receipt| receipt.0 == key).copied() {
        Some((_, first_position)) => ghost.record_check(ONE_FIRST_RECEIPT, first_position == position),
        None => insert_sorted(&mut ghost.receipts, (key, position)),
    }
}

/// E-1, E-2, E-4, X-1, D29-1 to D29-3 and H-1a, at a send. A handler's send is attempt 0.
fn check_send(model: &CallsModel, state: &KernelState, next: &mut KernelState, call_id: CallId, destination: DestinationId, key: CallKey, attempt: Attempt, by: Node) {
    // the Call move a handler sends for is staged in the same step, so it is still in flight
    let stored_key = next.stored_key_of_call(call_id).or_else(|| match next.nodes[by as usize].inflight {
        Some((_, Record { op: RecordOp::Call(_, staged_key), .. })) if staged_key == call_id => Some(staged_key),
        _ => None,
    });
    next.ghost.record_check(STORED_KEY, stored_key.is_none_or(|stored| stored == key));
    if attempt >= 1 {
        let start_position = next.log.iter().position(|record| record.by == by && record.starts_attempt(call_id, attempt));
        let move_is_committed = next.stored_key_of_call(call_id).is_some();
        next.ghost.record_check(CALL_AFTER_CONFIRM, start_position.is_some() && move_is_committed);
        // D29-1: its move and its start are in what the sender's rechecked replies told it
        let sender = &state.nodes[by as usize];
        let view_holds_the_start = start_position.is_some_and(|position| position < sender.view_length as usize);
        let view_holds_the_move = (key.position as usize) < sender.view_length as usize;
        next.ghost.record_check(NO_EFFECT_BEFORE_THE_COMMIT, view_holds_the_start && view_holds_the_move);
        // D29-2(a): journaled, with the key its move stored from the move's actor and position
        let move_there = next.log.get(key.position as usize);
        let key_names_its_move = move_there.is_some_and(|record| record.key == RecordKey::Client(key.client_key) && record.client_move().is_some());
        next.ghost.record_check(JOURNALED_WITH_ITS_KEY, start_position.is_some() && key_names_its_move);
        // D29-2(b): each journaled start is sent once, by the node that journaled it, never again
        let began_and_not_yet_sent = contains_sorted(&sender.began, &(call_id, attempt)) && !contains_sorted(&sender.called, &(call_id, attempt));
        next.ghost.record_check(REPLAYED_FROM_THE_RECORD, began_and_not_yet_sent);
        // D29-3, part two: to the destination the move declared
        next.ghost.record_check(ONE_DOOR, next.declared_destination_of_call(call_id) == Some(destination));
        // X-1: after the done answer is journaled, only a start journaled before it may still go out
        let settle_position = next.log.iter().position(|record| record.op == RecordOp::Settle(call_id));
        let start_came_before_the_done = match (start_position, settle_position) {
            (Some(start), Some(settle)) => start < settle,
            _ => true,
        };
        next.ghost.record_check(NO_ATTEMPT_BEGUN_AFTER_DONE, start_came_before_the_done);
    } else {
        next.ghost.record_check(ONE_DERIVED_KEY, key == model.key_of_call_move(call_id.client_key, 0));
        let sends = &mut next.ghost.handler_sends;
        sends.one_call_went_twice |= sends.calls_sent.contains(&call_id);
        insert_sorted(&mut sends.calls_sent, call_id);
    }
    if model.is_at_most_once(destination) {
        let sent_before = contains_sorted(&next.ghost.keys_sent_to_at_most_once, &key);
        next.ghost.record_check(AT_MOST_ONCE_DESTINATION, !sent_before);
        insert_sorted(&mut next.ghost.keys_sent_to_at_most_once, key);
    }
}

/// S-1(a): valid(S, r) of 3.2, written again, so that a change to the step's check is not also a
/// change to the property.
fn record_is_valid_by_the_protocol(model: &CallsModel, folded: &FoldedLog, record: &Record) -> bool {
    let idle_call = |call_id: CallId| folded.call(call_id).filter(|call| call.phase == CallPhase::Idle);
    let another_in_flight = |call_id: CallId| {
        let another_call = folded.calls.iter().any(|(other_id, other)| {
            !other_id.is_of_the_same_move(&call_id)
                && (matches!(other.phase, CallPhase::Started(_)) || (other.phase == CallPhase::Idle && other.tries >= 1))
        });
        let another_run = folded.runs.iter().any(|(run, state)| {
            !run.is_of_the_same_move(&call_id) && state.result.is_none() && folded.calls.iter().any(|(other_id, _)| other_id.is_of_the_same_move(run))
        });
        another_call || another_run
    };
    folded.position_of(record.key).is_none() && match record.op {
        RecordOp::Create => !folded.b_is_open,
        RecordOp::Call(..) | RecordOp::Run(..) => folded.b_is_open,
        RecordOp::Begin(call_id, attempt) => {
            idle_call(call_id).is_some_and(|call| attempt == call.tries + 1 && attempt <= model.config.call_tries) && !another_in_flight(call_id)
        }
        RecordOp::DoorCall(call_id, _) => {
            let run = folded.run(call_id.at_place(0));
            run.is_some_and(|run| run.result.is_none()) && folded.call(call_id).is_none() && !another_in_flight(call_id)
                && (1..call_id.place).all(|place| folded.call(call_id.at_place(place)).is_some_and(|call| !call.is_in_flight()))
        }
        RecordOp::RunEnd(run, ..) => {
            folded.run(run).is_some_and(|state| state.result.is_none())
                && folded.calls.iter().all(|(call_id, call)| !call_id.is_of_the_same_move(&run) || !call.is_in_flight())
        }
        RecordOp::Unsettled(call_id) => idle_call(call_id).is_some_and(|call| {
            call.tries == model.config.call_tries && call.last == Some(CallResult::Unknown)
        }),
        RecordOp::End(call_id, attempt, _) => folded.call(call_id).is_some_and(|call| call.phase == CallPhase::Started(attempt)),
        RecordOp::Settle(call_id) => idle_call(call_id).is_some_and(|call| call.last == Some(CallResult::Unknown)),
        RecordOp::Late(call_id) => folded.call(call_id).is_some_and(|call| call.phase == CallPhase::Failed),
    }
}

// ---------------------------------------------------------------- what properties and witnesses read off a state

/// L-5's "ends": answered, failed, or unknown where the status query is on.
fn call_has_ended_for_liveness(model: &CallsModel, call: &CallState) -> bool {
    matches!(call.phase, CallPhase::Answered | CallPhase::Failed)
        || (call.phase == CallPhase::Unknown && model.status_queries_are_on())
}

/// L-5's goal: every call has ended, and every run has its final outcome.
pub fn every_call_has_ended(model: &CallsModel, state: &KernelState) -> bool {
    let folded = state.folded_log();
    folded.calls.iter().all(|(_, call)| call_has_ended_for_liveness(model, call)) && folded.runs.iter().all(|(_, run)| run.result.is_some())
}

fn call_moves_in_log(state: &KernelState) -> usize {
    state.log.iter().filter(|record| matches!(record.op, RecordOp::Call(..) | RecordOp::Run(..))).count()
}

/// H-1b's goal: the destination of every committed Call move has performed it.
pub fn every_committed_call_reached_its_destination(state: &KernelState) -> bool {
    state.log.iter().all(|record| match record.op {
        RecordOp::Call(destination, key) => contains_sorted(&state.done, &(destination, key)),
        _ => true,
    })
}

fn a_crash_or_steal_happened(state: &KernelState) -> bool { state.faults.crashes + state.faults.steals > 0 }

/// W-E5: a call that ends answered after a retry. W-L5b and the fair check read it too.
pub fn a_call_was_answered_after_a_retry(_: &CallsModel, state: &KernelState) -> bool {
    state.folded_log().calls.iter().any(|(_, call)| call.phase == CallPhase::Answered && call.tries >= 2)
}

// ---------------------------------------------------------------- properties read off the state

/// SC-1(a): two different active nodes never have the same epoch.
fn no_two_active_nodes_share_an_epoch(_: &CallsModel, state: &KernelState) -> bool {
    state.nodes.iter().enumerate().all(|(index, node)| {
        !node.is_active() || state.nodes[..index].iter().all(|earlier| !earlier.is_active() || earlier.epoch != node.epoch)
    })
}

/// S-4: a current Holder's view holds every record from before its epoch.
fn holder_recovered_before_serving(_: &CallsModel, state: &KernelState) -> bool {
    state.nodes.iter().filter(|node| node.role == Role::Holder && node.epoch == state.epoch).all(|node| {
        state.log.iter().enumerate().all(|(position, record)| record.epoch >= node.epoch || position < node.view_length as usize)
    })
}

/// L-5 as quiescence (5.3): at a state with no step enabled, every call has ended.
fn every_call_has_ended_when_no_step_is_enabled(model: &CallsModel, state: &KernelState) -> bool {
    !model.no_step_is_enabled(state) || every_call_has_ended(model, state)
}

/// H-1b as quiescence: at a state with no step enabled, every committed call reached its destination.
fn every_call_reached_its_destination_when_no_step_is_enabled(model: &CallsModel, state: &KernelState) -> bool {
    !model.no_step_is_enabled(state) || every_committed_call_reached_its_destination(state)
}

// ---------------------------------------------------------------- when a property applies

fn in_every_run(_: &CallsModel) -> bool { true }

fn when_calls_go_through_the_door(model: &CallsModel) -> bool { model.calls_go_through_the_door() }

fn when_calls_come_from_handlers(model: &CallsModel) -> bool { !model.calls_go_through_the_door() }

fn when_at_most_once_destination_is_called(model: &CallsModel) -> bool {
    model.calls_go_through_the_door() && model.workload_calls(|model, destination| model.is_at_most_once(destination))
}

fn when_status_queries_are_used(model: &CallsModel) -> bool {
    model.calls_go_through_the_door()
        && model.status_queries_are_on()
        && model.workload_calls(|model, destination| {
            model.destination(destination).has_status_query && !model.is_at_most_once(destination)
        })
}

fn when_a_run_is_in_the_workload(model: &CallsModel) -> bool {
    model.calls_go_through_the_door() && model.workload_has_a_run()
}

pub const SAFETY_PROPERTIES: &[PropertyEntry] = &[
    PropertyEntry { id: "SC-1a OneHolderPerEpoch", holds: no_two_active_nodes_share_an_epoch, witnesses: &["W-SC1"], applies: in_every_run },
    PropertyEntry { id: "SC-1b OneHolderPerEpoch", holds: no_step_broke_it::<ONE_HOLDER_PER_EPOCH>, witnesses: &["W-SC1"], applies: in_every_run },
    PropertyEntry { id: "SC-2 CommitOnlyUnderCurrentEpoch", holds: no_step_broke_it::<COMMIT_ONLY_UNDER_CURRENT_EPOCH>, witnesses: &["W-SC1"], applies: in_every_run },
    PropertyEntry { id: "SC-3 OneCommitPerMove", holds: no_step_broke_it::<ONE_COMMIT_PER_MOVE>, witnesses: &["W-SC3"], applies: in_every_run },
    PropertyEntry { id: "SC-5b NoLostConfirmedMove", holds: no_step_broke_it::<NO_LOST_CONFIRMED_MOVE>, witnesses: &["W-SC5"], applies: in_every_run },
    PropertyEntry { id: "S-1a CheckedAtItsPosition", holds: no_step_broke_it::<CHECKED_AT_ITS_POSITION>, witnesses: &[], applies: in_every_run },
    PropertyEntry { id: "S-2a FirstReceipt", holds: no_step_broke_it::<RECEIPT_NAMES_ITS_OWN_MOVE>, witnesses: &["W-SC3"], applies: in_every_run },
    PropertyEntry { id: "S-2c FirstReceipt", holds: no_step_broke_it::<ONE_FIRST_RECEIPT>, witnesses: &["W-SC3"], applies: in_every_run },
    PropertyEntry { id: "S-4 RecoveredBeforeServe", holds: holder_recovered_before_serving, witnesses: &["W-SC1"], applies: in_every_run },
    PropertyEntry { id: "LS-1 DecidedUnderLease", holds: no_step_broke_it::<DECIDED_UNDER_LEASE>, witnesses: &["W-LS1"], applies: in_every_run },
    PropertyEntry { id: "E-1 CallAfterConfirm", holds: no_step_broke_it::<CALL_AFTER_CONFIRM>, witnesses: &["W-E1"], applies: when_calls_go_through_the_door },
    PropertyEntry { id: "E-2 StoredKey", holds: no_step_broke_it::<STORED_KEY>, witnesses: &["W-E1"], applies: in_every_run },
    PropertyEntry { id: "E-3 OneInFlightPerRecord", holds: no_step_broke_it::<ONE_IN_FLIGHT_PER_RECORD>, witnesses: &["W-E3"], applies: when_calls_go_through_the_door },
    PropertyEntry { id: "E-4 AtMostOnceDestination", holds: no_step_broke_it::<AT_MOST_ONCE_DESTINATION>, witnesses: &["W-E4"], applies: when_at_most_once_destination_is_called },
    PropertyEntry { id: "E-5 CallOutcomeTrue", holds: no_step_broke_it::<CALL_OUTCOME_TRUE>, witnesses: &["W-E5"], applies: when_calls_go_through_the_door },
    PropertyEntry { id: "E-6 QueryBeforeResend", holds: no_step_broke_it::<QUERY_BEFORE_RESEND>, witnesses: &["W-E6"], applies: when_status_queries_are_used },
    PropertyEntry { id: "D29-1 NoEffectBeforeTheCommit", holds: no_step_broke_it::<NO_EFFECT_BEFORE_THE_COMMIT>, witnesses: &["W-E1"], applies: when_calls_go_through_the_door },
    PropertyEntry { id: "D29-2a JournaledWithItsKey", holds: no_step_broke_it::<JOURNALED_WITH_ITS_KEY>, witnesses: &["W-E1"], applies: when_calls_go_through_the_door },
    PropertyEntry { id: "D29-2b ReplayedFromTheRecord", holds: no_step_broke_it::<REPLAYED_FROM_THE_RECORD>, witnesses: &["W-E1"], applies: when_calls_go_through_the_door },
    PropertyEntry { id: "D29-2c UnknownPutToTheQuery", holds: no_step_broke_it::<UNKNOWN_PUT_TO_QUERY>, witnesses: &["W-X2"], applies: when_status_queries_are_used },
    PropertyEntry { id: "D29-3 OneDoor", holds: no_step_broke_it::<ONE_DOOR>, witnesses: &["W-E1"], applies: when_calls_go_through_the_door },
    PropertyEntry { id: "D29-4 SpecPicksTheMove", holds: no_step_broke_it::<SPEC_PICKS_THE_MOVE>, witnesses: &["W-RUN-PAGES", "W-RUN-FAILS"], applies: when_a_run_is_in_the_workload },
    PropertyEntry { id: "D29-5 DeterministicGivenItsJournal", holds: no_step_broke_it::<DETERMINISTIC_GIVEN_ITS_JOURNAL>, witnesses: &["W-RUN-REPLAY"], applies: when_a_run_is_in_the_workload },
    PropertyEntry { id: "X-1 NoAttemptBegunAfterDone", holds: no_step_broke_it::<NO_ATTEMPT_BEGUN_AFTER_DONE>, witnesses: &["W-X1"], applies: when_status_queries_are_used },
    PropertyEntry { id: "X-3 EffectsStartInLogOrder", holds: no_step_broke_it::<EFFECTS_START_IN_LOG_ORDER>, witnesses: &["W-E3"], applies: when_calls_go_through_the_door },
    PropertyEntry { id: "X-4 ReachesTheDoorAtLeastOnce", holds: no_step_broke_it::<REACHES_THE_DOOR_AT_LEAST_ONCE>, witnesses: &["W-E4"], applies: when_at_most_once_destination_is_called },
    PropertyEntry { id: "H-1a OneDerivedKey", holds: no_step_broke_it::<ONE_DERIVED_KEY>, witnesses: &["W-H1a"], applies: when_calls_come_from_handlers },
];

pub const LIVENESS_PROPERTIES: &[PropertyEntry] = &[
    PropertyEntry { id: "L-5 CallEnds", holds: every_call_has_ended_when_no_step_is_enabled, witnesses: &["W-L5", "W-L5b"], applies: when_calls_go_through_the_door },
    PropertyEntry { id: "H-1b CallReachesDest", holds: every_call_reached_its_destination_when_no_step_is_enabled, witnesses: &["W-H1b"], applies: when_calls_come_from_handlers },
];

// ---------------------------------------------------------------- witnesses

/// W-SC1
fn older_active_node_has_a_part_the_store_refuses(_: &CallsModel, state: &KernelState) -> bool {
    state.nodes.iter().filter(|node| node.is_active()).count() >= 2
        && state.nodes.iter().any(|node| {
            node.is_active()
                && !part_epoch_is_current(node.epoch, state.epoch)
                && node.inflight.is_some_and(|(position, _)| position as usize == state.log.len())
        })
}

/// W-SC3
fn repeat_can_reach_a_holder_that_took_over(model: &CallsModel, state: &KernelState) -> bool {
    state.nodes.iter().any(|node| {
        node.role == Role::Holder && node.leased && node.inflight.is_none() && model.client_requests.iter().any(|&(client_key, _)| {
            state.log[..node.view_length as usize].iter().any(|record| record.key == RecordKey::Client(client_key) && record.epoch < node.epoch)
        })
    })
}

/// W-SC5
fn receipt_answered_then_a_takeover(_: &CallsModel, state: &KernelState) -> bool {
    state.ghost.receipts.iter().any(|&(_, position)| state.log.get(position as usize).is_some_and(|record| record.epoch < state.epoch))
}

/// W-LS1
fn holder_lease_ran_out_after_it_committed(_: &CallsModel, state: &KernelState) -> bool {
    state.nodes.iter().enumerate().any(|(index, node)| {
        node.role == Role::Holder && !node.leased
            && state.log.iter().any(|record| record.epoch == node.epoch && record.by as usize == index)
    })
}

/// W-E1
fn a_sender_then_lost_the_actor(_: &CallsModel, state: &KernelState) -> bool {
    state.nodes.iter().any(|node| node.is_active() && node.epoch < state.epoch && !node.called.is_empty())
        || state.ghost.handler_sends.a_sender_then_lost_b
}

/// W-E3
fn two_call_moves_in_one_log(_: &CallsModel, state: &KernelState) -> bool { call_moves_in_log(state) >= 2 }

/// W-E4
fn unknown_end_at_an_at_most_once_destination(model: &CallsModel, state: &KernelState) -> bool {
    let log_fold = state.folded_log();
    state.log.iter().any(|record| {
        matches!(record.op, RecordOp::End(call_id, _, CallResult::Unknown)
            if log_fold.call(call_id).is_some_and(|call| model.is_at_most_once(call.destination)))
    })
}

/// W-E6
fn resend_after_unknown_with_a_status_query(model: &CallsModel, state: &KernelState) -> bool {
    let log_fold = state.folded_log();
    state.log.iter().any(|record| {
        matches!(record.op, RecordOp::Begin(call_id, 2)
            if log_fold.call(call_id).is_some_and(|call| model.destination(call.destination).has_status_query)
                && state.log.iter().any(|other| other.op == RecordOp::End(call_id, 1, CallResult::Unknown)))
    })
}

/// W-X1
fn a_call_was_settled(_: &CallsModel, state: &KernelState) -> bool {
    state.log.iter().any(|record| matches!(record.op, RecordOp::Settle(_)))
}

/// W-X2
fn a_call_ended_unsettled_after_its_last_query(_: &CallsModel, state: &KernelState) -> bool {
    state.log.iter().any(|record| matches!(record.op, RecordOp::Unsettled(_)))
}

/// W-RUN-PAGES
fn a_run_made_every_call_it_may_and_returned(_: &CallsModel, state: &KernelState) -> bool {
    state.log.iter().any(|end| {
        matches!(end.op, RecordOp::RunEnd(run, ..) if state.folded_log().call(run.at_place(MOST_CALLS)).is_some())
    })
}

/// W-RUN-FAILS
fn a_run_fed_the_failure_path(_: &CallsModel, state: &KernelState) -> bool {
    state.log.iter().any(|record| matches!(record.op, RecordOp::RunEnd(_, _, SpecMove::TakeTheFailurePath)))
}

/// W-RUN-REPLAY: the function went on under a later epoch from replies an earlier epoch journaled.
fn a_run_went_on_from_replies_an_earlier_epoch_journaled(_: &CallsModel, state: &KernelState) -> bool {
    state.log.iter().enumerate().any(|(position, later)| {
        matches!(later.op, RecordOp::DoorCall(..) | RecordOp::RunEnd(..))
            && state.log[..position].iter().any(|earlier| matches!(earlier.op, RecordOp::End(..)) && earlier.epoch < later.epoch)
    })
}

/// Z-RUN-DONE-UNKNOWN
fn a_status_done_reached_the_function_as_unknown(_: &CallsModel, state: &KernelState) -> bool {
    state.folded_log().calls.iter().any(|(call_id, call)| {
        call_id.place >= 1 && call.phase == CallPhase::Answered && call.reply_to_the_function() == Some(DoorReply::Unknown)
    })
}

/// Some Holder can send an attempt it began, by G-BEGIN, whose call this test marks.
fn a_holder_can_still_send_a_call_where(model: &CallsModel, state: &KernelState, call_is_marked: impl Fn(CallId) -> bool) -> bool {
    state.nodes.iter().any(|node| {
        node.role == Role::Holder && node.began.iter().any(|&(call_id, attempt)| {
            call_is_marked(call_id) && fold(model, &state.log[..node.view_length as usize]).call(call_id).is_some_and(|call| {
                node_began_attempt_and_sees_it_started(node, &call, call_id, attempt)
            })
        })
    })
}

/// Z-LATE-SEND: R-22's run, a replaced holder's journaled attempt can be sent after the done
/// answer was journaled. The send is the next step.
fn a_replaced_holder_can_send_after_the_done_answer(model: &CallsModel, state: &KernelState) -> bool {
    a_holder_can_still_send_a_call_where(model, state, |call_id| state.log.iter().any(|record| record.op == RecordOp::Settle(call_id)))
}

/// Z-LATE-SEND-RUN: the same, for a door call, after its run's final outcome was journaled.
fn a_replaced_holder_can_send_after_its_run_returned(model: &CallsModel, state: &KernelState) -> bool {
    a_holder_can_still_send_a_call_where(model, state, |call_id| {
        state.log.iter().any(|record| matches!(record.op, RecordOp::RunEnd(run, ..) if run.is_of_the_same_move(&call_id)))
    })
}

/// Z-DONE-UNREAD: R-22's run with no fault: a holder goes ahead with the next attempt, or with
/// Unsettled, while a done answer for the attempt it follows is on the wire, not read.
fn a_holder_went_ahead_past_an_unread_done(_: &CallsModel, state: &KernelState) -> bool {
    state.nodes.iter().any(|node| {
        let Some((_, staged)) = node.inflight else { return false };
        let (call_id, attempt) = match staged.op {
            RecordOp::Begin(call_id, attempt) if attempt > 1 => (call_id, attempt - 1),
            RecordOp::Unsettled(call_id) => match state.folded_log().call(call_id) {
                Some(call) => (call_id, call.tries),
                None => return false,
            },
            _ => return false,
        };
        contains_sorted(&state.wire, &Message::StatusAns(call_id, attempt, StatusResult::Done))
    })
}

/// Z-LATE-RESTORED: a record stored after its epoch was replaced, kept in restore(b) (FENCE's second value).
fn a_late_record_was_restored(_: &CallsModel, state: &KernelState) -> bool {
    state.log.iter().enumerate().any(|(position, record)| {
        (record.epoch as usize + 1..state.ghost.granted_at.len()).any(|later| state.ghost.granted_at[later] as usize <= position)
    })
}

/// Z-LATE-DROPPED: a replaced holder's part now lands where no restore reads it (FENCE's second value).
fn a_late_part_lands_where_no_restore_reads(_: &CallsModel, state: &KernelState) -> bool {
    state.nodes.iter().any(|node| {
        node.is_active() && node.epoch < state.highest_snap_epoch
            && node.inflight.is_some_and(|(position, record)| state.log.get(position as usize) != Some(&record))
    })
}

/// W-H1a
fn one_call_went_twice(_: &CallsModel, state: &KernelState) -> bool { state.ghost.handler_sends.one_call_went_twice }

/// W-L5
fn run_with_a_fault_ends_with_every_call_ended(model: &CallsModel, state: &KernelState) -> bool {
    a_crash_or_steal_happened(state) && call_moves_in_log(state) > 0 && every_call_has_ended(model, state) && model.no_step_is_enabled(state)
}

/// W-L5b
fn run_ends_with_a_call_answered_after_a_retry(model: &CallsModel, state: &KernelState) -> bool {
    a_call_was_answered_after_a_retry(model, state) && model.no_step_is_enabled(state)
}

/// W-H1b
fn run_with_a_fault_ends_with_every_call_reached(model: &CallsModel, state: &KernelState) -> bool {
    a_crash_or_steal_happened(state)
        && call_moves_in_log(state) > 0
        && every_committed_call_reached_its_destination(state)
        && model.no_step_is_enabled(state)
}

/// Z-EPOCH4
fn epoch_reached_four(_: &CallsModel, state: &KernelState) -> bool { state.epoch >= 4 }

/// Z-FENCE
fn fence_found_a_holder_with_an_unsent_attempt(_: &CallsModel, state: &KernelState) -> bool {
    state.owner.is_none() && state.epoch > 0 && state.nodes.iter().any(|node| node.role == Role::Holder && !node.began.is_empty())
}

/// Z-MID
fn takeover_in_the_middle_of_a_call(_: &CallsModel, state: &KernelState) -> bool {
    state.log.iter().any(|end| {
        matches!(end.op, RecordOp::End(call_id, attempt, CallResult::Unknown)
            if state.log.iter().any(|begin| begin.starts_attempt(call_id, attempt) && begin.epoch < end.epoch))
    })
}

/// Z-DROP-REQ
fn a_call_request_can_be_dropped_next(model: &CallsModel, state: &KernelState) -> bool {
    state.faults.drops < model.config.max_drops && state.wire.iter().any(|message| matches!(message, Message::CallReq(..)))
}

/// Z-LOST-REPLY
fn a_reply_can_be_lost_next(model: &CallsModel, state: &KernelState) -> bool {
    state.faults.drops < model.config.max_drops && state.wire.iter().any(|message| match *message {
        Message::CallAns(..) | Message::StatusAns(..) => true,
        Message::Append(_, part_epoch, position, _) => part_epoch == state.epoch && position as usize == state.log.len(),
        _ => false,
    })
}

pub const WITNESSES: &[WitnessEntry] = &[
    WitnessEntry { id: "W-SC1", text: "two nodes Recovering or Holder at once, the older one with a part in flight at the log's end under an epoch no longer current", reached_at: older_active_node_has_a_part_the_store_refuses, for_information: false },
    WitnessEntry { id: "W-SC3", text: "a repeat of a committed key can reach a holder that took over (its Request is enabled)", reached_at: repeat_can_reach_a_holder_that_took_over, for_information: false },
    WitnessEntry { id: "W-SC5", text: "a receipt answered, then a takeover", reached_at: receipt_answered_then_a_takeover, for_information: false },
    WitnessEntry { id: "W-LS1", text: "a node whose lease ran out while it is still Holder, after it committed under that epoch", reached_at: holder_lease_ran_out_after_it_committed, for_information: false },
    WitnessEntry { id: "W-E1", text: "an attempt sent by a node that then loses the actor", reached_at: a_sender_then_lost_the_actor, for_information: false },
    WitnessEntry { id: "W-E3", text: "two Call records of one record in one log", reached_at: two_call_moves_in_one_log, for_information: false },
    WitnessEntry { id: "W-E4", text: "an unknown End at the at-most-once destination", reached_at: unknown_end_at_an_at_most_once_destination, for_information: false },
    WitnessEntry { id: "W-E5", text: "a call that ends answered after a retry", reached_at: a_call_was_answered_after_a_retry, for_information: false },
    WitnessEntry { id: "W-E6", text: "a Begin(q, 2) after End(q, 1, unknown) at a destination with a status query", reached_at: resend_after_unknown_with_a_status_query, for_information: false },
    WitnessEntry { id: "W-X1", text: "a call settled done by its status query", reached_at: a_call_was_settled, for_information: false },
    WitnessEntry { id: "W-X2", text: "a call ended by Unsettled, after its last attempt's unknown outcome was put to the status query", reached_at: a_call_ended_unsettled_after_its_last_query, for_information: false },
    WitnessEntry { id: "W-RUN-PAGES", text: "a run made its most calls and returned", reached_at: a_run_made_every_call_it_may_and_returned, for_information: false },
    WitnessEntry { id: "W-RUN-FAILS", text: "a run's result fed the failure path the spec picks", reached_at: a_run_fed_the_failure_path, for_information: false },
    WitnessEntry { id: "W-RUN-REPLAY", text: "a run went on under a later epoch from a reply an earlier epoch journaled", reached_at: a_run_went_on_from_replies_an_earlier_epoch_journaled, for_information: false },
    WitnessEntry { id: "W-H1a", text: "one call sent twice, by a repeat of its request", reached_at: one_call_went_twice, for_information: false },
    WitnessEntry { id: "W-L5", text: "a run with a crash or a steal that ends with every call ended", reached_at: run_with_a_fault_ends_with_every_call_ended, for_information: false },
    WitnessEntry { id: "W-L5b", text: "a run that ends with a call answered after a retry", reached_at: run_ends_with_a_call_answered_after_a_retry, for_information: false },
    WitnessEntry { id: "W-H1b", text: "a run with a crash or a steal that ends with every committed call reached", reached_at: run_with_a_fault_ends_with_every_call_reached, for_information: false },
    WitnessEntry { id: "Z-EPOCH4", text: "the epoch reaches 4", reached_at: epoch_reached_four, for_information: true },
    WitnessEntry { id: "Z-FENCE", text: "another actor's takeover fenced b while a Holder had an attempt it began and had not sent", reached_at: fence_found_a_holder_with_an_unsent_attempt, for_information: true },
    WitnessEntry { id: "Z-MID", text: "a takeover in the middle of a call: End(q, j, unknown) under a later epoch than its Begin(q, j)", reached_at: takeover_in_the_middle_of_a_call, for_information: true },
    WitnessEntry { id: "Z-DROP-REQ", text: "a dropped CallReq: the drop is the next step", reached_at: a_call_request_can_be_dropped_next, for_information: true },
    WitnessEntry { id: "Z-LOST-REPLY", text: "a lost reply, from the destination or the store: the loss is the next step", reached_at: a_reply_can_be_lost_next, for_information: true },
    WitnessEntry { id: "Z-LATE-SEND", text: "R-22: a replaced holder can send its journaled attempt after the done answer was journaled: the send is the next step", reached_at: a_replaced_holder_can_send_after_the_done_answer, for_information: true },
    WitnessEntry { id: "Z-LATE-SEND-RUN", text: "a replaced holder can send its journaled door call after its run's final outcome was journaled: the send is the next step", reached_at: a_replaced_holder_can_send_after_its_run_returned, for_information: true },
    WitnessEntry { id: "Z-DONE-UNREAD", text: "R-22: a holder goes ahead with the next attempt or Unsettled past a done answer on the wire that it has not read", reached_at: a_holder_went_ahead_past_an_unread_done, for_information: true },
    WitnessEntry { id: "Z-LATE-RESTORED", text: "a record stored after its epoch was replaced, kept in restore(b)", reached_at: a_late_record_was_restored, for_information: true },
    WitnessEntry { id: "Z-LATE-DROPPED", text: "a replaced holder's part lands where no restore reads it", reached_at: a_late_part_lands_where_no_restore_reads, for_information: true },
    WitnessEntry { id: "Z-RUN-DONE-UNKNOWN", text: "a status query's done reached a run's function as unknown", reached_at: a_status_done_reached_the_function_as_unknown, for_information: true },
];

// ---------------------------------------------------------------- what a run checks

pub fn witness_named(id: &str) -> &'static WitnessEntry {
    WITNESSES.iter().find(|witness| witness.id == id).expect("witness")
}

/// The properties this run checks.
pub fn checked_in_this_run(model: &CallsModel) -> Vec<&'static PropertyEntry> {
    let wanted = |properties: &'static [PropertyEntry]| properties.iter().filter(|property| (property.applies)(model));
    match model.config.check {
        CheckKind::Safety => wanted(SAFETY_PROPERTIES).collect(),
        CheckKind::Quiescence | CheckKind::Fair => wanted(LIVENESS_PROPERTIES).collect(),
        CheckKind::SafetyAndQuiescence => wanted(SAFETY_PROPERTIES).chain(wanted(LIVENESS_PROPERTIES)).collect(),
    }
}

/// The witnesses a check reports: those its properties name, and in safety checks those for information.
pub fn witnesses_reported(model: &CallsModel, properties: &[&PropertyEntry]) -> Vec<&'static WitnessEntry> {
    let safety = matches!(model.config.check, CheckKind::Safety | CheckKind::SafetyAndQuiescence);
    WITNESSES.iter().filter(|witness| {
        (witness.for_information && safety) || properties.iter().any(|property| property.witnesses.contains(&witness.id))
    }).collect()
}

/// This run's properties and witnesses, as the checker takes them.
pub fn for_the_checker(model: &CallsModel) -> Vec<Property<CallsModel>> {
    let properties = checked_in_this_run(model);
    let mut for_checker: Vec<Property<CallsModel>> =
        properties.iter().map(|property| Property::always(property.id, property.holds)).collect();
    for_checker.extend(
        witnesses_reported(model, &properties).into_iter().map(|witness| Property::sometimes(witness.id, witness.reached_at)),
    );
    for_checker
}
