//! What S-MODULE-11 and its neighbours promise, read off the journal and what the destination received. `next_of` is the module's own
//! function of the journal, and no property reads it.
//!
//! The four properties after the author's are the second plant round's (MR-1 to MR-4). Three read a ghost `observe` sets from
//! what a step changed, whatever branch it took; the fourth reads the journal's order.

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
    let taken = s.journal.iter().position(|entry| *entry == Entry::Taken { as_a_move: true });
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

/// With nothing left to do, a run has ended and its end has been taken or journaled refused.
fn every_run_ends_in_what_the_journal_says(m: &ModuleRun, s: &State) -> bool {
    !m.at_rest(s)
        || (ModuleRun::final_of(s).is_some() && s.journal.iter().any(|entry| matches!(entry, Entry::Taken { .. })))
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
        Property::sometimes("a_run_pages_through_two_calls", |_: &ModuleRun, s: &State| {
            s.sent.len() >= 2 && ModuleRun::final_of(s) == Some(Ended::Result)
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
            s.journal.contains(&Entry::Taken { as_a_move: false })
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
    ]
}
