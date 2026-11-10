#!/usr/bin/env -S python3 -I
"""The second plant round's plants on ../erasure (../plant-round-2/plants/erasure.py), each aimed at this model, run by the
round's own harness (../plant-round-2/plants.py): each plant is the same exact edit to a scratch copy of
models/kernel/stateright, so no model's folder changes, and each property that fails is searched again for its shortest run.
RESULTS.md says what each found. On a workspace, never on the laptop:

    python3 -I models/kernel/stateright/erasure-held/plants.py [plant name ...]
    python3 -I models/kernel/stateright/erasure-held/plants.py --list

PLANT_HARNESS names another copy of the harness.

Every text below is the round's and occurs once in this model too. The round's `+probe` rows and its two no-plant probes aren't
here: each probe is a property of this model now, under the name RESULTS.md gives, so the plain plant reads it, and the no-plant
probes are the controls at the same sizes. What this model added for ER-1 is also run taken out again, as `<what>-as-in-erasure`.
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

ANSWER_BEFORE_JOURNAL = [(M, '                if !s.journaled && self.has("the_object_goes_before_the_answer") {',
                          '                if !s.object_deleted && self.has("the_object_goes_before_the_answer") {')]
LISTED_AT_THE_JOURNAL = [
    (M, '                next.object_deleted = true;\n                next.listed = self.has("a_deleted_key_goes_on_the_list");',
     '                next.object_deleted = true;'),
    (M, '                next.journaled = true;', '                next.journaled = true;\n                next.listed = self.has("a_deleted_key_goes_on_the_list");'),
]
# ../erasure's answer, which waits for no restored app.
NO_WAIT_FOR_THE_RESTORED = [(M, '                if self.has("the_answer_waits_for_a_restored_app") && s.restored && s.restored_with_the_key {',
                             '                if false && self.has("the_answer_waits_for_a_restored_app") && s.restored && s.restored_with_the_key {')]

PLANTS = [
    Plant("control", "check --size=default", [], "no plant"),
    Plant("control-loss", "check --size=loss", [], "no plant"),
    Plant("control-restore", "check --size=restore", [], "no plant"),
    Plant("control-bounds-lifted", "check --size=loss --set NODES=3 --set LOSSES=2", [],
          "lift a bound: three nodes, two lost; the round's probe-the-journal-holds, whose property is this model's"),
    Plant("control-bounds-lifted-restore", "check --size=restore --set NODES=2 --set LOSSES=1", [],
          "lift a bound: a restore beside two nodes and a loss; the round's probe-the-restore, whose property is this model's"),
    Plant("answer-before-the-journal", "check --size=default", ANSWER_BEFORE_JOURNAL,
          "reorder: the answer comes once the object is deleted, before the deletion is journaled (S-LOG-08's default: 'deletes the key's object, journals that, and only then answers')"),
    Plant("the-key-is-listed-at-the-journal", "check --size=restore", LISTED_AT_THE_JOURNAL,
          "reorder: the key goes on the destroyed-key list when the deletion is journaled, not when the object goes (S-LOG-04, S-LOG-12)"),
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
    # ER-1 as ../erasure has it, and the round's listing plant on top of it.
    Plant("the-answer-waits-for-no-restored-app-as-in-erasure", "check --size=restore", NO_WAIT_FOR_THE_RESTORED,
          "ER-1 as ../erasure has it: a restore between the commit and the listing keeps the key, and the answer comes anyway (S-LOG-08, S-LOG-12)"),
    Plant("the-key-is-listed-at-the-journal-as-in-erasure", "check --size=restore", LISTED_AT_THE_JOURNAL + NO_WAIT_FOR_THE_RESTORED,
          "the round's listing plant, on this model with ER-1's wait taken out, as the round ran it on ../erasure"),
    # Plants of this round's own, on what was added for ER-1.
    Plant("the-answer-waits-for-a-restored-app-only-once-it-is-listed", "check --size=restore",
          [(M, '                if self.has("the_answer_waits_for_a_restored_app") && s.restored && s.restored_with_the_key {',
            '                if self.has("the_answer_waits_for_a_restored_app") && s.restored && s.restored_with_the_key && !s.restored_before_the_listing {')],
          "guard weakened: the answer waits for a restored app only if it was restored after the listing, which is the window ER-1 needs it for (S-LOG-08's default)"),
]

if __name__ == "__main__":
    harness.STATERIGHT = HERE.parent
    harness.load = lambda model: sys.modules[__name__]
    sys.argv[1:1] = [HERE.name]
    harness.main()
