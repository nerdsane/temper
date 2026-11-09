//! What S-CLUSTER-01 and S-EVOLVE-04 promise of a roll, read off the state.

use crate::model::*;
use stateright::Property;

/// The actor's holder is a node that runs.
fn no_node_stops_holding_an_actor(_: &Roll, s: &State) -> bool {
    s.holder.is_none_or(|holder| matches!(s.nodes[holder as usize], Node::Running { .. }))
}

fn at_most_one_node_is_down(_: &Roll, s: &State) -> bool {
    s.nodes.iter().filter(|node| matches!(node, Node::Stopped { .. })).count() <= 1
}

/// Once the log holds an entry of the new kind, no node on the old release runs, so none can come to hold what it can't read.
fn no_node_holds_what_it_cannot_read(_: &Roll, s: &State) -> bool {
    !s.new_kind_written || !s.nodes.iter().any(|node| matches!(node, Node::Running { release: 0 }))
}

fn every_two_running_nodes_can_talk(_: &Roll, s: &State) -> bool {
    !s.could_not_talk
}

fn no_older_release_starts_on_what_it_cannot_read(_: &Roll, s: &State) -> bool {
    !s.new_kind_written || !s.nodes.iter().any(|node| matches!(node, Node::Stopped { release: 0 }))
}

fn each_member_has_a_journaled_join(_: &Roll, s: &State) -> bool {
    !s.unjournaled_join
}

/// With nothing left to do, every node is on the new release, the actor is held by one of them, and nothing was lost.
fn at_rest_the_roll_has_finished(m: &Roll, s: &State) -> bool {
    !m.at_rest(s) || (s.nodes.iter().all(|node| matches!(node, Node::Running { release: 1 } | Node::Absent)) && s.holder.is_some())
}

pub fn all() -> Vec<Property<Roll>> {
    vec![
        Property::always("no_node_stops_holding_an_actor", no_node_stops_holding_an_actor),
        Property::always("at_most_one_node_is_down", at_most_one_node_is_down),
        Property::always("no_node_holds_what_it_cannot_read", no_node_holds_what_it_cannot_read),
        Property::always("every_two_running_nodes_can_talk", every_two_running_nodes_can_talk),
        Property::always("no_older_release_starts_on_what_it_cannot_read", no_older_release_starts_on_what_it_cannot_read),
        Property::always("each_member_has_a_journaled_join", each_member_has_a_journaled_join),
        Property::always("at_rest_the_roll_has_finished", at_rest_the_roll_has_finished),
        Property::sometimes("a_new_kind_is_written", |_: &Roll, s: &State| s.new_kind_written),
        Property::sometimes("the_old_and_the_new_run_side_by_side", |_: &Roll, s: &State| {
            s.nodes.iter().any(|node| matches!(node, Node::Running { release: 0 })) && s.nodes.iter().any(|node| matches!(node, Node::Running { release: 1 }))
        }),
        Property::sometimes("a_rollback_runs_before_a_new_kind", |_: &Roll, s: &State| s.rollbacks > 0 && !s.new_kind_written),
        Property::sometimes("a_node_joins", |m: &Roll, s: &State| m.size.joiners > 0 && s.nodes.last().is_some_and(|node| !matches!(node, Node::Absent))),
    ]
}
