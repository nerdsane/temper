//! What the node core's stepping keeps, read off the bucket's history, the replies, what is out and what each run started
//! from. The held copy adds NC-1's, read off what the bucket holds.

use crate::model::*;
use stateright::Property;

fn durable_count(s: &State, kind: Kind) -> usize {
    s.bucket.history.iter().filter(|k| **k == kind).count()
}

/// A node runs one handler of the actor at a time: of the runs out on a process, only one can still commit.
fn at_most_one_live_run_on_a_node(_: &NodeCore, s: &State) -> bool {
    s.nodes.iter().enumerate().all(|(n, x)| {
        let live = s
            .out
            .iter()
            .filter(|o| match o {
                Out::Run { node, boot, slot, .. } | Out::Commit { node, boot, slot, .. } => {
                    *node as usize == n && x.up && *boot == x.boot && *slot == x.slot
                }
                _ => false,
            })
            .count();
        live <= 1
    })
}

/// Every run starts from an instance whose memory is what its node's database holds.
fn a_run_starts_from_its_database(_: &NodeCore, s: &State) -> bool {
    !s.stale_start
}

/// A caller told Ok has its message's change in the bucket.
fn every_ok_reply_is_durable(_: &NodeCore, s: &State) -> bool {
    s.replies
        .iter()
        .enumerate()
        .all(|(m, replies)| !replies.contains(&Reply::Ok) || durable_count(s, Kind::Msg(m as u8)) >= 1)
}

/// Each change the bucket made durable followed the one before it.
fn no_durable_commit_is_lost(_: &NodeCore, s: &State) -> bool {
    !s.lost_update
}

/// No two nodes take in and run the actor's work at once.
fn at_most_one_node_serves(m: &NodeCore, s: &State) -> bool {
    (0..s.nodes.len() as u8).filter(|n| m.serving(s, *n)).count() <= 1
}

/// A message sent again after a refusal never takes effect twice.
fn each_message_takes_effect_at_most_once(_: &NodeCore, s: &State) -> bool {
    (0..s.sent.len() as u8).all(|m| durable_count(s, Kind::Msg(m)) <= 1)
}

fn each_arming_takes_effect_at_most_once(_: &NodeCore, s: &State) -> bool {
    durable_count(s, Kind::Fire) <= 1
}

fn no_timer_fires_before_its_time(_: &NodeCore, s: &State) -> bool {
    !s.early
}

/// NC-1. S-LOG-06: "a timer is delivered at least once while set"; S-WORK-02: an arming is live until it is "fired, cancelled or
/// replaced, so a move that leaves the timer alone never changes when it fires", and "the fire's check and its commit run in one
/// transaction that consumes the arming". So the bucket stops holding the arming only once a firing is durable there: read off
/// the bucket's database and the history of what its passing checks made durable, the truth a takeover restores from.
fn an_arming_leaves_the_bucket_only_with_its_firing(m: &NodeCore, s: &State) -> bool {
    !m.size.timer || s.bucket.durable.armed || durable_count(s, Kind::Fire) >= 1
}

/// With nothing left to do, every send has had its one reply: none is lost between the cores and their drivers.
fn at_rest_every_send_is_answered(m: &NodeCore, s: &State) -> bool {
    let answered = s.sent.iter().zip(&s.replies).all(|(sent, replies)| replies.len() == *sent as usize);
    answered || !m.at_rest(s)
}

pub fn all() -> Vec<Property<NodeCore>> {
    vec![
        Property::always("at_most_one_live_run_on_a_node", at_most_one_live_run_on_a_node),
        Property::always("a_run_starts_from_its_database", a_run_starts_from_its_database),
        Property::always("every_ok_reply_is_durable", every_ok_reply_is_durable),
        Property::always("no_durable_commit_is_lost", no_durable_commit_is_lost),
        Property::always("at_most_one_node_serves", at_most_one_node_serves),
        Property::always("each_message_takes_effect_at_most_once", each_message_takes_effect_at_most_once),
        Property::always("each_arming_takes_effect_at_most_once", each_arming_takes_effect_at_most_once),
        Property::always("no_timer_fires_before_its_time", no_timer_fires_before_its_time),
        Property::always("at_rest_every_send_is_answered", at_rest_every_send_is_answered),
        Property::always("an_arming_leaves_the_bucket_only_with_its_firing", an_arming_leaves_the_bucket_only_with_its_firing),
        Property::sometimes("a_message_is_answered_ok", |_: &NodeCore, s: &State| {
            s.replies.iter().any(|replies| replies.contains(&Reply::Ok))
        }),
        Property::sometimes("a_takeover_serves_the_actor", |m: &NodeCore, s: &State| {
            s.bucket.epoch >= 2 && (0..s.nodes.len() as u8).any(|n| m.serving(s, n) && s.nodes[n as usize].stage == Stage::Ready)
        }),
        Property::sometimes("a_message_refused_at_a_fence_is_sent_again_and_answered_ok", |_: &NodeCore, s: &State| {
            s.replies.iter().any(|replies| replies.len() >= 2 && replies[0] == Reply::Refused && replies.last() == Some(&Reply::Ok))
        }),
        Property::sometimes("a_failed_run_is_rebuilt_and_the_next_commits", |_: &NodeCore, s: &State| {
            (s.errors > 0 || s.commit_fails > 0) && !s.bucket.history.is_empty() && s.nodes.iter().any(|x| x.next_work >= 2)
        }),
        Property::sometimes("a_check_of_a_lost_lease_fails_and_its_reply_ends_unknown", |_: &NodeCore, s: &State| {
            s.replies.iter().any(|replies| replies.contains(&Reply::Unknown)) && s.bucket.epoch >= 2
        }),
        Property::sometimes("the_timer_fires_and_is_durable", |_: &NodeCore, s: &State| durable_count(s, Kind::Fire) == 1),
        Property::sometimes("a_node_serves_again_after_a_crash", |m: &NodeCore, s: &State| {
            s.crashes > 0 && s.nodes.iter().enumerate().any(|(n, x)| x.boot >= 2 && m.serving(s, n as u8))
        }),
    ]
}
