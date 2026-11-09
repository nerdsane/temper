//! What S-WORK-17 promises, read off the one log and what the destination received.

use crate::model::*;
use stateright::Property;

fn outcomes_of(s: &State, work: Work) -> usize {
    s.log.iter().filter(|entry| matches!(entry, Entry::Ended(w, _) if *w == work)).count()
}

/// Whatever ended, its end is in the log, and one move that ends work carries it.
fn no_work_leaves_with_nothing_journaled(_: &PendingWork, s: &State) -> bool {
    !s.silently_dropped
}

fn no_move_on_pending_work_was_forbidden(_: &PendingWork, s: &State) -> bool {
    !s.forbidden
}

fn every_attempt_of_a_call_has_one_key(_: &PendingWork, s: &State) -> bool {
    s.sent.iter().all(|key| *key == s.sent[0])
}

fn no_timer_fires_before_its_time(_: &PendingWork, s: &State) -> bool {
    !s.fired_early
}

/// No retry follows a bound's passing, in the log.
fn no_retry_goes_past_its_bound(_: &PendingWork, s: &State) -> bool {
    s.log.iter().enumerate().all(|(i, entry)| match entry {
        Entry::Retry(work) => !s.log[..i].contains(&Entry::PastItsBound(*work)),
        _ => true,
    })
}

fn an_at_most_once_destination_gets_one_attempt(m: &PendingWork, s: &State) -> bool {
    !m.size.at_most_once || s.sent.len() <= 1
}

/// A call already sent never reads as if it wasn't: a cancel of one ends unknown.
fn what_was_sent_never_ends_cancelled(_: &PendingWork, s: &State) -> bool {
    s.log.iter().enumerate().all(|(i, entry)| match entry {
        Entry::Ended(Work::Call, Outcome::Cancelled | Outcome::Failed) => !s.log[..i].iter().any(|one| matches!(one, Entry::Began { .. })),
        _ => true,
    })
}

fn each_piece_of_work_ends_once(_: &PendingWork, s: &State) -> bool {
    WORK.iter().all(|work| outcomes_of(s, *work) <= 1)
}

/// With nothing left to do, every piece of work has its outcome, a timer past its time included.
fn at_rest_each_piece_of_work_has_ended(m: &PendingWork, s: &State) -> bool {
    !m.at_rest(s) || WORK.iter().all(|work| outcomes_of(s, *work) >= 1)
}

pub fn all() -> Vec<Property<PendingWork>> {
    vec![
        Property::always("no_work_leaves_with_nothing_journaled", no_work_leaves_with_nothing_journaled),
        Property::always("no_move_on_pending_work_was_forbidden", no_move_on_pending_work_was_forbidden),
        Property::always("every_attempt_of_a_call_has_one_key", every_attempt_of_a_call_has_one_key),
        Property::always("no_timer_fires_before_its_time", no_timer_fires_before_its_time),
        Property::always("no_retry_goes_past_its_bound", no_retry_goes_past_its_bound),
        Property::always("an_at_most_once_destination_gets_one_attempt", an_at_most_once_destination_gets_one_attempt),
        Property::always("what_was_sent_never_ends_cancelled", what_was_sent_never_ends_cancelled),
        Property::always("each_piece_of_work_ends_once", each_piece_of_work_ends_once),
        Property::always("at_rest_each_piece_of_work_has_ended", at_rest_each_piece_of_work_has_ended),
        Property::sometimes("a_cancel_beats_the_intent_it_names", |_: &PendingWork, s: &State| {
            s.log.contains(&Entry::Cancel(Work::Intent)) && s.log.contains(&Entry::Ended(Work::Intent, Outcome::Cancelled))
        }),
        Property::sometimes("a_cancel_of_a_sent_call_ends_unknown", |_: &PendingWork, s: &State| {
            s.log.contains(&Entry::Cancel(Work::Call)) && s.log.contains(&Entry::Ended(Work::Call, Outcome::Unknown))
        }),
        Property::sometimes("a_message_answers_after_its_cancel", |_: &PendingWork, s: &State| {
            s.log.contains(&Entry::Cancel(Work::Message)) && s.message_out
        }),
        Property::sometimes("a_retry_of_a_call_sends_again_under_its_key", |_: &PendingWork, s: &State| s.sent.len() >= 2),
        Property::sometimes("a_fail_ends_work", |_: &PendingWork, s: &State| {
            s.log.iter().any(|entry| matches!(entry, Entry::Ended(_, Outcome::Failed)))
        }),
    ]
}
