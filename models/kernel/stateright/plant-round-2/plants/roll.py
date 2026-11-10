"""roll: S-CLUSTER-01's roll (one node at a time, each stopped only with its actors moved, a join by a journaled move) and S-EVOLVE-04."""

M = "src/model.rs"
P = "src/props.rs"
PROBE_AT = '        Property::always("at_rest_the_roll_has_finished", at_rest_the_roll_has_finished),\n'


def probe(name, body):
    return (P, PROBE_AT, PROBE_AT + f'        Property::always("{name}", |_: &Roll, s: &State| {body}),\n')


HELD = probe("probe_the_actor_is_always_held", "s.holder.is_some()")
MEMBER = probe("probe_each_running_node_is_a_member", "s.nodes.iter().enumerate().all(|(i, n)| matches!(n, Node::Absent) || s.joined.contains(&(i as u8)))")
STOP_DROPS = (M, """                if s.holder == Some(node) {
                    if self.has("a_node_stops_only_with_its_actors_moved") {
                        return None;
                    }
                }""", """                if s.holder == Some(node) {
                    if self.has("a_node_stops_only_with_its_actors_moved") {
                        next.holder = None;
                    }
                }""")
JOIN_UNCHECKED = (M, """                if !s.joined.contains(&node) {
                    if self.has("a_node_joins_by_a_journaled_move") {""", """                if false && !s.joined.contains(&node) {
                    if self.has("a_node_joins_by_a_journaled_move") {""")

PLANTS = [
    Plant("control", "check --size=default", [], "no plant"),
    Plant("control-rollback", "check --size=rollback", [], "no plant"),
    Plant("control-join", "check --size=join", [], "no plant"),
    Plant("control-bounds-lifted", "check --size=rollback --set NODES=4 --set ROLLBACKS=2 --set JOINERS=1", [], "lift a bound: four nodes, two rollbacks, a joiner"),
    Plant("probes-hold", "check --size=rollback --set NODES=4 --set ROLLBACKS=2 --set JOINERS=1", [HELD, MEMBER], "no plant, the two probes added: they hold"),
    Plant("stop-drops-the-actor", "check --size=default", [STOP_DROPS],
          "guard weakened: stopping the holder drops the actor instead of refusing, and a later move takes it from nowhere (S-CLUSTER-01 'each stopped only once its actors have moved')"),
    Plant("stop-drops-the-actor+probe", "check --size=default", [STOP_DROPS, HELD], "the same, with the probe"),
    Plant("join-without-reading-the-journal", "check --size=join", [JOIN_UNCHECKED],
          "guard weakened another way than the author's: the join's check of the platform log is skipped, and its ghost with it (S-CLUSTER-01, S-LOG-11 'joins only by a journaled move')"),
    Plant("join-without-reading-the-journal+probe", "check --size=join", [JOIN_UNCHECKED, MEMBER], "the same, with the probe"),
    Plant("a-joiner-starts-on-the-old-release", "check --size=join",
          [(M, """                    next.unjournaled_join = true;
                }
                next.nodes[node as usize] = Node::Running { release: 1 };""", """                    next.unjournaled_join = true;
                }
                next.nodes[node as usize] = Node::Running { release: 0 };""")],
          "rule out: a node joins on the previous release while the new kind may already be written (S-EVOLVE-04)"),
    Plant("move-onto-a-stopped-node", "check --size=default",
          [(M, "if !matches!(s.nodes[node as usize], Node::Running { .. }) || s.holder == Some(node) {", "if s.holder == Some(node) {")],
          "guard weakened: the actor may move onto a node that is stopped (S-CLUSTER-01)"),
    Plant("new-kind-counts-a-stopped-node-as-reading", "check --size=default",
          [(M, "let all_can_read = s.nodes.iter().all(|one| matches!(one, Node::Absent | Node::Running { release: 1 }));",
            "let all_can_read = s.nodes.iter().all(|one| matches!(one, Node::Absent | Node::Running { release: 1 } | Node::Stopped { .. }));")],
          "guard weakened: a stopped node counts as able to read the new kind, as if it must come back new (S-EVOLVE-04)"),
    Plant("new-kind-counts-a-stopped-node-as-reading-rollback", "check --size=rollback",
          [(M, "let all_can_read = s.nodes.iter().all(|one| matches!(one, Node::Absent | Node::Running { release: 1 }));",
            "let all_can_read = s.nodes.iter().all(|one| matches!(one, Node::Absent | Node::Running { release: 1 } | Node::Stopped { .. }));")],
          "the same, at the size with a rollback"),
    Plant("rollback-ignores-one-at-a-time", "check --size=rollback",
          [(M, """                if s.nodes.iter().any(|one| matches!(one, Node::Stopped { .. })) && self.has("one_node_at_a_time") {
                    return None;
                }
                if s.holder == Some(node) && self.has("a_node_stops_only_with_its_actors_moved") {""", """                if s.holder == Some(node) && self.has("a_node_stops_only_with_its_actors_moved") {""")],
          "guard weakened: a rollback stops a node while another is down (S-CLUSTER-01 'one node at a time')"),
    Plant("rollback-of-the-holder", "check --size=rollback",
          [(M, """                if s.holder == Some(node) && self.has("a_node_stops_only_with_its_actors_moved") {
                    return None;
                }
                next.rollbacks += 1;""", """                next.rollbacks += 1;""")],
          "guard weakened: a rollback stops the node that holds the actor"),
    Plant("rollback-after-the-new-kind-by-one", "check --size=rollback --set ROLLBACKS=2",
          [(M, "if s.new_kind_written && self.has(\"going_back_ends_with_a_new_kind\") {", "if s.new_kind_written && s.rollbacks >= 1 && self.has(\"going_back_ends_with_a_new_kind\") {")],
          "bound: the way back closes only after a first rollback, so a first one may follow the new kind (S-EVOLVE-04)"),
]
