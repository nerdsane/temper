//! What S-READ-05, S-READ-06 and S-DOOR-13 promise, read off what left and the ghosts each step sets as it hands it over.
//!
//! The last three properties and the last witness are stream-held's (S-1 to S-3). `no_client_misses_an_item_untold` is ../stream's,
//! kept: it reads the holder's cursor, which a holder that resumes from its own cursor keeps whole, so
//! `every_confirmed_item_reached_the_client_or_was_refused` is what reads what the client got.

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

/// S-1. With nothing left to do and the stream open, each confirmed item of each actor reached the client or was refused by the egress adapter
/// at its delivery (S-READ-06: each item is delivered "decided for that record when it is delivered", one actor's in its log order,
/// and a client that names a position hears what follows it). Read off what the client got, not the holder's cursor.
fn every_confirmed_item_reached_the_client_or_was_refused(m: &Stream, s: &State) -> bool {
    !m.at_rest(s)
        || s.client != Client::Open
        || (0..s.confirmed.len()).all(|i| {
            (0..s.confirmed[i]).all(|p| {
                let item = Item { actor: i as u8, position: p };
                s.delivered.contains(&item) || s.refused.contains(&item)
            })
        })
}

/// S-2. A wait's answer names a position the log has confirmed (S-WORK-04: a client waits "on a node-local task that hears each commit
/// the actor it holds confirms"; S-READ-06: "a wait's answer is decided at the position it returns"; S-LOG-02).
fn a_wait_returns_only_a_confirmed_position(_: &Stream, s: &State) -> bool {
    s.wait_answer.is_none_or(|(position, _)| position <= s.confirmed[0])
}

/// S-3. No preview leaves once its call's attempt has ended (S-DOOR-13: the egress adapter relays each delta as it comes and journals "the
/// attempt's end and one final decoded outcome"). The round left whether SPEC promises this to the lead; it holds here.
fn no_preview_after_its_call_ended(_: &Stream, s: &State) -> bool {
    !s.preview_after_the_end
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
        Property::always("every_confirmed_item_reached_the_client_or_was_refused", every_confirmed_item_reached_the_client_or_was_refused),
        Property::always("a_wait_returns_only_a_confirmed_position", a_wait_returns_only_a_confirmed_position),
        Property::always("no_preview_after_its_call_ended", no_preview_after_its_call_ended),
        Property::sometimes("an_item_is_refused_at_delivery", |_: &Stream, s: &State| {
            s.adopted
                && (0..s.seen.len()).any(|i| {
                    s.seen[i] as usize > s.delivered.iter().chain(s.wire.iter()).filter(|item| item.actor as usize == i).count()
                })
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
        Property::sometimes("a_break_loses_an_item_and_the_client_gets_it_again", |_: &Stream, s: &State| {
            s.lost_at_a_break && s.client == Client::Open && s.wire.is_empty() && (0..s.got.len()).all(|i| s.got[i] >= s.confirmed[i] && s.confirmed[i] > 0)
        }),
    ]
}
