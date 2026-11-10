#!/usr/bin/env -S python3 -I
"""The second plant round's plants on ../roll (../plant-round-2/plants/roll.py), each aimed at this model, run by the round's own
harness (../plant-round-2/plants.py): each plant is the same exact edit to a scratch copy of models/kernel/stateright, so no
model's folder changes, and each property that fails is searched again for its shortest run. RESULTS.md says what each found.
On a workspace, never on the laptop:

    python3 -I models/kernel/stateright/roll-held/plants.py [plant name ...]
    python3 -I models/kernel/stateright/roll-held/plants.py --list

PLANT_HARNESS names another copy of the harness.

Every round plant's text is the round's: what this model added sits beside the lines they edit. The round's `+probe` rows and
`probes-hold` are not here: each probe is a property of this model now, under the name RESULTS.md gives, so the plain plant reads
it, and `control-bounds-lifted` is the round's `probes-hold` size with them in. Three plants are not the round's: two take the
rule that a new node speaks the previous protocol out by roads its ghost doesn't watch, and one runs the round's
stop-drops-the-actor with this model's new guard on a move taken out too (`-unguarded`), so what catches it is the property.
"""
import importlib.util
import os
import sys
from pathlib import Path

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent
_where = os.environ.get("PLANT_HARNESS", str(HERE.parent / "plant-round-2" / "plants.py"))
_spec = importlib.util.spec_from_file_location("plant_round_2_harness", _where)
harness = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(harness)
Plant = harness.Plant

M = "src/model.rs"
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
MOVE_FROM_ANYWHERE = (M, "if !s.holder.is_some_and(|from| matches!(s.nodes[from as usize], Node::Running { .. })) {", "if false {")
SPEAKS = 'next.speaks_from[node as usize] = if self.has("a_node_speaks_the_previous_release") { 0 } else { 1 };'

PLANTS = [
    Plant("control", "check --size=default", [], "no plant"),
    Plant("control-rollback", "check --size=rollback", [], "no plant"),
    Plant("control-join", "check --size=join", [], "no plant"),
    Plant("control-bounds-lifted", "check --size=rollback --set NODES=4 --set ROLLBACKS=2 --set JOINERS=1", [], "lift a bound: four nodes, two rollbacks, a joiner (the round's probes-hold size)"),
    Plant("stop-drops-the-actor", "check --size=default", [STOP_DROPS],
          "guard weakened: stopping the holder drops the actor instead of refusing, and a later move takes it from nowhere (S-CLUSTER-01 'each stopped only once its actors have moved')"),
    Plant("stop-drops-the-actor-unguarded", "check --size=default", [STOP_DROPS, MOVE_FROM_ANYWHERE],
          "the same with this model's new guard on a move (only from the holder that runs) out, as on ../roll, so a later move takes the actor up from no holder"),
    Plant("join-without-reading-the-journal", "check --size=join", [JOIN_UNCHECKED],
          "guard weakened another way than the author's: the join's check of the platform log is skipped, and its ghost with it (S-CLUSTER-01, S-LOG-11 'joins only by a journaled move')"),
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
    # Not the round's: the rule a_node_speaks_the_previous_release taken out by roads the ghost could_not_talk doesn't watch.
    Plant("a-joiner-speaks-only-the-new-protocol", "check --size=join",
          [(M, """                next.nodes[node as usize] = Node::Running { release: 1 };
                """ + SPEAKS + """
            }
            Step::JournalJoin(node) => {""", """                next.nodes[node as usize] = Node::Running { release: 1 };
                next.speaks_from[node as usize] = 1;
            }
            Step::JournalJoin(node) => {""")],
          "rule out another way: a node that joins on the new release speaks only its own protocol while old nodes run (S-CLUSTER-01 'a versioned node protocol that a node of the previous release also speaks')"),
    Plant("a-restarted-node-speaks-only-the-new-protocol", "check --size=default",
          [(M, """                next.nodes[node as usize] = Node::Running { release: 1 };
                """ + SPEAKS + """
                // Whatever it held comes back with it.""", """                next.nodes[node as usize] = Node::Running { release: 1 };
                next.speaks_from[node as usize] = 1;
                // Whatever it held comes back with it.""")],
          "rule out another way: a node restarted on the new release speaks only its own protocol, the ghost's branch left as it is (S-CLUSTER-01)"),
]

if __name__ == "__main__":
    harness.STATERIGHT = HERE.parent
    harness.load = lambda model: sys.modules[__name__]
    sys.argv[1:1] = [HERE.name]
    harness.main()
