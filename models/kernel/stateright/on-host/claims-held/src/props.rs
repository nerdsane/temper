//! Section 5's properties that the claim steps can break, their witnesses (section 6), and the
//! liveness goals of 5.3. A property never calls a named check of the steps: S-1 has its own
//! reading of 3.2's valid and allowed below. Properties use only fold (3.2's definition of state).
//!
//! Each property is a function named for what it says. The tables under each section give it the
//! protocol's id, which is what a printout, a log line and RESULTS.md call it.

use crate::bookkeeping::*;
use crate::model::ClaimsModel;
use crate::state::*;

/// A safety property or diagnostic: `holds` must be true of every state.
pub struct SafetyProperty {
    pub id: &'static str,
    pub holds: fn(&ClaimsModel, &KernelState) -> bool,
    pub witnesses: &'static [&'static str],
    pub applies: fn(&ClaimsModel) -> bool,
}
/// A witness: the search should reach it, or the properties that name it are vacuous.
pub struct Witness {
    pub id: &'static str,
    pub text: &'static str,
    pub reached_at: Option<fn(&ClaimsModel, &KernelState) -> bool>, // None: a step witness, set by the step (bookkeeping.rs)
    pub applies: fn(&ClaimsModel) -> bool,
}
/// A liveness goal of 5.3: `goal` eventually holds for good; `ending` says a run got somewhere.
pub struct LivenessGoal {
    pub id: &'static str,
    pub goal: fn(&ClaimsModel, &KernelState) -> bool,
    pub ending: fn(&ClaimsModel, &KernelState) -> bool,
    pub assumes: &'static str,
    pub needs_strong_fairness: bool, // assumes A-3
    pub applies: fn(&ClaimsModel) -> bool,
}

// ---------------------------------------------------------------- reading the state

fn logs_of_all_actors(state: &KernelState) -> impl Iterator<Item = (Actor, &[Record])> {
    [Actor::G, Actor::B, Actor::Registry, Actor::Control].into_iter().map(move |actor| (actor, state.log_of(actor)))
}
fn receipts(state: &KernelState) -> impl Iterator<Item = (Actor, ClientKey, ClientOp, Position)> + '_ {
    state.answers.iter().filter_map(|answer| {
        if let Answer::Receipt(actor, key, op, position) = *answer { Some((actor, key, op, position)) } else { None }
    })
}
fn is_active(node: &NodeState, actor: Actor) -> bool { node.up && node.actors[actor.index()].role != Role::Follower }
fn is_unexpired(model: &ClaimsModel, at: ClockTime, now: ClockTime) -> bool {
    model.config.window.is_none_or(|window| at as i16 + window as i16 > now as i16)
}

// ---------------------------------------------------------------- which sizes a property applies at

fn has_actor(model: &ClaimsModel, actor: Actor) -> bool { model.config.actors.contains(&actor) }
fn enforces_unique_key(model: &ClaimsModel) -> bool { model.config.unique_key == UniqueKey::KernelRegistryActor }
fn repeats_are_keyed(model: &ClaimsModel) -> bool { model.config.client_retry == ClientRetry::KeyedRepeatGetsFirstReceipt }
fn has_values(model: &ClaimsModel) -> bool { has_actor(model, Actor::Registry) && enforces_unique_key(model) }
fn has_claims(model: &ClaimsModel) -> bool { has_values(model) || has_actor(model, Actor::Control) }
fn has_grant_uses(model: &ClaimsModel) -> bool { has_actor(model, Actor::Control) }
fn has_give_ups(model: &ClaimsModel) -> bool { has_values(model) && model.config.workload.iter().any(|&(_, _, op)| op == ClientOp::Close) }
fn fences_at_the_reply(model: &ClaimsModel) -> bool { model.fences_at_the_reply() }
fn one_key_has_two_slots(model: &ClaimsModel) -> bool {
    model.config.workload.iter().any(|&(actor, key, op)| {
        model.config.workload.iter().any(|&(other_actor, other_key, other_op)| (actor, key) == (other_actor, other_key) && op != other_op)
    })
}
fn always(_: &ClaimsModel) -> bool { true }

// ---------------------------------------------------------------- 3.2's allowed and valid, read again

/// allowed(S, op, v) (3.2), read again from the protocol text for S-1 (the steps use model.rs's).
fn allowed_by_the_text(model: &ClaimsModel, folded: &FoldedLog, op: ClientOp, claim: Option<ClaimId>, ignore_claim: bool) -> bool {
    let slot = match op {
        ClientOp::Create(value) => value.map(Slot::Value),
        ClientOp::Spend(use_index) => Some(Slot::Use(use_index)),
        ClientOp::Close => None,
    };
    let names_its_slot = |claim: ClaimId| model.config.claim_id == ClaimIdForm::NoSlot || Some(claim.slot) == slot;
    let claim_part_holds = ignore_claim || claim.is_some_and(|claim| !folded.abandoned.contains(&claim) && names_its_slot(claim));
    let record_is_open = matches!(folded.record, RecordState::Open(..));
    match op {
        ClientOp::Create(value) => folded.record == RecordState::Absent && (value.is_none() || !enforces_unique_key(model) || claim_part_holds),
        ClientOp::Close => record_is_open,
        ClientOp::Spend(_) => record_is_open && claim_part_holds,
    }
}
/// valid(S, r) (3.2), read again from the protocol text for S-1.
fn valid_by_the_text(model: &ClaimsModel, folded: &FoldedLog, record: &Record) -> bool {
    let key_is_deduplicated = !matches!(record.op, RecordOp::Client(..)) || repeats_are_keyed(model);
    let key_is_in_seen = folded.seen.iter().any(|entry| entry.key == record.key && is_unexpired(model, entry.at, record.at));
    if key_is_deduplicated && key_is_in_seen { return false }
    match record.op {
        RecordOp::Client(op, claim) => allowed_by_the_text(model, folded, op, claim, false),
        RecordOp::Apply(_) => true,
        RecordOp::Outcome(give_up) => folded.give_up == Some(OwnGiveUp { id: give_up, pending: true }),
        RecordOp::Abandon(claim) => !folded.abandoned.contains(&claim) && !folded.carried.contains(&claim),
        RecordOp::Claim(claim, slot) => !folded.seen.iter().any(|entry| entry.key == RecordKey::Claim(claim)) && folded.hold[slot.index()] == Hold::Free,
        RecordOp::Bind(claim) | RecordOp::Release(claim) => folded.hold.contains(&Hold::Claimed(claim)),
        RecordOp::Snap(..) => false, // a Snap is in no list
    }
}

// ---------------------------------------------------------------- 5.1 safety core

/// SC-1(a) OneHolderPerEpoch: two active nodes of one actor never share an epoch.
fn active_nodes_of_an_actor_have_different_epochs(model: &ClaimsModel, state: &KernelState) -> bool {
    model.config.actors.iter().all(|&actor| {
        let mut epochs: Vec<Epoch> = state.nodes.iter().filter(|node| is_active(node, actor)).map(|node| node.actors[actor.index()].epoch).collect();
        let active_nodes = epochs.len();
        epochs.sort();
        epochs.dedup();
        epochs.len() == active_nodes
    })
}
/// SC-3 OneCommitPerMove: a key commits again only after its window, or as an unkeyed client send.
fn each_key_commits_once_within_its_window(model: &ClaimsModel, state: &KernelState) -> bool {
    logs_of_all_actors(state).all(|(_, log)| (0..log.len()).all(|later| (0..later).all(|earlier| {
        let is_unkeyed_send = matches!(log[later].op, RecordOp::Client(..)) && !repeats_are_keyed(model);
        let window_passed = model.config.window.is_some_and(|window| log[later].at as i16 >= log[earlier].at as i16 + window as i16);
        log[earlier].key != log[later].key || is_unkeyed_send || window_passed
    })))
}
/// SC-5(b) NoLostConfirmedMove: every receipt names an accepted record; replies are read when they
/// are sent (bookkeeping.rs).
fn every_receipt_and_reply_names_an_accepted_record(_: &ClaimsModel, state: &KernelState) -> bool {
    !state.is_broken(REPLY_NAMES_NO_ACCEPTED_RECORD)
        && receipts(state).all(|(actor, key, _, position)| {
            state.log_of(actor).get(position as usize).is_some_and(|record| record.key == RecordKey::Client(key))
        })
}

// ---------------------------------------------------------------- 5.2 other safety

/// S-1(a) CheckedAtItsPosition: every record is valid at the exact prefix it extends.
fn every_record_is_valid_at_its_position(model: &ClaimsModel, state: &KernelState) -> bool {
    logs_of_all_actors(state).all(|(actor, log)| {
        (0..log.len()).all(|position| valid_by_the_text(model, &model.fold(actor, &log[..position]), &log[position]))
    })
}
/// S-1(c) CheckedAtItsPosition: every Refused is true of the log's first L records.
fn every_refusal_is_true_at_its_position(model: &ClaimsModel, state: &KernelState) -> bool {
    state.answers.iter().all(|answer| match *answer {
        Answer::Refused(actor, key, op, log_len, now) => {
            let log = state.log_of(actor);
            log_len as usize <= log.len() && {
                let folded = model.fold(actor, &log[..log_len as usize]);
                let key_is_in_seen = folded.seen.iter().any(|entry| entry.key == RecordKey::Client(key) && is_unexpired(model, entry.at, now));
                !key_is_in_seen && !allowed_by_the_text(model, &folded, op, None, true)
            }
        }
        _ => true,
    })
}
/// S-2(a) FirstReceipt: a receipt's position holds the move it answers.
fn every_receipt_names_its_own_move(_: &ClaimsModel, state: &KernelState) -> bool {
    receipts(state).all(|(actor, _, op, position)| {
        state.log_of(actor).get(position as usize).is_some_and(|record| record.fingerprint() == Some(op))
    })
}
/// S-2(b) FirstReceipt: a `different` conflict is true: the log holds the key with another fingerprint.
fn every_different_conflict_is_true(_: &ClaimsModel, state: &KernelState) -> bool {
    state.answers.iter().all(|answer| match *answer {
        Answer::Conflict(actor, key, op, ConflictReason::Different) => {
            state.log_of(actor).iter().any(|record| record.key == RecordKey::Client(key) && record.fingerprint() != Some(op))
        }
        _ => true,
    })
}
/// S-2(c) FirstReceipt: receipts of one key name one position, or positions a window apart.
fn receipts_of_a_key_name_one_position_per_window(model: &ClaimsModel, state: &KernelState) -> bool {
    receipts(state).all(|(actor, key, _, first)| receipts(state).all(|(other_actor, other_key, _, second)| {
        let log = state.log_of(actor);
        actor != other_actor || key != other_key || first >= second
            || model.config.window.is_some_and(|window| {
                log.get(second as usize).zip(log.get(first as usize)).is_some_and(|(later, earlier)| later.at as i16 >= earlier.at as i16 + window as i16)
            })
    }))
}
/// S-2(d) FirstReceipt: a `taken` answer names an actor the log holds the slot for, and the claiming
/// actor only if the log bound the slot to it. Read when the answer is sent (bookkeeping.rs).
fn every_taken_answer_names_who_the_log_holds_the_slot_for(_: &ClaimsModel, state: &KernelState) -> bool {
    !state.is_broken(TAKEN_ANSWER_BREAKS_S2D)
}
/// S-2(e) FirstReceipt: an `exists` conflict is true: the record is not absent.
fn every_exists_conflict_is_true(model: &ClaimsModel, state: &KernelState) -> bool {
    state.answers.iter().all(|answer| match *answer {
        Answer::Conflict(actor, _, _, ConflictReason::Exists) => model.fold(actor, state.log_of(actor)).record != RecordState::Absent,
        _ => true,
    })
}
/// S-2(f) FirstReceipt: a `held by` conflict is answered only while a's log holds no record with key k,
/// unexpired at the answering node's clock.
fn no_held_by_answer_to_a_key_in_the_log(_: &ClaimsModel, state: &KernelState) -> bool {
    !state.is_broken(HELD_BY_ANSWER_TO_A_KEY_IN_THE_LOG)
}
/// S-2(g), proposed, not in section 5: a `held by a2` conflict for another actor a2 was true during the
/// attempt it answers: the holder actor's log held a claim or binding for a2 on that slot at some moment
/// since that attempt's own request. Read at GotClaim (bookkeeping.rs); S-2(d) reads the answer when sent.
fn every_held_by_another_answer_was_true_during_its_attempt(_: &ClaimsModel, state: &KernelState) -> bool {
    !state.is_broken(HELD_BY_ANOTHER_NOT_TRUE_OF_ITS_ATTEMPT)
}
/// S-4 RecoveredBeforeServe: a current holder's view covers every record of an earlier epoch.
fn current_holders_view_covers_earlier_epochs(model: &ClaimsModel, state: &KernelState) -> bool {
    model.config.actors.iter().all(|&actor| state.nodes.iter().all(|node| {
        let node_actor = node.actors[actor.index()];
        let is_current_holder = node.up && node_actor.role == Role::Holder && node_actor.epoch == state.store_of(actor).epoch;
        !is_current_holder
            || state.log_of(actor).iter().enumerate().all(|(position, record)| record.epoch >= node_actor.epoch || position < node_actor.view_len as usize)
    }))
}
/// LS-1 DecidedUnderLease: every record was staged under a lease.
fn every_record_was_decided_under_a_lease(_: &ClaimsModel, state: &KernelState) -> bool {
    logs_of_all_actors(state).all(|(_, log)| log.iter().all(|record| record.under_lease))
}
fn decisions_of(state: &KernelState, give_up: GiveUpId) -> usize {
    state.log_of(Actor::Registry).iter().filter(|record| record.op == RecordOp::Apply(give_up)).count()
}
/// M-1 MessageOnce: reg decides each GiveUp once.
fn each_message_is_decided_at_most_once(_: &ClaimsModel, state: &KernelState) -> bool {
    state.log_of(Actor::Registry).iter().all(|record| {
        if let RecordOp::Apply(give_up) = record.op { decisions_of(state, give_up) <= 1 } else { true }
    })
}
/// M-3 OutcomeTrue: an outcome is journaled once, and its message was decided.
fn each_outcome_is_true_and_journaled_once(_: &ClaimsModel, state: &KernelState) -> bool {
    [Actor::G, Actor::B].iter().all(|&actor| state.log_of(actor).iter().all(|record| match record.op {
        RecordOp::Outcome(give_up) => {
            let journaled = state.log_of(actor).iter().filter(|other| other.op == RecordOp::Outcome(give_up)).count();
            decisions_of(state, give_up) == 1 && journaled == 1
        }
        _ => true,
    }))
}
/// The sender's log holds the Close of a record that gave up its value, under this message's key.
fn close_gave_up_the_value(model: &ClaimsModel, state: &KernelState, give_up: GiveUpId) -> bool {
    let log = state.log_of(give_up.from);
    log.iter().enumerate().any(|(position, record)| {
        record.key == RecordKey::Client(give_up.key) && record.op == RecordOp::Client(ClientOp::Close, None)
            && matches!(model.fold(give_up.from, &log[..position]).record, RecordState::Open(Some(_), _))
    })
}
/// M-4 MessageAfterConfirm: a GiveUp sent or decided comes from a committed Close.
fn each_message_comes_from_a_committed_close(model: &ClaimsModel, state: &KernelState) -> bool {
    state.wire.iter().all(|message| {
        if let Message::GiveUp(give_up) = *message { close_gave_up_the_value(model, state, give_up) } else { true }
    }) && state.log_of(Actor::Registry).iter().all(|record| {
        if let RecordOp::Apply(give_up) = record.op { close_gave_up_the_value(model, state, give_up) } else { true }
    })
}
/// U-1 OneRecordPerValue: at most one open record gives each value, and reg's hold names its claim.
fn at_most_one_record_holds_each_value(model: &ClaimsModel, state: &KernelState) -> bool {
    let hold = model.fold(Actor::Registry, state.log_of(Actor::Registry)).hold;
    let open_with_value: Vec<(Actor, u8, Option<ClaimId>)> = [Actor::G, Actor::B].iter()
        .filter_map(|&actor| {
            if let RecordState::Open(Some(value), claim) = model.fold(actor, state.log_of(actor)).record { Some((actor, value, claim)) } else { None }
        })
        .collect();
    let no_value_twice = open_with_value.len() < 2 || open_with_value[0].1 != open_with_value[1].1;
    no_value_twice && open_with_value.iter().all(|&(actor, value, claim)| claim.is_some() && hold[value as usize].claim() == claim && claim.unwrap().actor == actor)
}
/// U-2 OneSpendPerUse: each use of the grant is spent at most once.
fn each_use_is_spent_at_most_once(_: &ClaimsModel, state: &KernelState) -> bool {
    (0..2u8).all(|use_index| {
        let spends = logs_of_all_actors(state).map(|(_, log)| {
            log.iter().filter(|record| matches!(record.op, RecordOp::Client(ClientOp::Spend(spent), _) if spent == use_index)).count()
        });
        spends.sum::<usize>() <= 1
    })
}
/// U-3 ClaimBeforeCommit: a carried claim was in its holder's log, and not yet abandoned where it landed.
fn each_carried_claim_was_granted_and_not_abandoned(_: &ClaimsModel, state: &KernelState) -> bool {
    !state.is_broken(CARRIED_CLAIM_NOT_IN_HOLDER_LOG)
        && logs_of_all_actors(state).all(|(_, log)| log.iter().enumerate().all(|(position, record)| match record.carried_claim() {
            Some((claim, _)) => !log[..position].iter().any(|earlier| earlier.op == RecordOp::Abandon(claim)),
            None => true,
        }))
}
/// U-4 ReleaseOnlyRuledOut: a claim is released only after its actor abandoned it and no record carries it.
fn each_released_claim_was_abandoned_and_never_carried(_: &ClaimsModel, state: &KernelState) -> bool {
    logs_of_all_actors(state).all(|(_, log)| log.iter().all(|record| match record.op {
        RecordOp::Release(claim) => {
            let claimer_log = state.log_of(claim.actor);
            claimer_log.iter().any(|other| other.op == RecordOp::Abandon(claim))
                && !claimer_log.iter().any(|other| other.carried_claim().is_some_and(|(carried, _)| carried == claim))
        }
        _ => true,
    }))
}
/// claims-held's U-5 BindOnlyCarried (plant round 2's CL-1; proposed, not in section 5), the converse of U-4: a
/// claim is bound only once a record of its claiming actor carries it. S-COMMIT-04: "a claim is released once its
/// move can no longer commit, which the claiming actor decides in its own log, answering bound if a record carries
/// the claim or else committing an abandon record". So a Bind with no carrying record holds a value for good for
/// a move that never committed. Read off the logs as they are (restore(a) of each actor), not a ghost.
fn each_bound_claim_is_carried(_: &ClaimsModel, state: &KernelState) -> bool {
    logs_of_all_actors(state).all(|(_, log)| log.iter().all(|record| match record.op {
        RecordOp::Bind(claim) => state.log_of(claim.actor).iter().any(|other| other.carried_claim().is_some_and(|(carried, _)| carried == claim)),
        _ => true,
    }))
}
/// claims-held's S-2(h) (plant round 2's CL-4; proposed, not in section 5): a Conflict(exists) is never the
/// answer to a repeat of a move a's log holds. Read when answered (bookkeeping.rs, note_exists_answer).
fn no_exists_answer_to_a_key_in_the_log(_: &ClaimsModel, state: &KernelState) -> bool {
    !state.is_broken(EXISTS_ANSWER_TO_A_KEY_IN_THE_LOG)
}
/// W-U5: some claim is bound.
fn some_claim_is_bound(_: &ClaimsModel, state: &KernelState) -> bool {
    logs_of_all_actors(state).any(|(_, log)| log.iter().any(|record| matches!(record.op, RecordOp::Bind(_))))
}
/// SC-5 as FENCE's row replaces it: every record whose Recheck passed, which is every record anything
/// was answered or sent for, is in every later restore.
fn every_rechecked_record_is_in_every_later_restore(_: &ClaimsModel, state: &KernelState) -> bool {
    state.rechecked.iter().all(|&(actor, key)| state.log_of(actor).iter().any(|record| record.key == key))
}
/// NEW_OWNER_SNAPSHOT's check (2.2): every epoch's first record is its Snap.
fn each_epoch_starts_with_its_snap(model: &ClaimsModel, state: &KernelState) -> bool {
    model.config.actors.iter().all(|&actor| {
        state.store_of(actor).areas.iter().all(|area| area.records.first().is_some_and(|record| matches!(record.op, RecordOp::Snap(..))))
    })
}
/// CLIENT_RETRY's second value: each send id commits at most once.
fn each_send_is_applied_at_most_once(_: &ClaimsModel, state: &KernelState) -> bool {
    logs_of_all_actors(state).all(|(_, log)| (0..log.len()).all(|later| (0..later).all(|earlier| {
        !(matches!(log[earlier].op, RecordOp::Client(..)) && log[earlier].key == log[later].key)
    })))
}

pub const PROPERTIES: &[SafetyProperty] = &[
    SafetyProperty { id: "SC-1a OneHolderPerEpoch", holds: active_nodes_of_an_actor_have_different_epochs, witnesses: &["W-SC1"], applies: always },
    SafetyProperty { id: "SC-3 OneCommitPerMove", holds: each_key_commits_once_within_its_window, witnesses: &["W-SC3"], applies: always },
    SafetyProperty { id: "SC-5b NoLostConfirmedMove", holds: every_receipt_and_reply_names_an_accepted_record, witnesses: &["W-SC5"], applies: always },
    SafetyProperty { id: "S-1a CheckedAtItsPosition", holds: every_record_is_valid_at_its_position, witnesses: &[], applies: always },
    SafetyProperty { id: "S-1c CheckedAtItsPosition", holds: every_refusal_is_true_at_its_position, witnesses: &["W-S1c"], applies: always },
    SafetyProperty { id: "S-2a FirstReceipt", holds: every_receipt_names_its_own_move, witnesses: &["W-SC3"], applies: repeats_are_keyed },
    SafetyProperty { id: "S-2b FirstReceipt", holds: every_different_conflict_is_true, witnesses: &["W-SC3"], applies: repeats_are_keyed },
    SafetyProperty { id: "S-2c FirstReceipt", holds: receipts_of_a_key_name_one_position_per_window, witnesses: &["W-SC3"], applies: repeats_are_keyed },
    SafetyProperty { id: "S-2d FirstReceipt", holds: every_taken_answer_names_who_the_log_holds_the_slot_for, witnesses: &["W-S2d", "W-S2d-SELF"], applies: has_claims },
    SafetyProperty { id: "S-2e FirstReceipt", holds: every_exists_conflict_is_true, witnesses: &["W-S2e"], applies: always },
    SafetyProperty { id: "S-2f FirstReceipt", holds: no_held_by_answer_to_a_key_in_the_log, witnesses: &["W-S2f"], applies: has_claims },
    SafetyProperty { id: "S-2g FirstReceipt (proposed, not in section 5)", holds: every_held_by_another_answer_was_true_during_its_attempt, witnesses: &["W-S2g"], applies: has_claims },
    SafetyProperty { id: "S-4 RecoveredBeforeServe", holds: current_holders_view_covers_earlier_epochs, witnesses: &["W-SC1"], applies: always },
    SafetyProperty { id: "LS-1 DecidedUnderLease", holds: every_record_was_decided_under_a_lease, witnesses: &["W-LS1"], applies: always },
    SafetyProperty { id: "M-1 MessageOnce", holds: each_message_is_decided_at_most_once, witnesses: &["W-M1"], applies: has_give_ups },
    SafetyProperty { id: "M-3 OutcomeTrue", holds: each_outcome_is_true_and_journaled_once, witnesses: &["W-M3"], applies: has_give_ups },
    SafetyProperty { id: "M-4 MessageAfterConfirm", holds: each_message_comes_from_a_committed_close, witnesses: &[], applies: has_give_ups },
    SafetyProperty { id: "U-1 OneRecordPerValue", holds: at_most_one_record_holds_each_value, witnesses: &["W-U1"], applies: has_values },
    SafetyProperty { id: "U-2 OneSpendPerUse", holds: each_use_is_spent_at_most_once, witnesses: &["W-U2"], applies: has_grant_uses },
    SafetyProperty { id: "U-3 ClaimBeforeCommit", holds: each_carried_claim_was_granted_and_not_abandoned, witnesses: &["W-U1"], applies: has_claims },
    SafetyProperty { id: "U-4 ReleaseOnlyRuledOut", holds: each_released_claim_was_abandoned_and_never_carried, witnesses: &["W-U1"], applies: has_claims },
    SafetyProperty { id: "U-5 BindOnlyCarried (claims-held, proposed)", holds: each_bound_claim_is_carried, witnesses: &["W-U5"], applies: has_claims },
    SafetyProperty { id: "S-2h FirstReceipt (claims-held, proposed)", holds: no_exists_answer_to_a_key_in_the_log, witnesses: &["W-S2e"], applies: repeats_are_keyed },
    SafetyProperty { id: "SC-5r every answered record is in every later restore (FENCE's row)", holds: every_rechecked_record_is_in_every_later_restore, witnesses: &["W-LATE"], applies: fences_at_the_reply },
    SafetyProperty { id: "NOS-1 every epoch's first record is its Snap (NEW_OWNER_SNAPSHOT's row)", holds: each_epoch_starts_with_its_snap, witnesses: &[], applies: fences_at_the_reply },
    SafetyProperty { id: "SEND each send applied at most once (CLIENT_RETRY's second value)", holds: each_send_is_applied_at_most_once, witnesses: &[], applies: |model| !repeats_are_keyed(model) },
];

// ---------------------------------------------------------------- diagnostics, not section 5 properties

/// D-U1: U-1's first half. U-1 is not claimed under UNIQUE_KEY = NotEnforced (2.2); this shows it failing.
fn at_most_one_open_record_gives_the_value(model: &ClaimsModel, state: &KernelState) -> bool {
    [Actor::G, Actor::B].iter().filter(|&&actor| matches!(model.fold(actor, state.log_of(actor)).record, RecordState::Open(Some(_), _))).count() <= 1
}

/// D-S3: S-3 ViewsAreConfirmed as 5.1 reads it under FENCE's second value: every holder's view is a
/// prefix of restore(a). A replaced holder's load can break it (RESULTS.md, finding 10), which is why
/// every answer from a view passes the recheck.
fn every_holders_view_is_a_prefix_of_the_restore(model: &ClaimsModel, state: &KernelState) -> bool {
    model.config.actors.iter().all(|&actor| state.nodes.iter().all(|node| {
        let (node_actor, in_store) = (node.actors[actor.index()], state.store_of(actor));
        let view = in_store.list_of(node_actor.view_area, node_actor.view_len);
        !(node.up && node_actor.role == Role::Holder) || in_store.log.get(..view.len()) == Some(&view[..])
    }))
}

pub const DIAGNOSTICS: &[SafetyProperty] = &[
    SafetyProperty { id: "D-S3 S-3 over restore(a): a holder's view is a prefix of the restore", holds: every_holders_view_is_a_prefix_of_the_restore, witnesses: &[], applies: fences_at_the_reply },
    SafetyProperty { id: "D-U1 U-1's first half (not claimed under NotEnforced)", holds: at_most_one_open_record_gives_the_value, witnesses: &[], applies: |model| has_actor(model, Actor::Registry) && !enforces_unique_key(model) },
];

// ---------------------------------------------------------------- witnesses (section 6)

/// W-SC1: the older one's part is staged at a passed epoch, so its append is refused (or dead).
fn older_of_two_active_nodes_has_a_part_in_flight(_: &ClaimsModel, state: &KernelState) -> bool {
    [Actor::G, Actor::B, Actor::Registry, Actor::Control].iter().any(|&actor| {
        let store_epoch = state.store_of(actor).epoch;
        state.nodes.iter().filter(|node| is_active(node, actor)).count() >= 2
            && state.nodes.iter().any(|node| {
                let node_actor = node.actors[actor.index()];
                is_active(node, actor) && node_actor.epoch < store_epoch && node_actor.inflight.is_some()
            })
    })
}
/// W-SC5: a receipt answered, then a takeover.
fn receipt_answered_then_a_takeover(_: &ClaimsModel, state: &KernelState) -> bool {
    receipts(state).any(|(actor, _, _, position)| {
        state.log_of(actor).get(position as usize).is_some_and(|record| state.store_of(actor).epoch > record.epoch)
    })
}
/// W-S1c: a Refused answer.
fn some_answer_is_refused(_: &ClaimsModel, state: &KernelState) -> bool {
    state.answers.iter().any(|answer| matches!(answer, Answer::Refused(..)))
}
/// W-S2e: a Conflict(exists).
fn some_answer_is_an_exists_conflict(_: &ClaimsModel, state: &KernelState) -> bool {
    state.answers.iter().any(|answer| matches!(answer, Answer::Conflict(_, _, _, ConflictReason::Exists)))
}
/// W-M3: an Outcome journaled after a lost reply of its message.
fn outcome_journaled_after_a_lost_reply(_: &ClaimsModel, state: &KernelState) -> bool {
    state.give_up_reply_lost && logs_of_all_actors(state).any(|(_, log)| log.iter().any(|record| matches!(record.op, RecordOp::Outcome(_))))
}
/// W-U1: a claim released after an Abandon, and then granted to another actor.
fn claim_released_then_granted_to_another_actor(_: &ClaimsModel, state: &KernelState) -> bool {
    logs_of_all_actors(state).any(|(_, log)| log.iter().enumerate().any(|(position, record)| match record.op {
        RecordOp::Release(released) => log[position..].iter().any(|later| matches!(later.op, RecordOp::Claim(claim, _) if claim.actor != released.actor)),
        _ => false,
    }))
}
/// W-U2: two Spend requests on two actors for one use.
fn two_actors_request_one_use(_: &ClaimsModel, state: &KernelState) -> bool {
    state.wire.iter().any(|message| matches!(*message, Message::ClaimRequest(first, Slot::Use(use_index), _) if state.wire.iter().any(|other| {
        matches!(*other, Message::ClaimRequest(second, Slot::Use(other_use), _) if other_use == use_index && second.actor != first.actor)
    })))
}
/// W-EPOCH4: an actor's epoch reaches 4.
fn some_epoch_reaches_four(_: &ClaimsModel, state: &KernelState) -> bool { state.store.iter().any(|in_store| in_store.epoch >= 4) }
/// W-MAXLOG: some actor's log reaches MAX_LOG (the bound binds).
fn some_log_reaches_max_log(model: &ClaimsModel, state: &KernelState) -> bool {
    state.store.iter().any(|in_store| in_store.log.len() >= model.config.max_log as usize)
}

pub const WITNESSES: &[Witness] = &[
    Witness { id: "W-SC1", text: "two nodes Recovering or Holder for one actor at once, the older one's append on the wire to be refused", reached_at: Some(older_of_two_active_nodes_has_a_part_in_flight), applies: always },
    Witness { id: "W-SC3", text: "a repeat of a committed key reaches a holder that took over", reached_at: None, applies: repeats_are_keyed },
    Witness { id: "W-SC5", text: "a receipt answered, then a takeover", reached_at: Some(receipt_answered_then_a_takeover), applies: always },
    Witness { id: "W-S1c", text: "a Refused answer", reached_at: Some(some_answer_is_refused), applies: always },
    Witness { id: "W-S2d", text: "a ClaimAns(_, taken(_, _)) sent", reached_at: None, applies: has_claims },
    Witness { id: "W-S2d-SELF", text: "a taken(a) to the actor a whose own record bound the slot", reached_at: None, applies: has_claims },
    Witness { id: "W-S2f", text: "GotClaim's taken branch reached for a key already in a's log (needs a crash and a steal)", reached_at: None, applies: has_claims },
    Witness { id: "W-S2g", text: "a Conflict(held by a2) answered for another actor a2", reached_at: None, applies: has_claims },
    Witness { id: "W-R21", text: "a later attempt asks while an earlier attempt's taken answer is on the wire", reached_at: None, applies: has_claims },
    Witness { id: "W-S2e", text: "a Conflict(_, _, _, exists _)", reached_at: Some(some_answer_is_an_exists_conflict), applies: always },
    Witness { id: "W-LS1", text: "a node whose lease ran out while it is still Holder", reached_at: None, applies: always },
    Witness { id: "W-M1", text: "a second copy of m received after m was decided", reached_at: None, applies: has_give_ups },
    Witness { id: "W-M3", text: "an Outcome journaled after a lost reply of its message (the half with Bounced cannot arise: GiveUp is never refused)", reached_at: Some(outcome_journaled_after_a_lost_reply), applies: has_give_ups },
    Witness { id: "W-U5", text: "a claim bound (U-5 reads past it)", reached_at: Some(some_claim_is_bound), applies: has_claims },
    Witness { id: "W-U1", text: "a claim released after an Abandon and then granted to another actor", reached_at: Some(claim_released_then_granted_to_another_actor), applies: has_claims },
    Witness { id: "W-U2", text: "two Spend requests on two actors for one use", reached_at: Some(two_actors_request_one_use), applies: has_grant_uses },
    Witness { id: "W-U2-SLOT", text: "size: one key retried with another slot at the same epoch and position", reached_at: None, applies: one_key_has_two_slots },
    Witness { id: "W-LATE", text: "a replaced holder's part lands after its epoch moved", reached_at: None, applies: fences_at_the_reply },
    Witness { id: "W-RESTORED", text: "a new owner's restore holds a record no one was told of", reached_at: None, applies: fences_at_the_reply },
    Witness { id: "W-DROPPED", text: "a later Snap drops a stored record no one was told of", reached_at: None, applies: fences_at_the_reply },
    Witness { id: "W-LOAD-UNCHECKED", text: "a replaced holder's load holds a record whose Recheck never passed", reached_at: None, applies: fences_at_the_reply },
    Witness { id: "W-EPOCH4", text: "size: an actor's epoch reaches 4", reached_at: Some(some_epoch_reaches_four), applies: always },
    Witness { id: "W-REGTAKE", text: "size: a takeover of reg while a claim is pending there", reached_at: None, applies: has_values },
    Witness { id: "W-RELOAD", text: "size: a holder whose epoch has passed loads a view holding a later epoch's record", reached_at: None, applies: |model| model.config.bounded_step_limits[RELOADS] > 0 },
    Witness { id: "W-F4", text: "size: Adopt clears the slot of a part already sent (F4)", reached_at: None, applies: |model| model.config.bounded_step_limits[ADOPTS] > 0 && model.config.adopt == AdoptRule::AsWritten },
    Witness { id: "W-MAXLOG", text: "bound: some actor's log reaches MAX_LOG (the bound binds)", reached_at: Some(some_log_reaches_max_log), applies: always },
    Witness { id: "W-FB", text: "diagnostic: GotClaim's fallback is taken", reached_at: None, applies: has_claims },
    Witness { id: "W-FB-RECEIPT", text: "diagnostic: GotClaim's fallback gives a repeat receipt", reached_at: None, applies: has_claims },
    Witness { id: "W-FB-NONE", text: "diagnostic: GotClaim's fallback where Request would claim again (no answer)", reached_at: None, applies: has_claims },
];

// ---------------------------------------------------------------- 5.3 liveness goals

/// Some up node is Holder of the actor at its current epoch; under TAKEOVER = WhenNextNeeded, or no
/// work waits for the actor.
fn actor_is_served(model: &ClaimsModel, state: &KernelState, actor: Actor) -> bool {
    state.nodes.iter().any(|node| {
        let node_actor = node.actors[actor.index()];
        node.up && node_actor.role == Role::Holder && node_actor.epoch == state.store_of(actor).epoch
    }) || (model.config.takeover == Takeover::WhenNextNeeded && !actor_is_needed(model, state, actor))
}
/// TAKEOVER = WhenNextNeeded: a request for the actor is retried, or a GiveUp, ClaimRequest or Check to it is in the wire.
pub fn actor_is_needed(model: &ClaimsModel, state: &KernelState, actor: Actor) -> bool {
    model.config.workload.iter().enumerate().any(|(item, &(requested, _, _))| requested == actor && state.is_still_retried(item))
        || state.wire.iter().any(|message| match *message {
            Message::GiveUp(_) => actor == Actor::Registry,
            Message::ClaimRequest(_, slot, _) => slot.holder_actor() == actor,
            Message::Check(claim) => claim.actor == actor,
            _ => false,
        })
}
/// L-1 FailoverServes: every actor is served.
fn every_actor_is_served(model: &ClaimsModel, state: &KernelState) -> bool {
    model.config.actors.iter().all(|&actor| actor_is_served(model, state, actor))
}
/// L-2 RetryAnswered: no request is still retried.
fn no_request_is_still_retried(_: &ClaimsModel, state: &KernelState) -> bool { state.still_retried == 0 }
/// L-4 MessageEnds: every GiveUp has its outcome.
fn every_message_has_its_outcome(model: &ClaimsModel, state: &KernelState) -> bool {
    [Actor::G, Actor::B].iter().all(|&actor| !model.fold(actor, state.log_of(actor)).give_up.is_some_and(|own| own.pending))
}
/// L-6 ClaimSettles: no slot stays claimed.
fn every_claim_is_settled(model: &ClaimsModel, state: &KernelState) -> bool {
    model.slots().iter().all(|slot| {
        let holder_actor = slot.holder_actor();
        !matches!(model.fold(holder_actor, state.log_of(holder_actor)).hold[slot.index()], Hold::Claimed(_))
    })
}
/// L-8 FreeValueCommits: a create that gives u ends in a Receipt, unless its premise broke: it was
/// answered Conflict(exists), or Conflict(held by a2) for another actor a2 whose claim on u was in
/// reg's log during that round of retries (bookkeeping.rs). Under ROUNDS 2 each round is judged on its
/// own: the excuse is cleared when the client sends again, and a state where only that send is
/// enabled ends a run (search.rs, `run_ends_at`).
fn every_free_value_create_has_a_receipt(model: &ClaimsModel, state: &KernelState) -> bool {
    model.config.workload.iter().enumerate().all(|(item, &(actor, key, op))| {
        !matches!(op, ClientOp::Create(Some(_))) || state.is_excused(item)
            || receipts(state).any(|(answered_actor, answered_key, answered_op, _)| answered_actor == actor && answered_key == key && answered_op == op)
    })
}
/// L-9 GivenUpValueFreed: a value a closed record gave up is eventually free of that record's claim.
fn given_up_value_is_free_of_its_record(model: &ClaimsModel, state: &KernelState) -> bool {
    let hold = model.fold(Actor::Registry, state.log_of(Actor::Registry)).hold[0];
    [Actor::G, Actor::B].iter().all(|&actor| {
        model.fold(actor, state.log_of(actor)).give_up.is_none() || hold.claim().is_none_or(|claim| claim.actor != actor)
    })
}
/// Q: nothing is in flight and no claim is pending.
fn nothing_is_in_flight_or_pending(_: &ClaimsModel, state: &KernelState) -> bool {
    state.nodes.iter().all(|node| node.actors.iter().all(|node_actor| node_actor.inflight.is_none() && node_actor.pending_claim.is_none()))
}

// What a goal's witness adds: the run got as far as the goal is about.
fn some_answer_was_given(_: &ClaimsModel, state: &KernelState) -> bool { !state.answers.0.is_empty() }
fn some_outcome_was_journaled(_: &ClaimsModel, state: &KernelState) -> bool {
    logs_of_all_actors(state).any(|(_, log)| log.iter().any(|record| matches!(record.op, RecordOp::Outcome(_))))
}
fn some_claim_was_bound_or_released(_: &ClaimsModel, state: &KernelState) -> bool {
    logs_of_all_actors(state).any(|(_, log)| log.iter().any(|record| matches!(record.op, RecordOp::Bind(_) | RecordOp::Release(_))))
}
fn some_value_create_has_a_receipt(model: &ClaimsModel, state: &KernelState) -> bool {
    let gives_a_value = |op: ClientOp| matches!(op, ClientOp::Create(Some(_)));
    receipts(state).any(|(_, _, op, _)| gives_a_value(op)) && model.config.workload.iter().any(|&(_, _, op)| gives_a_value(op))
}
fn some_give_up_was_applied(_: &ClaimsModel, state: &KernelState) -> bool {
    state.log_of(Actor::Registry).iter().any(|record| matches!(record.op, RecordOp::Apply(_)))
}

pub const GOALS: &[LivenessGoal] = &[
    LivenessGoal { id: "L-1 FailoverServes", goal: every_actor_is_served, ending: every_actor_is_served, assumes: "A-1, A-2", needs_strong_fairness: false, applies: always },
    LivenessGoal { id: "L-2 RetryAnswered", goal: no_request_is_still_retried, ending: some_answer_was_given, assumes: "A-1, A-2, A-3", needs_strong_fairness: true, applies: always },
    LivenessGoal { id: "L-4 MessageEnds", goal: every_message_has_its_outcome, ending: some_outcome_was_journaled, assumes: "A-1, A-2, A-3", needs_strong_fairness: true, applies: has_give_ups },
    LivenessGoal { id: "L-6 ClaimSettles", goal: every_claim_is_settled, ending: some_claim_was_bound_or_released, assumes: "A-1, A-2, A-3", needs_strong_fairness: true, applies: has_claims },
    LivenessGoal { id: "L-8 FreeValueCommits", goal: every_free_value_create_has_a_receipt, ending: some_value_create_has_a_receipt, assumes: "A-1, A-2, A-3", needs_strong_fairness: true, applies: has_values },
    LivenessGoal { id: "L-9 GivenUpValueFreed", goal: given_up_value_is_free_of_its_record, ending: some_give_up_was_applied, assumes: "A-1, A-2, A-3", needs_strong_fairness: true, applies: has_give_ups },
    LivenessGoal { id: "Q quiescent: nothing in flight, no pend", goal: nothing_is_in_flight_or_pending, ending: nothing_is_in_flight_or_pending, assumes: "quiescence only", needs_strong_fairness: false, applies: |model| model.config.check == CheckKind::Quiescence },
];
/// Each goal's witness, in the order of GOALS.
pub const GOAL_WITNESS_IDS: [&str; 7] = ["W-L1", "W-L2", "W-L4", "W-L6", "W-L8", "W-L9", "W-Q"];
/// GOALS' index of Q, which the fair-cycle search does not run.
pub const QUIESCENCE_GOAL: usize = 6;
pub fn run_had_a_crash_or_steal(state: &KernelState) -> bool {
    state.bounded_steps_taken[CRASHES] + state.bounded_steps_taken[STEALS] > 0
}
