//! What S-CLUSTER-01 and S-EVOLVE-04 promise of a roll, read off the state. The held copy's three (RO-1, RO-2) read the state
//! too, not a ghost a rule's own branch sets.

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

/// RO-1. S-CLUSTER-01: the roll moves "each actor off a node before that node stops", so the actor is held at every step of it,
/// not only at rest.
fn the_actor_is_always_held(_: &Roll, s: &State) -> bool {
    s.holder.is_some()
}

/// RO-2. S-CLUSTER-01, S-LOG-11: "a node joins only by a move the cluster's platform log holds", so each node that is there is a
/// member of the platform log. Read off the nodes and the members, not off the join rule's ghost.
fn each_running_node_is_a_member(_: &Roll, s: &State) -> bool {
    s.nodes.iter().enumerate().all(|(i, node)| matches!(node, Node::Absent) || s.joined.contains(&(i as u8)))
}

/// RO-2's other half. S-CLUSTER-01: nodes talk "in a versioned node protocol that a node of the previous release also speaks",
/// so all through the roll any two nodes that run share a protocol version, read off what each speaks.
fn every_two_running_nodes_share_a_protocol(_: &Roll, s: &State) -> bool {
    let running: Vec<(u8, u8)> = s
        .nodes
        .iter()
        .enumerate()
        .filter_map(|(i, node)| match node {
            Node::Running { release } => Some((s.speaks_from[i], *release)),
            _ => None,
        })
        .collect();
    running.iter().all(|(from, to)| running.iter().all(|(other_from, other_to)| from.max(other_from) <= to.min(other_to)))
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
        Property::always("the_actor_is_always_held", the_actor_is_always_held),
        Property::always("each_running_node_is_a_member", each_running_node_is_a_member),
        Property::always("every_two_running_nodes_share_a_protocol", every_two_running_nodes_share_a_protocol),
        Property::sometimes("a_new_kind_is_written", |_: &Roll, s: &State| s.new_kind_written),
        Property::sometimes("the_old_and_the_new_run_side_by_side", |_: &Roll, s: &State| {
            s.nodes.iter().any(|node| matches!(node, Node::Running { release: 0 })) && s.nodes.iter().any(|node| matches!(node, Node::Running { release: 1 }))
        }),
        Property::sometimes("a_rollback_runs_before_a_new_kind", |_: &Roll, s: &State| s.rollbacks > 0 && !s.new_kind_written),
        Property::sometimes("a_node_joins", |m: &Roll, s: &State| m.size.joiners > 0 && s.nodes.last().is_some_and(|node| !matches!(node, Node::Absent))),
    ]
}
