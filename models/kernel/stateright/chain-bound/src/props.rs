//! What S-WORK-16 promises, read by walking each commit's causes back, and never by reading the count it stored.

use crate::model::*;
use stateright::Property;

/// How many follow-ons this commit is from where its chain last started again, walked from its causes.
fn steps_since_a_call_went(s: &State, at: usize) -> u8 {
    let mut steps = 0;
    let mut here = s.history[at];
    loop {
        match here.why {
            Why::Root | Why::Sent(_) | Why::TimerLater(_) => return steps,
            Why::Message(parent) | Why::TimerNow(parent) | Why::RefusedByTheDoor(parent) => {
                steps += 1;
                here = s.history[parent as usize];
            }
        }
    }
}

/// No move commits as a move past the bound since a call the door sent: what is past the bound is refused.
fn no_chain_passes_the_bound_between_outside_calls(m: &ChainBound, s: &State) -> bool {
    (0..s.history.len()).all(|at| s.history[at].refused || steps_since_a_call_went(s, at) <= m.size.bound)
}

/// A follow-on past the bound has a journaled refusal with its cause. It is never dropped.
fn no_follow_on_ends_with_nothing_journaled(_: &ChainBound, s: &State) -> bool {
    !s.dropped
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
        Property::sometimes("a_call_the_door_refused_counts_on", |_: &ChainBound, s: &State| {
            s.history.iter().any(|one| matches!(one.why, Why::RefusedByTheDoor(_)) && one.count > 0)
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
