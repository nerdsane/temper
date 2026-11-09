//! What S-WORK-06 and S-TENANT-02 promise of one message, read off each app's log.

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

fn what_is_applied_passed_the_receivers_door(_: &OtherApps, s: &State) -> bool {
    !s.applied_past_its_door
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

pub fn all() -> Vec<Property<OtherApps>> {
    vec![
        Property::always("a_send_to_a_gone_app_is_refused_at_the_sender", a_send_to_a_gone_app_is_refused_at_the_sender),
        Property::always("what_is_applied_was_published_and_fits", what_is_applied_was_published_and_fits),
        Property::always("what_is_applied_passed_the_receivers_door", what_is_applied_passed_the_receivers_door),
        Property::always("a_message_applies_at_most_once", a_message_applies_at_most_once),
        Property::always("a_refused_message_never_applies_after", a_refused_message_never_applies_after),
        Property::always("no_outcome_is_lost_uncounted", no_outcome_is_lost_uncounted),
        Property::always("no_message_lands_with_no_commit_behind_it", no_message_lands_with_no_commit_behind_it),
        Property::sometimes("a_message_is_applied_across_apps", |_: &OtherApps, s: &State| s.outcome_in_the_sender == Some(Outcome::Applied)),
        Property::sometimes("the_receiver_refuses_what_it_stopped_publishing", |_: &OtherApps, s: &State| s.why_refused == Some(Why::NotPublished)),
        Property::sometimes("a_late_copy_answers_from_its_entry", |_: &OtherApps, s: &State| s.decided.is_some() && s.on_the_wire > 0),
        Property::sometimes("a_send_is_refused_at_the_sender", |_: &OtherApps, s: &State| s.refused_at_the_sender),
        Property::sometimes("a_message_a_deleted_sender_sent_lands", |_: &OtherApps, s: &State| s.sender_deleted && s.decided.is_some()),
    ]
}
