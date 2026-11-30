"""erasure: S-LOG-08's default line and S-TENANT-09's delete, the answer across nodes, and a restore (S-LOG-12)."""

M = "src/model.rs"
P = "src/props.rs"
ANCHOR = '        Property::always("no_reply_holds_the_value_after_the_answer", no_reply_holds_the_value_after_the_answer),'

# Probes. A restored app that holds the key once the erasure is answered is a reader that returns the value after erasure,
# whenever the restore ran; and the answer comes only once the deletion is journaled.
RESTORE_PROBE = [(P, ANCHOR,
                  '        Property::always("probe_no_restored_app_holds_the_value_once_the_erasure_is_answered", |_: &Erasure, s: &State| {\n'
                  '            !(s.answered && s.restored && s.restored_with_the_key)\n'
                  '        }),\n' + ANCHOR)]
JOURNAL_PROBE = [(P, ANCHOR,
                  '        Property::always("probe_the_answer_comes_after_the_deletion_is_journaled", |_: &Erasure, s: &State| !s.answered || s.journaled),\n'
                  + ANCHOR)]

ANSWER_BEFORE_JOURNAL = [(M, '                if !s.journaled && self.has("the_object_goes_before_the_answer") {',
                          '                if !s.object_deleted && self.has("the_object_goes_before_the_answer") {')]

LISTED_AT_THE_JOURNAL = [
    (M, '                next.object_deleted = true;\n                next.listed = self.has("a_deleted_key_goes_on_the_list");',
     '                next.object_deleted = true;'),
    (M, '                next.journaled = true;', '                next.journaled = true;\n                next.listed = self.has("a_deleted_key_goes_on_the_list");'),
]

PLANTS = [
    Plant("control", "check --size=default", [], "no plant"),
    Plant("control-loss", "check --size=loss", [], "no plant"),
    Plant("control-restore", "check --size=restore", [], "no plant"),
    Plant("control-bounds-lifted", "check --size=loss --set NODES=3 --set LOSSES=2", [], "lift a bound: three nodes, two lost"),
    Plant("control-bounds-lifted-restore", "check --size=restore --set NODES=2 --set LOSSES=1", [], "lift a bound: a restore beside two nodes and a loss"),
    Plant("probe-the-journal-holds", "check --size=loss --set NODES=3 --set LOSSES=2", JOURNAL_PROBE,
          "no plant: the proposed journal property holds on the model as it stands"),
    Plant("probe-the-restore", "check --size=restore --set NODES=2 --set LOSSES=1", RESTORE_PROBE,
          "no plant: the proposed restore property, on the model as it stands"),
    Plant("answer-before-the-journal", "check --size=default", ANSWER_BEFORE_JOURNAL,
          "reorder: the answer comes once the object is deleted, before the deletion is journaled (S-LOG-08's default: 'deletes the key's object, journals that, and only then answers')"),
    Plant("answer-before-the-journal+probe", "check --size=default", ANSWER_BEFORE_JOURNAL + JOURNAL_PROBE, "the same, with the probe"),
    Plant("the-key-is-listed-at-the-journal", "check --size=restore", LISTED_AT_THE_JOURNAL,
          "reorder: the key goes on the destroyed-key list when the deletion is journaled, not when the object goes (S-LOG-04, S-LOG-12)"),
    Plant("the-key-is-listed-at-the-journal+probe", "check --size=restore", LISTED_AT_THE_JOURNAL + RESTORE_PROBE, "the same, with the probe"),
    Plant("answer-waits-only-for-reads-on-their-way", "check --size=default",
          [(M, "s.nodes.iter().any(|node| !node.lost && node.holds_the_key)", "s.nodes.iter().any(|node| !node.lost && node.read_on_its_way)")],
          "guard weakened: the answer waits only for nodes with a read on its way, not every node that holds the key (S-LOG-08's default)"),
    Plant("a-node-serves-a-value-it-kept", "check --size=default",
          [(M, "                if !held.holds_the_key || held.read_on_its_way || held.lost {",
            "                if held.read_on_its_way || held.lost {")],
          "guard weakened: a node decides a read with a value it decrypted and kept after its key went (S-LOG-08, 'no reader returns those values')"),
    Plant("a-lost-lease-comes-back", "check --size=loss",
          [(M, "    Lose(u8),\n    DeleteTheObject,", "    Lose(u8),\n    Regain(u8),\n    DeleteTheObject,"),
           (M, "Step::Drop(node), Step::Lose(node)]);", "Step::Drop(node), Step::Lose(node), Step::Regain(node)]);"),
           (M, "            Step::DeleteTheObject => {\n                if !s.committed || s.object_deleted {",
            "            Step::Regain(node) => {\n                if !s.nodes[node as usize].lost {\n                    return None;\n                }\n"
            "                next.nodes[node as usize].lost = false;\n            }\n"
            "            Step::DeleteTheObject => {\n                if !s.committed || s.object_deleted {")],
          "bound lifted: a node whose lease lapsed gets it back as it was, key and read on its way kept (S-CLUSTER-01, S-POLICY-04 'a lease comes back only caught up')"),
    Plant("the-restore-reads-the-list-in-its-copy", "check --size=restore",
          [(M, "next.restored_with_the_key = !(s.listed && self.has(\"a_restore_destroys_each_listed_key_first\"));",
            "next.restored_with_the_key = !(s.listed && !s.copy_taken_before && self.has(\"a_restore_destroys_each_listed_key_first\"));")],
          "message dropped: the restore reads the destroyed-key list in its copy, taken before the erasure, not the list as it stands (S-LOG-08, S-LOG-12)"),
    Plant("a-copy-after-the-commit", "check --size=restore",
          [(M, "                if s.copy_taken_before || s.committed {", "                if s.copy_taken_before || s.object_deleted {")],
          "bound lifted: a copy may be taken after the erasure commits, while the key's object still stands (S-LOG-12)"),
    Plant("load-after-the-commit-while-the-object-stands", "check --size=default",
          [(M, "                if s.committed && self.has(\"a_node_with_no_key_loads_it_only_while_it_stands\") {\n                    return None;\n                }\n",
            "")],
          "guard weakened: a node loads the key after the erasure committed, so long as its object stands (S-LOG-08, the barrier)"),
]
