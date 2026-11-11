//! What decision 146 promises of a follow-on on the status its move leaves, read off the pager's log and its timer.

use crate::model::*;
use stateright::{Model, Property};

fn sent_by(s: &State, at: u8) -> Option<&Commit> {
    s.log.get(at as usize)
}

/// A move that, by the text, nudges the pager: a touch or a press that left it ringing.
fn nudges(commit: &Commit) -> bool {
    commit.action != Action::Nudge && follows(commit.action, commit.left).0
}

/// Every nudge is the delivery of a move that left the pager ringing, whatever the pager came to before it landed.
fn a_nudge_comes_only_of_a_move_that_left_it_ringing(_: &StatusLeft, s: &State) -> bool {
    s.log
        .iter()
        .filter(|commit| commit.action == Action::Nudge)
        .all(|nudge| nudge.caused_by.and_then(|at| sent_by(s, at)).is_some_and(nudges))
}

/// No move's nudge lands twice.
fn each_move_is_nudged_at_most_once(_: &StatusLeft, s: &State) -> bool {
    (0..s.log.len() as u8).all(|at| {
        s.log.iter().filter(|commit| commit.action == Action::Nudge && commit.caused_by == Some(at)).count() <= 1
    })
}

/// With nothing left to deliver, each move that left the pager ringing has had its nudge.
fn at_rest_each_move_that_left_it_ringing_was_nudged(m: &StatusLeft, s: &State) -> bool {
    !m.at_rest(s)
        || (0..s.log.len() as u8).filter(|at| nudges(&s.log[*at as usize])).all(|at| {
            s.log.iter().any(|commit| commit.action == Action::Nudge && commit.caused_by == Some(at))
        })
}

/// A silenced pager has no nag set: the press that silenced it ended it in the same commit.
fn a_silenced_pager_has_no_nag_set(_: &StatusLeft, s: &State) -> bool {
    s.status != Status::Silenced || s.armed.is_none()
}

pub fn all() -> Vec<Property<StatusLeft>> {
    vec![
        Property::always("a_nudge_comes_only_of_a_move_that_left_it_ringing", a_nudge_comes_only_of_a_move_that_left_it_ringing),
        Property::always("each_move_is_nudged_at_most_once", each_move_is_nudged_at_most_once),
        Property::always("at_rest_each_move_that_left_it_ringing_was_nudged", at_rest_each_move_that_left_it_ringing_was_nudged),
        Property::always("a_silenced_pager_has_no_nag_set", a_silenced_pager_has_no_nag_set),
        Property::sometimes("a_touch_from_quiet_sends_nothing", |_: &StatusLeft, s: &State| {
            s.log.iter().any(|commit| commit.action == Action::Touch && commit.left == Status::Quiet)
        }),
        Property::sometimes("the_pager_is_silenced_before_a_nudge_it_was_sent_lands", |m: &StatusLeft, s: &State| {
            s.status == Status::Silenced && !m.at_rest(s)
        }),
        Property::sometimes("a_ring_comes_before_a_touch_from_quiet_has_gone", |_: &StatusLeft, s: &State| {
            s.status == Status::Ringing
                && s.log.iter().enumerate().any(|(at, commit)| {
                    commit.action == Action::Touch
                        && commit.left == Status::Quiet
                        && s.log[at..].iter().any(|later| later.action == Action::Ring)
                })
        }),
        Property::sometimes("the_third_press_ends_the_nag", |_: &StatusLeft, s: &State| {
            s.log.iter().any(|commit| commit.action == Action::Press && commit.left == Status::Silenced)
        }),
        Property::sometimes("the_nag_fires", |_: &StatusLeft, s: &State| s.log.iter().any(|commit| commit.action == Action::Nag)),
        Property::sometimes("a_nudge_lands_after_its_holder_died", |_: &StatusLeft, s: &State| {
            s.crashes > 0 && s.log.iter().any(|commit| commit.action == Action::Nudge)
        }),
    ]
}
