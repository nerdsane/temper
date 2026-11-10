//! What S-WORK-17 promises, read off the one log and what the destination received. The held copy's three properties (PW-1 to
//! PW-3 of the second plant round) read the log and the wire, never a ghost a guard's own branch sets.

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

/// Whether the call's first attempt began before position `i` of the log: an outside call already sent.
fn sent_before(s: &State, i: usize) -> bool {
    s.log[..i].iter().any(|entry| matches!(entry, Entry::Began { .. }))
}

/// PW-1. S-WORK-17: "a cancel or fail ends the work in a typed outcome journaled with its cause", and "an outside call already
/// sent ends unknown". Each `Cancel(w)` is followed in its own commit, the next entry, by `w`'s outcome `Cancelled`, and each
/// `Fail(w)` by `Failed`; either may be `Unknown` only for a call already sent.
fn each_move_ends_its_work_as_it_says(_: &PendingWork, s: &State) -> bool {
    s.log.iter().enumerate().all(|(i, entry)| {
        let (work, named) = match entry {
            Entry::Cancel(work) => (*work, Outcome::Cancelled),
            Entry::Fail(work) => (*work, Outcome::Failed),
            _ => return true,
        };
        match s.log.get(i + 1) {
            Some(Entry::Ended(w, outcome)) if *w == work => *outcome == named || (work == Work::Call && *outcome == Outcome::Unknown && sent_before(s, i)),
            _ => false,
        }
    })
}

/// PW-2. S-WORK-17: a cancel or fail "ends the work", and "nothing but a logged move ever removes pending work", the same
/// promise read the other way: work whose outcome is journaled is never performed again. No copy or attempt left once its
/// work's outcome was journaled (the wire's ghost, set in `next_state` wherever a copy leaves), and in the log no retry, and no
/// attempt of the call, follows that work's outcome.
fn nothing_ended_is_sent_again(_: &PendingWork, s: &State) -> bool {
    !s.sent_after_its_end
        && s.log.iter().enumerate().all(|(i, entry)| match entry {
            Entry::Retry(work) => !s.log[..i].iter().any(|one| matches!(one, Entry::Ended(w, _) if w == work)),
            Entry::Began { .. } => !s.log[..i].iter().any(|one| matches!(one, Entry::Ended(Work::Call, _))),
            _ => true,
        })
}

/// PW-3. S-WORK-17: a retry "is refused past S-WORK-06's resend bound for a message, which has by then ended unknown, or past
/// S-WORK-07's bound for an outside call"; S-COMMIT-02: "unknown only when the kernel cannot yet tell". An `Unknown` outcome
/// follows its work's `PastItsBound` in the log, or is the outcome a cancel or fail of a call already sent journals in its commit.
fn nothing_ends_unknown_before_its_bound(_: &PendingWork, s: &State) -> bool {
    s.log.iter().enumerate().all(|(i, entry)| match entry {
        Entry::Ended(work, Outcome::Unknown) => {
            s.log[..i].contains(&Entry::PastItsBound(*work))
                || (*work == Work::Call && matches!(s.log[..i].last(), Some(Entry::Cancel(Work::Call) | Entry::Fail(Work::Call))) && sent_before(s, i - 1))
        }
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
        Property::always("each_move_ends_its_work_as_it_says", each_move_ends_its_work_as_it_says),
        Property::always("nothing_ended_is_sent_again", nothing_ended_is_sent_again),
        Property::always("nothing_ends_unknown_before_its_bound", nothing_ends_unknown_before_its_bound),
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
        // PW-3's other branch is reached: work that passed its bound ends unknown with no move naming it.
        Property::sometimes("work_past_its_bound_ends_unknown_by_itself", |_: &PendingWork, s: &State| {
            s.log.iter().enumerate().any(|(i, entry)| {
                matches!(entry, Entry::Ended(w, Outcome::Unknown) if s.log[..i].contains(&Entry::PastItsBound(*w)) && !matches!(s.log[..i].last(), Some(Entry::Cancel(_) | Entry::Fail(_))))
            })
        }),
    ]
}
