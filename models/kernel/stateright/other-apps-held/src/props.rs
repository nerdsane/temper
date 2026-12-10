//! What S-WORK-06 and S-TENANT-02 promise of one message, read off each app's log. The last four are this model's, from the second
//! plant round's OA-1 to OA-4 (`../plant-round-2/RESULTS-2.md`).

use crate::model::*;
use stateright::Property;

/// A copy left only while the tenant's log, at the position the sender read, showed a live app with a bundle.
fn a_send_to_a_gone_app_is_refused_at_the_sender(_: &OtherApps, s: &State) -> bool {
    !s.sent_to_a_gone_app
}

/// Nothing past what the receiver publishes and can read now is applied.
fn what_is_applied_was_published_and_fits(_: &OtherApps, s: &State) -> bool {
    !s.applied_past_its_schema
}

fn applied_messages_are_authorized_by_the_receiver(_: &OtherApps, s: &State) -> bool {
    !s.applied_without_authorization
}

fn a_message_applies_at_most_once(_: &OtherApps, s: &State) -> bool {
    s.applications <= 1
}

/// Once refused, it never applies: the first decision stands in the receiver's log.
fn a_refused_message_never_applies_after(_: &OtherApps, s: &State) -> bool {
    !(s.why_refused.is_some() && s.applications > 0)
}

/// An outcome reaches its sender's log, or is counted because the sender is gone. Read at rest, so nothing's on its way.
fn no_outcome_is_lost_uncounted(m: &OtherApps, s: &State) -> bool {
    !m.at_rest(s) || s.decided.is_none() || s.outcome_in_the_sender.is_some() || s.outcome_dropped_and_counted
}

fn no_message_lands_with_no_commit_behind_it(_: &OtherApps, s: &State) -> bool {
    s.committed || s.sent_copies == 0
}

/// OA-1, S-WORK-06: "the sender's holder refuses a message to an app the tenant's platform log shows deleted or with no bundle yet, naming
/// the position it read (S-LOG-11)". A refusal at the sender names a position the log has reached, at which the log showed the receiver
/// gone or with no bundle, read off the ghost of what each position showed.
fn a_refusal_at_the_sender_names_the_position_it_read(_: &OtherApps, s: &State) -> bool {
    !s.refused_at_the_sender || s.sender_position_read.is_some_and(|at| at <= s.tenant_log && s.receiver_gone_at[at as usize])
}

/// OA-2, S-WORK-06: a message is "delivered after the commit ... at least once", and the sender's log ends it, with its outcome, a refusal
/// at the sender, or unknown past the bound. With nothing left to do, a committed message of a live sender to a live receiver has an end
/// in the sender's log. The bound and the unknown end are `messages`' (M-4, L-4); here no copy is lost, so no message needs them.
fn at_rest_a_committed_message_has_an_end(m: &OtherApps, s: &State) -> bool {
    !m.at_rest(s) || !s.committed || s.sender_deleted || s.receiver_deleted || s.refused_at_the_sender || s.outcome_in_the_sender.is_some()
}

/// OA-3, S-WORK-06's default and S-TENANT-09: a deleted app has no holder to send, so no copy leaves it once it is deleted.
fn no_copy_leaves_a_deleted_sender(_: &OtherApps, s: &State) -> bool {
    !s.sent_after_the_sender_was_deleted
}

/// OA-4, S-WORK-06: the receiver "refuses an action it does not publish whatever its policy says", so a refusal of a message it did not
/// publish when it decided says that, not its policy or the shape. Read off the ghost of what it published when it decided.
fn a_refusal_of_what_it_does_not_publish_says_so(_: &OtherApps, s: &State) -> bool {
    !(s.why_refused.is_some() && s.unpublished_when_decided) || s.why_refused == Some(Why::NotPublished)
}

pub fn all() -> Vec<Property<OtherApps>> {
    vec![
        Property::always("a_send_to_a_gone_app_is_refused_at_the_sender", a_send_to_a_gone_app_is_refused_at_the_sender),
        Property::always("what_is_applied_was_published_and_fits", what_is_applied_was_published_and_fits),
        Property::always("applied_messages_are_authorized_by_the_receiver", applied_messages_are_authorized_by_the_receiver),
        Property::always("a_message_applies_at_most_once", a_message_applies_at_most_once),
        Property::always("a_refused_message_never_applies_after", a_refused_message_never_applies_after),
        Property::always("no_outcome_is_lost_uncounted", no_outcome_is_lost_uncounted),
        Property::always("no_message_lands_with_no_commit_behind_it", no_message_lands_with_no_commit_behind_it),
        Property::always("a_refusal_at_the_sender_names_the_position_it_read", a_refusal_at_the_sender_names_the_position_it_read),
        Property::always("at_rest_a_committed_message_has_an_end", at_rest_a_committed_message_has_an_end),
        Property::always("no_copy_leaves_a_deleted_sender", no_copy_leaves_a_deleted_sender),
        Property::always("a_refusal_of_what_it_does_not_publish_says_so", a_refusal_of_what_it_does_not_publish_says_so),
        Property::sometimes("a_message_is_applied_across_apps", |_: &OtherApps, s: &State| s.outcome_in_the_sender == Some(Outcome::Applied)),
        Property::sometimes("the_receiver_refuses_what_it_stopped_publishing", |_: &OtherApps, s: &State| s.why_refused == Some(Why::NotPublished)),
        Property::sometimes("a_late_copy_answers_from_its_entry", |_: &OtherApps, s: &State| s.decided.is_some() && s.on_the_wire > 0),
        Property::sometimes("a_send_is_refused_at_the_sender", |_: &OtherApps, s: &State| s.refused_at_the_sender),
        Property::sometimes("a_message_a_deleted_sender_sent_lands", |_: &OtherApps, s: &State| s.sender_deleted && s.decided.is_some()),
    ]
}
