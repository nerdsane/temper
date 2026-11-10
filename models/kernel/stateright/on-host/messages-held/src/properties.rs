//! The properties of protocol section 5 that the steps of 4.3 can break, and their witnesses
//! (section 6). No property calls a step or a named check, so a plant changes the protocol and
//! never the property that catches it.
//!
//! Every property and witness keeps its protocol id in its table entry: runs print that id,
//! and README.md, RESULTS.md and the protocol use it.

use crate::config::*;
use crate::records::*;
use crate::search::*;
use crate::state::*;

// ------------------------------------------------------------ what the properties read

struct Decision<'a> {
    position: usize,
    applied: bool,
    record: &'a Record,
}

/// Every decision (Apply or Reject) of a message in its receiver's log.
fn decisions_of<'a>(model: &'a MessagesModel, state: &'a KernelState, id: MessageId) -> impl Iterator<Item = Decision<'a>> + 'a {
    state.log_of(model.config.receiver_of(id)).iter().enumerate().filter_map(move |(position, record)| match record.operation {
        Operation::Apply(message) if message.id == id => Some(Decision { position, applied: true, record }),
        Operation::Reject(message) if message.id == id => Some(Decision { position, applied: false, record }),
        _ => None,
    })
}

fn is_decided(model: &MessagesModel, state: &KernelState, id: MessageId) -> bool {
    decisions_of(model, state, id).next().is_some()
}

/// The id of every decision in any log.
fn decided_ids<'a>(model: &'a MessagesModel, state: &'a KernelState) -> impl Iterator<Item = MessageId> + 'a {
    model.actors.iter().flat_map(|&actor| state.log_of(actor).iter()).filter_map(|record| match record.operation {
        Operation::Apply(message) | Operation::Reject(message) => Some(message.id),
        _ => None,
    })
}

/// Every Outcome record in the sender's log.
fn journaled_outcomes(state: &KernelState) -> impl Iterator<Item = (MessageId, MessageOutcome)> + '_ {
    state.log_of(SENDER).iter().filter_map(|record| match record.operation {
        Operation::Outcome(id, outcome) => Some((id, outcome)),
        _ => None,
    })
}

/// Every client record in the sender's log, as the message a Send stores, with its position.
fn client_commits(state: &KernelState) -> impl Iterator<Item = (usize, Message)> + '_ {
    state.log_of(SENDER).iter().enumerate().filter_map(|(position, record)| match record.operation {
        Operation::Client(key) => Some((position, record.stored_message(key, position as Position))),
        _ => None,
    })
}

fn comes_from_a_commit(state: &KernelState, message: &Message) -> bool {
    client_commits(state).any(|(_, committed)| committed == *message)
}

fn reply_names_a_true_decision(model: &MessagesModel, state: &KernelState, message: &Message, outcome: MessageOutcome) -> bool {
    let applied = outcome == MessageOutcome::Applied;
    let no_reject_record = || state.log_of(model.config.receiver_of(message.id)).iter().all(|record| record.operation != Operation::Reject(*message));
    if !applied && !model.config.choices.msg_refusal.is_v2() && no_reject_record() {
        return true; // AppliedIdsOnly: a refusal by the rule names no record
    }
    if model.config.kernel_redelivers() {
        decisions_of(model, state, message.id).next().is_some_and(|decision| decision.applied == applied)
    } else {
        decisions_of(model, state, message.id).any(|decision| decision.applied == applied)
    }
}

/// The wire parts of S-2m and M-4 on a step's result, before R11 drops anything.
pub fn wire_violations(model: &MessagesModel, state: &KernelState) -> u8 {
    state.wire.iter().fold(0, |violations, entry| match *entry {
        WireEntry::Reply(message, outcome) if !reply_names_a_true_decision(model, state, &message, outcome) => violations | BAD_REPLY,
        WireEntry::Message(message) if !comes_from_a_commit(state, &message) => violations | BAD_MESSAGE,
        _ => violations,
    })
}

// ------------------------------------------------------------ safety properties (5.2)

/// M-1 MessageOnce: at most one decision of each message in its receiver's log (under
/// MSG_SEND = AtMostOnce, Apply records only).
pub fn each_message_is_decided_at_most_once(model: &MessagesModel, state: &KernelState) -> bool {
    let at_most_once = model.config.at_most_once();
    decided_ids(model, state).all(|id| decisions_of(model, state, id).filter(|decision| decision.applied || !at_most_once).count() <= 1)
}

/// M-2 MessageOrder: two messages of b to one receiver, both decided, are decided there in
/// b's log order.
pub fn messages_to_one_receiver_are_decided_in_sender_log_order(model: &MessagesModel, state: &KernelState) -> bool {
    let config = &model.config;
    let first_decision = |id: MessageId| decisions_of(model, state, id).next().map(|decision| decision.position);
    let messages: Vec<(usize, Message)> = client_commits(state).filter(|(_, message)| config.workload[message.id.key as usize].receiver().is_some()).collect();
    messages.iter().all(|&(earlier_commit, earlier)| {
        messages.iter().all(|&(later_commit, later)| {
            !(earlier_commit < later_commit && config.receiver_of(earlier.id) == config.receiver_of(later.id))
                || match (first_decision(earlier.id), first_decision(later.id)) {
                    (Some(earlier_decision), Some(later_decision)) => earlier_decision < later_decision,
                    _ => true,
                }
        })
    })
}

/// M-3 OutcomeTrue: applied means an Apply in the receiver's log, refused (and ended) a Reject
/// (under MSG_REFUSAL = AppliedIdsOnly, no Apply); a refusal applies the declared rejection
/// path in that same record; at most one outcome per message.
pub fn each_outcome_tells_what_the_receiver_decided(model: &MessagesModel, state: &KernelState) -> bool {
    let config = &model.config;
    let refusals_are_committed = config.choices.msg_refusal.is_v2();
    let every_outcome_is_true = journaled_outcomes(state).all(|(id, outcome)| {
        let has_apply = decisions_of(model, state, id).any(|decision| decision.applied);
        let has_reject = decisions_of(model, state, id).any(|decision| !decision.applied);
        let refused = if refusals_are_committed { has_reject } else { !has_apply };
        match outcome {
            MessageOutcome::Applied => has_apply,
            MessageOutcome::Refused => refused,
            MessageOutcome::Ended => refused && !config.declares_bounced(id),
            MessageOutcome::Unknown => true,
        }
    });
    let at_most_one_outcome_each = journaled_outcomes(state).all(|(id, _)| journaled_outcomes(state).filter(|(other, _)| *other == id).count() <= 1);
    let path_applied_exactly_on_refusal = model.fold(state.log_of(SENDER)).bounced == refused_outcome_applied_bounced(model, state);
    every_outcome_is_true && at_most_one_outcome_each && path_applied_exactly_on_refusal
}

/// M-4 MessageAfterConfirm: every Msg(m) ever in the wire (BAD_MESSAGE: one a step added, even
/// if R11 dropped it at once), and every decision of m, comes from a commit in b's log.
pub fn messages_come_only_from_commits(model: &MessagesModel, state: &KernelState) -> bool {
    !wire_violation_seen(state, BAD_MESSAGE)
        && state.wire.iter().all(|entry| !matches!(entry, WireEntry::Message(message) if !comes_from_a_commit(state, message)))
        && model.actors.iter().all(|&actor| {
            state.log_of(actor).iter().all(|record| match record.operation {
                Operation::Apply(message) | Operation::Reject(message) => comes_from_a_commit(state, &message),
                _ => true,
            })
        })
}

/// M-5 ControlPositionsForward: cp never decreases along each log, and every decision of a
/// message from the same app has cp >= m.cp.
pub fn control_positions_only_go_forward(model: &MessagesModel, state: &KernelState) -> bool {
    model.actors.iter().all(|&actor| state.log_of(actor).windows(2).all(|pair| pair[0].control_position <= pair[1].control_position))
        && [Actor::B, Actor::G].iter().all(|&actor| {
            state.log_of(actor).iter().all(|record| match record.operation {
                Operation::Apply(message) | Operation::Reject(message) => record.control_position >= message.control_position,
                _ => true,
            })
        })
}

/// M-6 SchemaAtDelivery: every Apply(m) at o has accepts(its cp, Ping), that is cp = 0.
pub fn other_app_applies_only_what_its_schema_accepts(_: &MessagesModel, state: &KernelState) -> bool {
    state.log_of(Actor::O).iter().all(|record| !matches!(record.operation, Operation::Apply(_)) || record.control_position == 0)
}

/// S-2 for a repeated message, and SC-5(b) for message replies: every MsgReply(m, res) ever in
/// the wire (BAD_REPLY: one a step added, even if R11 dropped it at once) names a decision of
/// m of that kind, and under v2's MSG_SEND it is m's first decision (a repeat gets the first
/// decision again; R-12). Under MSG_REFUSAL = AppliedIdsOnly a refusal by the rule names no
/// record by design, so only the other replies are checked.
pub fn a_repeat_gets_the_first_decision(model: &MessagesModel, state: &KernelState) -> bool {
    !wire_violation_seen(state, BAD_REPLY)
        && state.wire.iter().all(|entry| !matches!(*entry, WireEntry::Reply(message, outcome) if !reply_names_a_true_decision(model, state, &message, outcome)))
}

/// MSG_SEND = AtMostOnce, the other design's promise: the kernel sends each message at most
/// once.
pub fn kernel_sends_each_message_at_most_once(_: &MessagesModel, state: &KernelState) -> bool {
    state.kernel_sends.windows(2).all(|pair| pair[0] != pair[1])
}

/// CHANGE_TAKES_EFFECT = WithinPollPeriod, the other design's promise: no move whose position
/// is filled later than POLL + 2 * SKEW after the change's confirm runs under the replaced
/// rules.
pub fn replaced_rules_stop_within_the_poll_period(model: &MessagesModel, state: &KernelState) -> bool {
    let latest_put = state.change_confirmed_at + model.config.poll_period + 2 * model.config.skew;
    state.control_version == 0
        || [Actor::B, Actor::G].iter().all(|&actor| {
            let store = state.store(actor);
            store.log.iter().zip(&store.put_times).all(|(record, &put_time)| put_time <= latest_put || record.control_position >= 1)
        })
}

/// MU-1 NoDecisionAfterUnknown (plant round 2's MF-1). S-WORK-05: "the receiver drops, unanswered,
/// a copy whose commit time is more than the bound ago on its clock, the sender journaling unknown
/// only after the bound plus twice the stated clock skew, the one place a message's at-most-once
/// rests on the skew". So once the sender has journaled m unknown, no receiver decides m: else the
/// sender's declared paths for applied or refused never run for a move that did apply, which M-3,
/// taking an unknown as true whatever happened, cannot see. The two facts live in two logs, so this
/// reads ghosts of the truth: m's Outcome(m, unknown) confirmed, set in `confirmed`, and a decision
/// of m made after it, set where any receiver decides (search.rs, note_decision_made), both in the
/// state's identity, so no merge of states hides the second.
pub fn no_message_is_decided_after_its_sender_journaled_unknown(_: &MessagesModel, state: &KernelState) -> bool {
    state.decided_after_unknown == 0
}

pub struct SafetyProperty {
    pub id: &'static str,
    pub holds: fn(&MessagesModel, &KernelState) -> bool,
    /// The witnesses the result needs, each with the sizes it is needed at: section 6's row
    /// (its S2 part only with a finite WINDOW), or this model's own witness. One that cannot
    /// occur at a size it is needed at leaves the property vacuous there.
    pub needs: &'static [(&'static str, fn(&MessagesModel) -> bool)],
    pub applies: fn(&MessagesModel) -> bool,
    pub assumes_clocks_within_skew: fn(&MessagesModel) -> bool,
}

fn always(_: &MessagesModel) -> bool {
    true
}
fn never(_: &MessagesModel) -> bool {
    false
}
fn has_window(model: &MessagesModel) -> bool {
    model.config.window.is_some()
}
fn has_change(model: &MessagesModel) -> bool {
    model.config.has_change
}
fn has_snapshots(model: &MessagesModel) -> bool {
    model.config.snapshots
}
fn has_other_app(model: &MessagesModel) -> bool {
    model.actors.contains(&Actor::O)
}
fn holder_rechecks(model: &MessagesModel) -> bool {
    model.config.holder_rechecks_before_reply()
}
/// A takeover, with the fence at the reply: only then can a Snap leave a stored record out.
fn a_later_snap_can_cut_a_decision(model: &MessagesModel) -> bool {
    holder_rechecks(model) && model.config.max_crashes + model.config.max_steals >= 1
}
/// EndUnknown can fire: MSG_BOUND is not none (MU-1's sizes).
fn can_end_unknown(model: &MessagesModel) -> bool {
    model.config.message_bound.is_some()
}
fn key_can_commit_again(model: &MessagesModel) -> bool {
    model.config.key_can_commit_again() && !model.config.send_keys().is_empty()
}

pub const SAFETY_PROPERTIES: &[SafetyProperty] = &[
    SafetyProperty { id: "M-1 MessageOnce", holds: each_message_is_decided_at_most_once,
                     needs: &[("W-M1", always), ("W-MR", has_snapshots), ("W-M1w", has_window), ("W-M1k", key_can_commit_again), ("W-M1c", a_later_snap_can_cut_a_decision)], applies: always, assumes_clocks_within_skew: has_window },
    SafetyProperty { id: "M-2 MessageOrder", holds: messages_to_one_receiver_are_decided_in_sender_log_order,
                     needs: &[("W-M2", always)], applies: always, assumes_clocks_within_skew: never },
    SafetyProperty { id: "M-3 OutcomeTrue", holds: each_outcome_tells_what_the_receiver_decided,
                     needs: &[("W-M3", always), ("W-M3l", has_window)], applies: always, assumes_clocks_within_skew: never },
    SafetyProperty { id: "M-4 MessageAfterConfirm", holds: messages_come_only_from_commits,
                     needs: &[("W-M4", always)], applies: always, assumes_clocks_within_skew: never },
    SafetyProperty { id: "M-5 ControlPositionsForward", holds: control_positions_only_go_forward,
                     needs: &[("W-M5", always)], applies: has_change, assumes_clocks_within_skew: never },
    SafetyProperty { id: "M-6 SchemaAtDelivery", holds: other_app_applies_only_what_its_schema_accepts,
                     needs: &[("W-M6", always)], applies: has_other_app, assumes_clocks_within_skew: never },
    SafetyProperty { id: "S-2m RepeatGetsFirstDecision", holds: a_repeat_gets_the_first_decision,
                     needs: &[("W-M1", always), ("W-MR", has_snapshots), ("W-MRt", always)], applies: always, assumes_clocks_within_skew: never },
    SafetyProperty { id: "AMO-1 KernelSendsOnce", holds: kernel_sends_each_message_at_most_once,
                     needs: &[("W-M4", always)], applies: |model| model.config.at_most_once(), assumes_clocks_within_skew: never },
    SafetyProperty { id: "POLL-1 ReplacedWithinPoll", holds: replaced_rules_stop_within_the_poll_period,
                     needs: &[("W-M5", always)], applies: |model| model.config.within_poll_period() && !holder_rechecks(model), assumes_clocks_within_skew: always },
    SafetyProperty { id: "MU-1 NoDecisionAfterUnknown", holds: no_message_is_decided_after_its_sender_journaled_unknown,
                     needs: &[("W-MU", always)], applies: can_end_unknown, assumes_clocks_within_skew: can_end_unknown },
];

// ------------------------------------------------------------ witnesses (section 6)

pub struct Witness {
    pub id: &'static str,
    pub text: &'static str,
    pub reached: fn(&MessagesModel, &KernelState) -> bool,
    pub can_occur: fn(&MessagesModel) -> bool, // the witness can occur at the size
    pub informational: bool,                   // no property needs it: it shows that a case was reached
}

/// Some message of the workload can be applied: its receiver's rule can hold.
fn some_message_can_be_applied(model: &MessagesModel) -> bool {
    let workload = &model.config.workload;
    workload.contains(&Work::SendO)
        || (workload.contains(&Work::SendC) && workload.contains(&Work::Spawn))
        || (workload.contains(&Work::SendB) && workload.contains(&Work::CreateB))
}

fn two_messages_share_a_receiver(model: &MessagesModel) -> bool {
    let workload = &model.config.workload;
    let keys = model.config.send_keys();
    keys.iter().any(|&a| keys.iter().any(|&b| a < b && workload[a as usize].receiver() == workload[b as usize].receiver()))
}

/// A message ended unknown, never sent and never decided, after an earlier message of b to its
/// receiver (that one sent, if `earlier_was_sent`): F-M5.
fn ended_unknown_unsent_behind_earlier_message(model: &MessagesModel, state: &KernelState, earlier_was_sent: bool) -> bool {
    let config = &model.config;
    let never_sent_nor_decided = |id: MessageId| !was_delivered(state, id) && !is_decided(model, state, id);
    journaled_outcomes(state).any(|(id, outcome)| {
        outcome == MessageOutcome::Unknown
            && never_sent_nor_decided(id)
            && client_commits(state).any(|(earlier_commit, earlier)| {
                earlier.id != id
                    && config.receiver_of(earlier.id) == config.receiver_of(id)
                    && (!earlier_was_sent || was_delivered(state, earlier.id))
                    && client_commits(state).any(|(commit, message)| message.id == id && earlier_commit < commit)
            })
    })
}

fn repeat_answered_from_index(_: &MessagesModel, state: &KernelState) -> bool {
    event_happened(state, ANSWERED_FROM_INDEX)
}

fn copy_on_wire_past_its_decisions_window(model: &MessagesModel, state: &KernelState) -> bool {
    let window = model.config.window.unwrap_or(0);
    let receiver_clock_is_past = |id: MessageId, at: Time| {
        (0..model.config.nodes).any(|node| model.is_holder(state, node, model.config.receiver_of(id)) && state.clock_of(node) >= at + window)
    };
    state.wire.iter().any(|entry| match *entry {
        WireEntry::Message(message) => decisions_of(model, state, message.id).any(|decision| receiver_clock_is_past(message.id, decision.record.at)),
        _ => false,
    })
}

fn two_messages_to_one_receiver_both_decided(model: &MessagesModel, state: &KernelState) -> bool {
    let decided: Vec<MessageId> = client_commits(state).map(|(_, message)| message.id).filter(|&id| is_decided(model, state, id)).collect();
    decided.iter().any(|&a| decided.iter().any(|&b| a != b && model.config.receiver_of(a) == model.config.receiver_of(b)))
}

fn refused_outcome_applied_bounced(model: &MessagesModel, state: &KernelState) -> bool {
    journaled_outcomes(state).any(|(id, outcome)| outcome == MessageOutcome::Refused && model.config.declares_bounced(id))
}

fn message_applied_after_a_lost_reply(_: &MessagesModel, state: &KernelState) -> bool {
    journaled_outcomes(state).any(|(id, outcome)| outcome == MessageOutcome::Applied && reply_was_lost(state, id))
}

fn message_sent_a_second_time(_: &MessagesModel, state: &KernelState) -> bool {
    event_happened(state, SENT_AGAIN)
}

fn message_from_a_later_control_position_decided(model: &MessagesModel, state: &KernelState) -> bool {
    [Actor::B, Actor::G].iter().any(|&actor| {
        state.log_of(actor).iter().any(|record| {
            matches!(record.operation, Operation::Apply(message) | Operation::Reject(message)
                if message.control_position >= 1 && model.config.receiver_of(message.id) == actor)
        })
    })
}

fn deploy_between_commit_and_decision(_: &MessagesModel, state: &KernelState) -> bool {
    event_happened(state, DEPLOYED_BEFORE_DECISION)
        && state.log_of(Actor::O).iter().any(|record| matches!(record.operation, Operation::Apply(_) | Operation::Reject(_)))
}

fn repeat_answered_past_a_snapshot(_: &MessagesModel, state: &KernelState) -> bool {
    event_happened(state, ANSWERED_PAST_SNAPSHOT)
}

fn repeat_answered_after_a_takeover(_: &MessagesModel, state: &KernelState) -> bool {
    event_happened(state, ANSWERED_AFTER_TAKEOVER)
}

fn two_up_nodes_hold_an_actor_under_different_epochs(model: &MessagesModel, state: &KernelState) -> bool {
    model.actors.iter().any(|&actor| {
        let epochs: Vec<Epoch> = state
            .nodes
            .iter()
            .filter(|node| node.up && node.actors[actor as usize].is_recovering_or_holder())
            .map(|node| node.actors[actor as usize].epoch)
            .collect();
        epochs.len() >= 2 && epochs.iter().any(|&epoch| epoch != epochs[0])
    })
}

fn some_epoch_reached_4(model: &MessagesModel, state: &KernelState) -> bool {
    model.actors.iter().any(|&actor| state.witness.real_epochs[actor as usize] >= 4)
}

fn unknown_outcome_for_a_decided_message(model: &MessagesModel, state: &KernelState) -> bool {
    journaled_outcomes(state).any(|(id, outcome)| outcome == MessageOutcome::Unknown && is_decided(model, state, id))
}

fn recover_tail_staged_a_found_part(_: &MessagesModel, state: &KernelState) -> bool {
    event_happened(state, RECOVER_TAIL_STAGED)
}

fn late_send_from_recover_tail_ended(model: &MessagesModel, state: &KernelState) -> bool {
    event_happened(state, RECOVER_TAIL_STAGED_A_LATE_SEND) && every_committed_message_has_an_outcome(model, state)
}

fn message_sent_by_a_replaced_holder(_: &MessagesModel, state: &KernelState) -> bool {
    event_happened(state, SENT_BY_REPLACED_HOLDER)
}

fn part_stored_after_its_epoch(_: &MessagesModel, state: &KernelState) -> bool {
    event_happened(state, STORED_AFTER_ITS_EPOCH)
}

fn snap_carries_a_late_record(_: &MessagesModel, state: &KernelState) -> bool {
    event_happened(state, SNAP_CARRIES_A_LATE_RECORD)
}

fn snap_left_out_a_stored_record(_: &MessagesModel, state: &KernelState) -> bool {
    event_happened(state, SNAP_LEFT_OUT_A_STORED_RECORD)
}

fn send_committed_again_after_its_window(_: &MessagesModel, state: &KernelState) -> bool {
    let commits: Vec<MessageId> = client_commits(state).map(|(_, message)| message.id).collect();
    commits.iter().any(|a| commits.iter().any(|b| a.key == b.key && a.commit_position != b.commit_position))
}

fn decision_left_out_then_decided_again(model: &MessagesModel, state: &KernelState) -> bool {
    decided_ids(model, state).any(|id| state.witness.decisions_cut & id_bit(id) != 0)
}

fn landed_part_below_the_compacted_base(model: &MessagesModel, state: &KernelState) -> bool {
    state.nodes.iter().filter(|node| node.up).any(|node| {
        model.actors.iter().any(|&actor| {
            let store = state.store(actor);
            node.actors[actor as usize].in_flight.is_some_and(|part| part.position < store.base && store.log.get(part.position as usize) == Some(&part.record))
        })
    })
}

fn can_end_unknown_behind_earlier_message(model: &MessagesModel) -> bool {
    model.config.message_bound.is_some() && two_messages_share_a_receiver(model) && model.config.kernel_redelivers()
}

pub const WITNESSES: &[Witness] = &[
    Witness { id: "W-M1", text: "a copy of a decided message received again, and answered from the index",
              reached: repeat_answered_from_index, can_occur: always, informational: false },
    Witness { id: "W-M1w", text: "a copy of a decided message in the wire while a holder of its receiver has a clock past the decision's at + WINDOW",
              reached: copy_on_wire_past_its_decisions_window, can_occur: has_window, informational: false },
    Witness { id: "W-M1k", text: "a Send whose key committed again after its window, under a new id",
              reached: send_committed_again_after_its_window, can_occur: key_can_commit_again, informational: false },
    Witness { id: "W-M2", text: "two messages from b to one receiver, both decided",
              reached: two_messages_to_one_receiver_both_decided, can_occur: two_messages_share_a_receiver, informational: false },
    Witness { id: "W-M3", text: "an Outcome(m, refused) that applies Bounced",
              reached: refused_outcome_applied_bounced, can_occur: |model| model.config.workload.contains(&Work::SendC), informational: false },
    Witness { id: "W-M3l", text: "a message applied after one lost reply",
              reached: message_applied_after_a_lost_reply, can_occur: |model| model.config.max_drops >= 1 && some_message_can_be_applied(model), informational: false },
    Witness { id: "W-M4", text: "a message sent a second time after a loss",
              reached: message_sent_a_second_time, can_occur: |model| model.config.max_drops >= 1, informational: false },
    Witness { id: "W-M5", text: "a message from a commit with cp 1 decided at its receiver",
              reached: message_from_a_later_control_position_decided, can_occur: has_change, informational: false },
    Witness { id: "W-M6", text: "a DeployOther between a Ping's commit and its decision",
              reached: deploy_between_commit_and_decision, can_occur: |model| has_other_app(model) && model.config.max_deploys >= 1, informational: false },
    Witness { id: "W-MR", text: "a repeat answered by a holder whose view's snapshot is past the decision",
              reached: repeat_answered_past_a_snapshot, can_occur: has_snapshots, informational: false },
    Witness { id: "W-MRt", text: "a repeat answered by a holder that took over after the decision",
              reached: repeat_answered_after_a_takeover, can_occur: always, informational: false },
    Witness { id: "W-2H", text: "two nodes Recovering or Holder for one actor at once, under different epochs",
              reached: two_up_nodes_hold_an_actor_under_different_epochs, can_occur: always, informational: true },
    Witness { id: "W-E4", text: "an actor's epoch reached 4",
              reached: some_epoch_reached_4, can_occur: always, informational: true },
    Witness { id: "W-MU", text: "a message its sender journaled unknown (MU-1 reads past it)",
              reached: |_, state| state.unknown_journaled != 0, can_occur: can_end_unknown, informational: false },
    Witness { id: "W-U", text: "an Outcome(m, unknown) for a message its receiver decided (R-8)",
              reached: unknown_outcome_for_a_decided_message, can_occur: |model| model.config.message_bound.is_some(), informational: true },
    Witness { id: "W-U2", text: "a message that ends unknown, never sent, after an earlier message to its receiver (which G-ORDER may hold it behind)",
              reached: |model, state| ended_unknown_unsent_behind_earlier_message(model, state, false), can_occur: can_end_unknown_behind_earlier_message, informational: true },
    Witness { id: "W-U3", text: "W-U2 with the earlier message sent, so G-ORDER held this one back",
              reached: |model, state| ended_unknown_unsent_behind_earlier_message(model, state, true), can_occur: can_end_unknown_behind_earlier_message, informational: true },
    Witness { id: "W-RT", text: "recoverTail staged a part it found",
              reached: recover_tail_staged_a_found_part, can_occur: |model| model.config.log_design_applies(LogDesign::ZoneFollowers) || model.config.log_design_applies(LogDesign::Raft), informational: true },
    Witness { id: "W-L4t", text: "a Send recoverTail staged after MAX_TIME, and every message ended (L-4's row, ZoneFollowers and Raft)",
              reached: late_send_from_recover_tail_ended, can_occur: |model| (model.config.log_design_applies(LogDesign::ZoneFollowers) || model.config.log_design_applies(LogDesign::Raft)) && model.config.message_bound.is_some(), informational: true },
    Witness { id: "W-SD", text: "a message sent by a holder of b whose epoch was replaced (4.3 Deliver has no epoch test; F-M8)",
              reached: message_sent_by_a_replaced_holder, can_occur: |model| model.config.kernel_redelivers() && !model.config.every_reply_and_send_rechecks(), informational: true },
    Witness { id: "W-BB", text: "a holder whose landed part is below store.base, so its Sync reads a compacted position",
              reached: landed_part_below_the_compacted_base, can_occur: |model| has_snapshots(model) && !holder_rechecks(model), informational: true },
    Witness { id: "W-M1c", text: "a stored decision a later Snap left out, and its message decided again",
              reached: decision_left_out_then_decided_again, can_occur: a_later_snap_can_cut_a_decision, informational: false },
    Witness { id: "W-LATE", text: "a part stored after its holder was replaced, so no reply for it leaves",
              reached: part_stored_after_its_epoch, can_occur: a_later_snap_can_cut_a_decision, informational: true },
    Witness { id: "W-CARRY", text: "a new owner's Snap carries a record stored after the epoch moved",
              reached: snap_carries_a_late_record, can_occur: a_later_snap_can_cut_a_decision, informational: true },
    Witness { id: "W-CUT", text: "a stored Snap left out a record that was in the restore before it",
              reached: snap_left_out_a_stored_record, can_occur: a_later_snap_can_cut_a_decision, informational: true },
];

pub fn witness_can_occur(model: &MessagesModel, id: &str) -> bool {
    WITNESSES.iter().any(|witness| witness.id == id && (witness.can_occur)(model))
}

// ------------------------------------------------------------ liveness (5.3)

/// L-4 MessageEnds, its goal: every message in a confirmed commit has an outcome.
pub fn every_committed_message_has_an_outcome(model: &MessagesModel, state: &KernelState) -> bool {
    model.fold(state.log_of(SENDER)).no_message_pending()
}

/// L-4's witness: a run with a crash or a steal in which every message ended.
pub fn every_message_ended_after_a_crash_or_steal(model: &MessagesModel, state: &KernelState) -> bool {
    state.crashes + state.steals >= 1
        && !model.config.send_keys().is_empty()
        && model.fold(state.log_of(SENDER)).outbox.len() >= model.config.send_keys().len()
        && every_committed_message_has_an_outcome(model, state)
}
