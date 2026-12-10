//! What S-MODULE-11 and its neighbours promise, read off the journal, the record's status, where the asking move's commit stands
//! and what the destination received. `next_of` is the module's own function of the journal: no property reads it directly, but
//! three reach it through the model's own steps, `every_run_ends_in_what_the_journal_says` and
//! `a_run_its_move_started_ends_in_one_of_its_moves` through `at_rest`, and `nothing_goes_to_a_removed_destination` through
//! `next_state`, as in `../module-run-held`.
//!
//! `../module-run-held`'s properties first, each as there but for the record's two new ends; then the run's two ends as the record
//! sees them: no call for a move that never happened, the done move only from an answer, the failed move only from a run that
//! failed, one move a run, and a record its move started never left waiting once the run has nothing left to do. Three of them,
//! `the_done_move_only_from_an_answer`, `the_failed_move_only_from_a_run_that_failed` and
//! `a_run_its_move_started_ends_in_one_of_its_moves`, hold of a handler written as an agent run needs it (README.md, Readings):
//! S-MODULE-06 leaves the candidates and their guards to the spec's author.

use crate::model::*;
use stateright::Property;

fn start_of(s: &State, place: u8) -> Option<(u8, u8)> {
    ModuleRun::start_of(s, place)
}

/// A request left only after its start was journaled.
fn no_request_went_without_its_start(_: &ModuleRun, s: &State) -> bool {
    s.sent.iter().all(|(place, _, _)| start_of(s, *place).is_some())
}

/// One send per journaled start: only the life that journaled it sends it, and it does so once.
fn each_start_is_sent_at_most_once(_: &ModuleRun, s: &State) -> bool {
    s.sent.iter().enumerate().all(|(i, (place, _, life))| {
        s.sent[..i].iter().all(|(p, _, _)| p != place) && start_of(s, *place).is_none_or(|(_, began)| began == *life)
    })
}

/// So a destination that doesn't honour keys sees one request per place.
fn a_destination_gets_one_request_per_place(_: &ModuleRun, s: &State) -> bool {
    s.sent.iter().enumerate().all(|(i, (place, _, _))| s.sent[..i].iter().all(|(p, _, _)| p != place))
}

/// What went out under a place is what that place's start holds.
fn a_request_sent_is_what_its_start_holds(_: &ModuleRun, s: &State) -> bool {
    s.sent.iter().all(|(place, digest, _)| start_of(s, *place).is_none_or(|(journaled, _)| journaled == *digest))
}

/// A run goes on only from requests that are what its journal holds: a second life that asks something else starts nothing. The
/// model's module asks an even digest at each place and, once it has drifted, an odd one, so a mix is that happening.
fn a_run_asks_what_its_journal_says(_: &ModuleRun, s: &State) -> bool {
    let digests = || s.journal.iter().filter_map(|entry| match entry {
        Entry::Start { digest, .. } => Some(digest % 2),
        _ => None,
    });
    digests().min() == digests().max()
}

fn a_run_keeps_to_its_most_calls(m: &ModuleRun, s: &State) -> bool {
    s.journal.iter().filter(|entry| matches!(entry, Entry::Start { .. })).count() <= m.size.most_calls as usize
}

/// A run that spends a budget holds one claim per start, and no two starts share one.
fn each_call_holds_a_claim_of_its_own(m: &ModuleRun, s: &State) -> bool {
    m.size.uses.is_none()
        || s.journal.iter().all(|entry| match entry {
            Entry::Start { place, .. } => s.journal.contains(&Entry::Claimed(*place)),
            _ => true,
        })
}

/// Once a run has ended, no new call starts. A call already journaled may still leave, once, which the authorizer's key makes safe.
fn no_call_starts_after_its_run_ended(_: &ModuleRun, s: &State) -> bool {
    let ended = s.journal.iter().position(|entry| matches!(entry, Entry::Ended(_)));
    ended.is_none_or(|at| !s.journal[at..].iter().any(|entry| matches!(entry, Entry::Start { .. })))
}

fn a_run_has_one_final_outcome(_: &ModuleRun, s: &State) -> bool {
    s.journal.iter().filter(|entry| matches!(entry, Entry::Ended(_))).count() <= 1
}

/// What a removed destination is asked: nothing, from when its node adopted that.
fn nothing_goes_to_a_removed_destination(m: &ModuleRun, s: &State) -> bool {
    !(s.destination_removed && m.size.removals > 0) || {
        // A start journaled after the removal would be the only way: nothing is left in the journal to say when, so judge the step.
        use stateright::Model;
        (0..=m.size.most_calls).all(|place| {
            m.next_state(s, Step::Start(place)).is_none_or(|t| {
                t.journal.len() == s.journal.len() || !matches!(t.journal.last(), Some(Entry::Start { .. }))
            })
        })
    }
}

/// A move is taken only if the guard holds on the record as it stands, here that it still waits.
fn a_late_outcome_moved_nothing(_: &ModuleRun, s: &State) -> bool {
    let moved_on = s.journal.iter().position(|entry| *entry == Entry::MovedOn);
    let taken = s.journal.iter().position(|entry| matches!(entry, Entry::Taken(Took::Done | Took::FailedMove)));
    !matches!((moved_on, taken), (Some(on), Some(took)) if on < took)
}

/// MR-1. An unknown end is journaled only for a start an earlier life journaled: the life that sent a call may still hear its
/// answer, and S-COMMIT-02 says an outcome is unknown only when the kernel cannot yet tell (S-MODULE-11: "a call with a start and
/// no end being journaled unknown" after a crash).
fn an_unknown_end_is_for_an_earlier_lifes_start(_: &ModuleRun, s: &State) -> bool {
    !s.unknown_while_its_life_may_hear
}

/// MR-2. The spec takes the run's result only after its final outcome: in the journal, each take follows the run's `Ended`
/// (S-MODULE-11: the journal "stays in the actor's snapshots until the run's final outcome commits", and "its result goes to
/// the spec, which picks the move", S-MODULE-06). Read off the journal itself, so no ghost.
fn a_result_is_taken_only_after_the_final_outcome(_: &ModuleRun, s: &State) -> bool {
    s.journal.iter().enumerate().all(|(at, entry)| {
        !matches!(entry, Entry::Taken { .. }) || s.journal[..at].iter().any(|before| matches!(before, Entry::Ended(_)))
    })
}

/// MR-3. Once the run's final outcome is journaled, no request reaches the destination: a cancel "ends it failed and drops its
/// instance", and only a call "already sent ends unknown" (S-WORK-17); an owner's erasure ends the run failed, with its requests
/// sealed under that owner's key (S-MODULE-11, S-LOG-08).
fn nothing_is_sent_once_its_run_ended(_: &ModuleRun, s: &State) -> bool {
    !s.sent_after_its_run_ended
}

/// MR-4. Once its node has adopted a deploy that removed the destination, no request reaches it: "the authorizer deciding each of its
/// calls under the policy its node has adopted (S-DOOR-10), a removed destination answering refused" (S-EVOLVE-10). The authorizer is
/// what sends, so this reads every request received, a call journaled before the removal included.
fn nothing_is_sent_to_a_removed_destination(_: &ModuleRun, s: &State) -> bool {
    !s.sent_to_a_removed_destination
}

/// With nothing left to do, a run its move asked for has ended and its end has been taken or journaled refused.
fn every_run_ends_in_what_the_journal_says(m: &ModuleRun, s: &State) -> bool {
    !m.at_rest(s)
        || s.asked != Asked::Confirmed
        || (ModuleRun::final_of(s).is_some() && s.journal.iter().any(|entry| matches!(entry, Entry::Taken(_))))
}

/// The run's two ends, as the record sees them.
///
/// A move a crash lost before its commit was confirmed never happened, so no call went out for it (S-MODULE-11: "runs only after
/// the commit of the move that asked for it is confirmed"; its planted defect: "crash the holder so a call went out for a move that
/// never happened").
fn nothing_is_sent_for_a_move_that_never_happened(_: &ModuleRun, s: &State) -> bool {
    s.asked != Asked::Lost || s.sent.is_empty()
}

/// No request reaches the destination while the asking move's commit is not confirmed, whatever later happens to that commit.
fn nothing_is_sent_before_its_asking_commit_is_confirmed(_: &ModuleRun, s: &State) -> bool {
    !s.sent_before_its_ask_was_confirmed
}

/// The record is in its done move's status only when the run's result held an answer (S-MODULE-06: the first candidate whose
/// guard holds over the result).
fn the_done_move_only_from_an_answer(_: &ModuleRun, s: &State) -> bool {
    s.status != Status::Done || ModuleRun::final_of(s) == Some(Ended::Result { ok: true })
}

/// The record is in its failed move's status only when the run failed: its result says so, or it ended with none.
fn the_failed_move_only_from_a_run_that_failed(_: &ModuleRun, s: &State) -> bool {
    s.status != Status::Failed || matches!(ModuleRun::final_of(s), Some(Ended::Result { ok: false } | Ended::Failed))
}

/// A run's end is taken as one move at most: its done move or its failed move, never both, never twice. Two things keep it: the
/// handler takes an end once, and a second take finds the record out of the status that asked. No rule takes out the first, and
/// with only the second's taken out (`the_spec_takes_a_result_by_its_guard`) the first still keeps it, so only a plant that takes
/// out both shows it can fail (`a-second-take-with-its-guard-gone`).
fn a_run_takes_at_most_one_move(_: &ModuleRun, s: &State) -> bool {
    s.journal.iter().filter(|entry| matches!(entry, Entry::Taken(Took::Done | Took::FailedMove))).count() <= 1
}

/// With nothing left to do, a record whose asking move committed is out of the status that move left: in its done move's, its
/// failed move's, or moved on by a deadline. A run that has ended never leaves its record waiting for it.
fn a_run_its_move_started_ends_in_one_of_its_moves(m: &ModuleRun, s: &State) -> bool {
    !m.at_rest(s) || s.asked != Asked::Confirmed || s.status != Status::Waiting
}

pub fn all() -> Vec<Property<ModuleRun>> {
    vec![
        Property::always("no_request_went_without_its_start", no_request_went_without_its_start),
        Property::always("each_start_is_sent_at_most_once", each_start_is_sent_at_most_once),
        Property::always("a_destination_gets_one_request_per_place", a_destination_gets_one_request_per_place),
        Property::always("a_request_sent_is_what_its_start_holds", a_request_sent_is_what_its_start_holds),
        Property::always("a_run_asks_what_its_journal_says", a_run_asks_what_its_journal_says),
        Property::always("a_run_keeps_to_its_most_calls", a_run_keeps_to_its_most_calls),
        Property::always("each_call_holds_a_claim_of_its_own", each_call_holds_a_claim_of_its_own),
        Property::always("no_call_starts_after_its_run_ended", no_call_starts_after_its_run_ended),
        Property::always("a_run_has_one_final_outcome", a_run_has_one_final_outcome),
        Property::always("nothing_goes_to_a_removed_destination", nothing_goes_to_a_removed_destination),
        Property::always("a_late_outcome_moved_nothing", a_late_outcome_moved_nothing),
        Property::always("every_run_ends_in_what_the_journal_says", every_run_ends_in_what_the_journal_says),
        Property::always("an_unknown_end_is_for_an_earlier_lifes_start", an_unknown_end_is_for_an_earlier_lifes_start),
        Property::always("a_result_is_taken_only_after_the_final_outcome", a_result_is_taken_only_after_the_final_outcome),
        Property::always("nothing_is_sent_once_its_run_ended", nothing_is_sent_once_its_run_ended),
        Property::always("nothing_is_sent_to_a_removed_destination", nothing_is_sent_to_a_removed_destination),
        Property::always("nothing_is_sent_for_a_move_that_never_happened", nothing_is_sent_for_a_move_that_never_happened),
        Property::always("nothing_is_sent_before_its_asking_commit_is_confirmed", nothing_is_sent_before_its_asking_commit_is_confirmed),
        Property::always("the_done_move_only_from_an_answer", the_done_move_only_from_an_answer),
        Property::always("the_failed_move_only_from_a_run_that_failed", the_failed_move_only_from_a_run_that_failed),
        Property::always("a_run_takes_at_most_one_move", a_run_takes_at_most_one_move),
        Property::always("a_run_its_move_started_ends_in_one_of_its_moves", a_run_its_move_started_ends_in_one_of_its_moves),
        Property::sometimes("a_run_pages_through_two_calls", |_: &ModuleRun, s: &State| {
            s.sent.len() >= 2 && matches!(ModuleRun::final_of(s), Some(Ended::Result { .. }))
        }),
        Property::sometimes("a_run_past_its_most_calls_ends_failed", |_: &ModuleRun, s: &State| {
            s.journal.iter().filter(|entry| matches!(entry, Entry::End { reply: Reply::More, .. })).count() >= 2
                && ModuleRun::final_of(s) == Some(Ended::Failed)
        }),
        Property::sometimes("a_replay_is_handed_back_its_reply", |_: &ModuleRun, s: &State| {
            s.life > 0 && s.journal.iter().any(|entry| matches!(entry, Entry::End { reply: Reply::More, .. }))
        }),
        Property::sometimes("a_start_with_no_end_is_journaled_unknown", |_: &ModuleRun, s: &State| {
            s.journal.iter().any(|entry| matches!(entry, Entry::End { reply: Reply::Unknown, .. }))
        }),
        Property::sometimes("a_request_that_differs_ends_the_run", |m: &ModuleRun, s: &State| {
            m.size.drifting_module && s.drifted && ModuleRun::final_of(s) == Some(Ended::Failed)
        }),
        Property::sometimes("a_claim_refused_reaches_the_module", |_: &ModuleRun, s: &State| {
            s.journal.iter().any(|entry| matches!(entry, Entry::End { reply: Reply::Refused, .. }))
        }),
        Property::sometimes("a_cancel_leaves_a_call_already_sent", |_: &ModuleRun, s: &State| {
            s.journal.contains(&Entry::Cancelled) && !s.sent.is_empty()
        }),
        Property::sometimes("an_erasure_ends_the_run", |_: &ModuleRun, s: &State| {
            s.journal.contains(&Entry::OwnerErased) && ModuleRun::final_of(s) == Some(Ended::Failed)
        }),
        Property::sometimes("a_late_outcome_is_journaled_refused", |_: &ModuleRun, s: &State| {
            s.journal.contains(&Entry::MovedOn) && s.journal.contains(&Entry::Taken(Took::NoMove))
        }),
        // The new branches, each reached: a call journaled before a removal refused at its send, and one journaled before a
        // cancel or an erasure left unsent.
        Property::sometimes("a_call_journaled_before_a_removal_is_refused_at_its_send", |_: &ModuleRun, s: &State| {
            s.journal.iter().enumerate().any(|(at, entry)| {
                matches!(entry, Entry::End { place, reply: Reply::Refused } if s.journal[..at].iter().any(|before| matches!(before, Entry::Start { place: p, .. } if p == place)))
            })
        }),
        Property::sometimes("a_call_journaled_before_the_run_ended_stays_unsent", |_: &ModuleRun, s: &State| {
            ModuleRun::final_of(s) == Some(Ended::Failed)
                && s.journal.iter().any(|entry| matches!(entry, Entry::Cancelled | Entry::OwnerErased))
                && s.journal.iter().any(|entry| matches!(entry, Entry::Start { place, .. } if !s.sent.iter().any(|(p, _, _)| p == place)))
        }),
        // The run's two ends, each reached.
        Property::sometimes("a_run_ends_in_its_done_move", |_: &ModuleRun, s: &State| s.status == Status::Done),
        Property::sometimes("a_run_whose_result_says_it_failed_ends_in_its_failed_move", |_: &ModuleRun, s: &State| {
            s.status == Status::Failed && ModuleRun::final_of(s) == Some(Ended::Result { ok: false })
        }),
        Property::sometimes("a_run_with_no_result_ends_in_its_failed_move", |_: &ModuleRun, s: &State| {
            s.status == Status::Failed && ModuleRun::final_of(s) == Some(Ended::Failed)
        }),
        Property::sometimes("an_asking_move_lost_before_its_commit_was_confirmed", |_: &ModuleRun, s: &State| s.asked == Asked::Lost),
        Property::sometimes("a_run_a_crash_cut_ends_in_one_of_its_moves", |_: &ModuleRun, s: &State| {
            s.asked == Asked::Confirmed
                && matches!(s.status, Status::Done | Status::Failed)
                && s.journal.iter().any(|entry| matches!(entry, Entry::Start { life, .. } if *life < s.life))
        }),
    ]
}
