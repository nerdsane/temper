//! What S-READ-05, S-READ-06 and S-DOOR-13 promise, read off what left and the ghosts each step sets as it hands it over.

use crate::model::*;
use stateright::Property;

fn no_item_leaves_after_an_answered_revocation(_: &Stream, s: &State) -> bool {
    !s.item_after_the_answer
}

fn each_actors_items_come_in_its_log_order(_: &Stream, s: &State) -> bool {
    s.delivered.iter().enumerate().all(|(i, later)| {
        s.delivered[..i].iter().all(|earlier| earlier.actor != later.actor || earlier.position < later.position)
    })
}

fn no_item_is_delivered_before_it_is_confirmed(_: &Stream, s: &State) -> bool {
    !s.unconfirmed_delivered
}

/// With a stream open, each confirmed commit the egress adapter lets through has reached it, or the client was told it can't name a position.
fn no_client_misses_an_item_untold(m: &Stream, s: &State) -> bool {
    !s.told_nothing_of_a_gap
        && (!m.at_rest(s)
            || s.client != Client::Open
            || (0..s.seen.len()).all(|i| s.seen[i] >= s.confirmed[i]))
}

fn a_wait_answers_only_what_may_be_read_at_its_position(_: &Stream, s: &State) -> bool {
    !s.wait_decided_elsewhere
}

fn no_page_runs_past_its_decision(_: &Stream, s: &State) -> bool {
    !s.page_past_its_decision
}

fn no_page_goes_out_after_an_answered_revocation(_: &Stream, s: &State) -> bool {
    !s.page_after_the_answer
}

fn no_preview_leaves_after_an_answered_revocation(_: &Stream, s: &State) -> bool {
    !s.preview_after_the_answer
}

fn no_preview_leaves_from_a_node_that_cannot_reply(_: &Stream, s: &State) -> bool {
    !s.preview_with_no_holder
}

fn a_preview_commits_nothing(_: &Stream, s: &State) -> bool {
    s.preview_commits == 0
}

pub fn all() -> Vec<Property<Stream>> {
    vec![
        Property::always("no_item_leaves_after_an_answered_revocation", no_item_leaves_after_an_answered_revocation),
        Property::always("each_actors_items_come_in_its_log_order", each_actors_items_come_in_its_log_order),
        Property::always("no_item_is_delivered_before_it_is_confirmed", no_item_is_delivered_before_it_is_confirmed),
        Property::always("no_client_misses_an_item_untold", no_client_misses_an_item_untold),
        Property::always("a_wait_answers_only_what_may_be_read_at_its_position", a_wait_answers_only_what_may_be_read_at_its_position),
        Property::always("no_page_runs_past_its_decision", no_page_runs_past_its_decision),
        Property::always("no_page_goes_out_after_an_answered_revocation", no_page_goes_out_after_an_answered_revocation),
        Property::always("no_preview_leaves_after_an_answered_revocation", no_preview_leaves_after_an_answered_revocation),
        Property::always("no_preview_leaves_from_a_node_that_cannot_reply", no_preview_leaves_from_a_node_that_cannot_reply),
        Property::always("a_preview_commits_nothing", a_preview_commits_nothing),
        Property::sometimes("an_item_is_refused_at_delivery", |_: &Stream, s: &State| {
            s.adopted && (0..s.seen.len()).any(|i| s.seen[i] as usize > s.delivered.iter().filter(|item| item.actor as usize == i).count())
        }),
        Property::sometimes("two_actors_items_cross", |_: &Stream, s: &State| {
            s.delivered.windows(2).any(|pair| pair[0].actor != pair[1].actor)
        }),
        Property::sometimes("a_client_is_told_to_read_the_list_again", |_: &Stream, s: &State| s.client == Client::ToldToReadAgain),
        Property::sometimes("a_wait_answers_after_its_revocation_with_nothing", |_: &Stream, s: &State| {
            s.answered && matches!(s.wait_answer, Some((_, false)))
        }),
        Property::sometimes("a_preview_stops_at_a_lost_holder", |_: &Stream, s: &State| s.call_live && !s.holder_can_reply),
        Property::sometimes("a_later_page_is_read_after_a_commit", |_: &Stream, s: &State| {
            s.pages.len() >= 2 && s.pages[0].1 < s.pages[1].1
        }),
    ]
}
