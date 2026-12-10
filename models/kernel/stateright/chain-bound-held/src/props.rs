//! What S-WORK-16 promises, read by walking each commit's causes back, and never by reading the count it stored. The held
//! copy's three properties (CB-1 to CB-3 of the second plant round) read the history, what each commit made, what is on its way
//! and what the receivers decided, and no ghost.

use crate::model::*;
use stateright::Property;

/// How many follow-ons this commit is from where its chain last started again, walked from its causes.
fn steps_since_a_call_went(s: &State, at: usize) -> u8 {
    let mut steps = 0;
    let mut here = s.history[at];
    loop {
        match here.why {
            Why::Root | Why::Sent(_) | Why::TimerLater(_) => return steps,
            Why::Message(parent) | Why::TimerNow(parent) | Why::RefusedByEgress(parent) => {
                steps += 1;
                here = s.history[parent as usize];
            }
        }
    }
}

/// No move commits as a move past the bound since a call the egress adapter sent: what is past the bound is refused.
fn no_chain_passes_the_bound_between_outside_calls(m: &ChainBound, s: &State) -> bool {
    (0..s.history.len()).all(|at| s.history[at].refused || steps_since_a_call_went(s, at) <= m.size.bound)
}

/// A follow-on past the bound has a journaled refusal with its cause. It is never dropped.
fn no_follow_on_ends_with_nothing_journaled(_: &ChainBound, s: &State) -> bool {
    !s.dropped
}

/// CB-1. S-WORK-16: the chain and fan-out "stay within a stated kernel bound", and "the follow-on past the bound is refused":
/// a refused commit is more than the bound from where its chain last started again, by the same walk of causes, so a kernel
/// that refuses within the bound fails here as one that lets a follow-on pass it fails the property above.
fn nothing_within_the_bound_is_refused(m: &ChainBound, s: &State) -> bool {
    (0..s.history.len()).all(|at| !s.history[at].refused || steps_since_a_call_went(s, at) > m.size.bound)
}

/// What a follow-on of a kind made from its commit is, as the one on its way says it (a call is sent or refused by the egress adapter).
fn whys_of(parent: u8, kind: Next) -> [Why; 2] {
    match kind {
        Next::Message => [Why::Message(parent); 2],
        Next::TimerNow => [Why::TimerNow(parent); 2],
        Next::TimerLater => [Why::TimerLater(parent); 2],
        Next::Call => [Why::Sent(parent), Why::RefusedByEgress(parent)],
    }
}

/// CB-2. S-WORK-16: the follow-on past the bound "is refused, journaled with its cause and fed to its declared path"; S-WORK-09:
/// every follow-on "ends in a typed outcome journaled with its cause ... and is never dropped". Read from the state, not from the
/// ghost the rule's own branch sets: each follow-on a receiver decided has its commit in the history (a move or its refusal),
/// and each follow-on a commit made is on its way or has its commit in the history. The history is what is committed; the
/// receiver's dedup index is only what it remembers deciding, so it is read only as a claim the history must bear out. (A copy
/// lost on the wire is `messages`' to keep; this is what tells a follow-on lost from one refused, here.)
fn each_follow_on_made_is_on_its_way_or_committed(_: &ChainBound, s: &State) -> bool {
    let committed = |why: &Why| s.history.iter().any(|commit| commit.why == *why);
    s.decided.iter().all(committed)
        && s.made.iter().all(|(parent, kind)| whys_of(*parent, *kind).iter().any(|why| s.on_their_way.contains(why) || committed(why)))
}

/// CB-3. S-WORK-16: "the follow-on past the bound is refused": a refused commit is not a move, so nothing on its way came from
/// it and no commit names it as its cause. (If Sesh reads "fed to its declared path" as the refusal making a follow-on of its
/// own, that path's commit carries the refused one's count, and this property says so instead.)
fn a_refused_commit_causes_nothing(_: &ChainBound, s: &State) -> bool {
    s.made.iter().all(|(parent, _)| !s.history[*parent as usize].refused)
        && s.history.iter().all(|commit| commit.why.parent().is_none_or(|parent| !s.history[parent as usize].refused))
}

/// One move's follow-ons stay within the fan-out.
fn no_move_passes_the_fan_out(m: &ChainBound, s: &State) -> bool {
    (0..s.history.len() as u8).all(|parent| s.made.iter().filter(|(p, _)| *p == parent).count() <= m.size.fan_out as usize)
}

/// A key commits once, whatever comes twice.
fn each_follow_on_is_decided_once(_: &ChainBound, s: &State) -> bool {
    s.history.iter().enumerate().all(|(i, one)| s.history[..i].iter().all(|earlier| earlier.why != one.why))
}

pub fn all() -> Vec<Property<ChainBound>> {
    vec![
        Property::always("no_chain_passes_the_bound_between_outside_calls", no_chain_passes_the_bound_between_outside_calls),
        Property::always("no_follow_on_ends_with_nothing_journaled", no_follow_on_ends_with_nothing_journaled),
        Property::always("no_move_passes_the_fan_out", no_move_passes_the_fan_out),
        Property::always("each_follow_on_is_decided_once", each_follow_on_is_decided_once),
        Property::always("nothing_within_the_bound_is_refused", nothing_within_the_bound_is_refused),
        Property::always("each_follow_on_made_is_on_its_way_or_committed", each_follow_on_made_is_on_its_way_or_committed),
        Property::always("a_refused_commit_causes_nothing", a_refused_commit_causes_nothing),
        Property::sometimes("a_chain_is_cut_at_the_bound", |_: &ChainBound, s: &State| s.history.iter().any(|one| one.refused)),
        Property::sometimes("a_chain_of_sent_calls_runs_past_the_bound", |m: &ChainBound, s: &State| {
            // Depth from the root, with no refusal on the way, longer than the bound.
            (0..s.history.len()).any(|at| {
                let (mut depth, mut here) = (0, s.history[at]);
                while let Some(parent) = here.why.parent() {
                    if here.refused {
                        return false;
                    }
                    depth += 1;
                    here = s.history[parent as usize];
                }
                depth > m.size.bound + 1
            })
        }),
        Property::sometimes("a_refused_egress_call_counts_on", |_: &ChainBound, s: &State| {
            s.history.iter().any(|one| matches!(one.why, Why::RefusedByEgress(_)) && one.count > 0)
        }),
        Property::sometimes("a_later_fire_starts_again", |_: &ChainBound, s: &State| {
            s.history.iter().any(|one| matches!(one.why, Why::TimerLater(parent) if s.history[parent as usize].count > 0) && one.count == 0)
        }),
        Property::sometimes("a_fire_for_now_counts_on", |_: &ChainBound, s: &State| {
            s.history.iter().any(|one| matches!(one.why, Why::TimerNow(_)) && one.count > 0)
        }),
        Property::sometimes("a_copy_comes_after_it_was_decided", |_: &ChainBound, s: &State| {
            s.on_their_way.iter().any(|one| s.decided.contains(one))
        }),
    ]
}
