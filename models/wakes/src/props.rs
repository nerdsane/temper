//! What S-DOOR-14 promises of a wake, read off the logs, off what each node has in its memory, and off ghosts set at every
//! attempt that is decided, begun or sent, whatever rule let it through. `README.md` says which are pinned failing and why.

use crate::model::*;
use stateright::Property;

fn at_most_one_delivery_is_in_flight_per_wake(_: &Wakes, s: &State) -> bool {
    s.wakes.iter().all(|wake| wake.deliveries.len() <= 1)
}

/// The same, read off the nodes: no two of them have attempts of different deliveries of one wake that may still reach its
/// receiver.
fn no_two_deliveries_of_a_wake_are_under_way(_: &Wakes, s: &State) -> bool {
    (0..s.wakes.len()).all(|wake| {
        let mut under_way = s
            .nodes
            .iter()
            .filter_map(|node| node.attempts[wake])
            .filter(|attempt| matches!(attempt.stage, Stage::Begun | Stage::Decided(true) | Stage::Sent));
        let first = under_way.next();
        under_way.all(|attempt| Some(attempt.change) == first.map(|first| first.change))
    })
}

/// Read off the wake actor's log: each cursor is the last change its log holds an outcome of, or where the wake began.
fn the_cursor_is_at_the_last_journaled_outcome(_: &Wakes, s: &State) -> bool {
    s.wakes.iter().all(|wake| {
        let last = wake.ended.iter().rposition(Option::is_some).map_or(0, |at| at + 1);
        usize::from(wake.cursor) == last
    })
}

fn each_change_goes_out_under_one_webhook_id(_: &Wakes, s: &State) -> bool {
    !s.two_ids
}

fn nothing_is_sent_that_its_node_knows_may_not_be_read(_: &Wakes, s: &State) -> bool {
    !s.sent_past_what_its_node_adopted
}

fn nothing_is_sent_after_an_answered_taking(_: &Wakes, s: &State) -> bool {
    !s.sent_after_the_answer
}

/// No attempt is let through while the row the index holds for its record is one the wake's person may not read.
fn no_attempt_is_let_through_for_a_hidden_record(_: &Wakes, s: &State) -> bool {
    !s.let_through_a_hidden_record
}

fn no_attempt_begins_after_a_journaled_410(_: &Wakes, s: &State) -> bool {
    !s.begun_after_gone
}

fn nothing_is_sent_after_a_journaled_410(_: &Wakes, s: &State) -> bool {
    !s.sent_after_gone
}

fn no_two_nodes_run_rounds_at_once(_: &Wakes, s: &State) -> bool {
    s.nodes.iter().filter(|node| node.round.is_some()).count() <= 1
}

/// Of the rounds running, only one can still write to the wake actor's log.
fn no_two_rounds_run_in_the_current_epoch(_: &Wakes, s: &State) -> bool {
    let current = |node: &&Node| node.round.as_ref().is_some_and(|round| round.epoch == s.wake_epoch);
    s.nodes.iter().filter(current).count() <= 1
}

fn the_index_actor_writes_nothing_but_its_feeds(_: &Wakes, s: &State) -> bool {
    s.index_commits == s.fed
}

/// Liveness. `cycles` shows that no run goes on for good, so each ends at rest, and what holds at every rest holds in the end
/// of every fair run: each change a wake that is on has not passed, and its person may read, was delivered or ended in a final
/// failure, and none is left in flight.
fn every_readable_change_is_delivered_or_finally_failed(m: &Wakes, s: &State) -> bool {
    let done = |person: usize| {
        let wake = &s.wakes[person];
        !wake.on || (wake.deliveries.is_empty() && m.caught_up(s, person))
    };
    (s.fed == s.committed && (0..s.wakes.len()).all(done)) || !m.at_rest(s)
}

/// Liveness too: a node that waits to adopt until its decided sends have gone doesn't wait for good.
fn every_change_of_the_grants_is_answered(m: &Wakes, s: &State) -> bool {
    s.answered == s.grants || !m.at_rest(s)
}

fn ended(s: &State, outcome: Outcome) -> bool {
    s.wakes.iter().any(|wake| wake.ended.contains(&Some(outcome)))
}

fn a_delivery_is_sent_again_under_its_id(_: &Wakes, s: &State) -> bool {
    s.sent_again && ended(s, Outcome::Delivered)
}

fn a_change_is_dropped_at_its_send(_: &Wakes, s: &State) -> bool {
    ended(s, Outcome::Dropped)
}

fn a_410_turns_a_wake_off(_: &Wakes, s: &State) -> bool {
    ended(s, Outcome::Gone) && s.wakes.iter().any(|wake| !wake.on)
}

fn a_delivery_ends_unknown_at_its_bound(_: &Wakes, s: &State) -> bool {
    ended(s, Outcome::Unknown)
}

fn a_new_holder_settles_a_start_and_delivers(_: &Wakes, s: &State) -> bool {
    s.settled && ended(s, Outcome::Delivered)
}

/// The newer change was delivered, and the older one, whose row it took, never was.
fn a_newer_change_takes_an_older_ones_place(m: &Wakes, s: &State) -> bool {
    let passed = |wake: &Wake, change: u8| {
        let newer = m.newest(change, s.fed);
        newer != change
            && wake.ended[usize::from(change) - 1].is_none()
            && wake.ended[usize::from(newer) - 1] == Some(Outcome::Delivered)
    };
    s.wakes
        .iter()
        .any(|wake| (1..=s.fed).any(|change| passed(wake, change)))
}

fn one_person_is_sent_what_the_other_may_no_longer_read(_: &Wakes, s: &State) -> bool {
    s.wakes.len() == 2
        && s.answered == 1
        && (0..s.wakes[0].ended.len()).any(|change| {
            s.wakes[0].ended[change] == Some(Outcome::Dropped) && s.wakes[1].ended[change] == Some(Outcome::Delivered)
        })
}

/// Every node stopped with each change in the index and none in the wake actor's log, and each was delivered with no request.
fn all_is_delivered_after_every_node_restarts(_: &Wakes, s: &State) -> bool {
    s.dark
        && s.wakes
            .iter()
            .all(|wake| wake.ended.iter().all(|outcome| *outcome == Some(Outcome::Delivered)))
}

/// The receiver answered 410 and the node stopped before it journaled that, so the attempt ends unknown and goes out again.
fn a_410_lost_with_its_node_is_followed_by_a_send(_: &Wakes, s: &State) -> bool {
    s.sent_after_a_lost_gone
}

fn a_replaced_holder_still_sends_its_attempt(_: &Wakes, s: &State) -> bool {
    s.sent_by_a_replaced_holder
}

macro_rules! named {
    ($kind:ident: $($name:ident),* $(,)?) => {
        [$(Property::<Wakes>::$kind(stringify!($name), $name)),*]
    };
}

pub fn all() -> Vec<Property<Wakes>> {
    let mut all = Vec::from(named![always:
        at_most_one_delivery_is_in_flight_per_wake,
        no_two_deliveries_of_a_wake_are_under_way,
        the_cursor_is_at_the_last_journaled_outcome,
        each_change_goes_out_under_one_webhook_id,
        nothing_is_sent_that_its_node_knows_may_not_be_read,
        nothing_is_sent_after_an_answered_taking,
        no_attempt_is_let_through_for_a_hidden_record,
        no_attempt_begins_after_a_journaled_410,
        nothing_is_sent_after_a_journaled_410,
        no_two_nodes_run_rounds_at_once,
        no_two_rounds_run_in_the_current_epoch,
        the_index_actor_writes_nothing_but_its_feeds,
        every_readable_change_is_delivered_or_finally_failed,
        every_change_of_the_grants_is_answered,
    ]);
    all.extend(named![sometimes:
        a_delivery_is_sent_again_under_its_id,
        a_change_is_dropped_at_its_send,
        a_410_turns_a_wake_off,
        a_delivery_ends_unknown_at_its_bound,
        a_new_holder_settles_a_start_and_delivers,
        a_newer_change_takes_an_older_ones_place,
        one_person_is_sent_what_the_other_may_no_longer_read,
        all_is_delivered_after_every_node_restarts,
        a_410_lost_with_its_node_is_followed_by_a_send,
        a_replaced_holder_still_sends_its_attempt,
    ]);
    all
}
