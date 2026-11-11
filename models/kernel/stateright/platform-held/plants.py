#!/usr/bin/env -S python3 -I
"""The second plant round's plants on ../platform (../plant-round-2/plants/platform.py), each aimed at this model, run by the
round's own harness (../plant-round-2/plants.py): each plant is the same exact edit to a scratch copy of models/kernel/stateright, so
no model's folder changes, and each property that fails is searched again for its shortest run. RESULTS.md says what each found. On a
workspace, never on the laptop:

    python3 -I models/kernel/stateright/platform-held/plants.py [plant name ...]
    python3 -I models/kernel/stateright/platform-held/plants.py --list

PLANT_HARNESS names another copy of the harness.

Every plant's text is the round's and occurs once in this model too: what this model added sits beside the lines they edit. The
round's `+probe` rows and `probe-holds` are not here: each probe is a property of this model now, under the name RESULTS.md gives, so
the plain plant reads it. The plants after the round's are this model's own, aimed at what it added.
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
FORGETS_IDS = [(M, """                next.deletes += 1;
                next.tenants[tenant as usize].deleted = true;""", """                next.deletes += 1;
                next.tenants[tenant as usize].deleted = true;
                next.ids.clear();
                next.next_id = 0;""")]
RECORDS_LATE = [(M, "if s.first_start_records == 0 || !self.has(\"a_first_start_records_once\") {",
                 "if (s.first_start_records == 0 && s.boots == 1) || !self.has(\"a_first_start_records_once\") {")]
CAS_ONE_BEHIND = [(M, """                if read != t.vault_version {
                    if self.has("a_vault_key_is_written_by_compare_and_set") {""", """                if read + 1 < t.vault_version {
                    if self.has("a_vault_key_is_written_by_compare_and_set") {""")]

PLANTS = [
    Plant("control", "check --size=default", [], "no plant (the round's probe-holds: every probe is a property here)"),
    Plant("control-claims", "check --size=claims", [], "no plant"),
    Plant("control-rotation", "check --size=rotation", [], "no plant"),
    Plant("control-ids", "check --size=ids", [], "no plant"),
    Plant("control-boots", "check --size=boots", [], "no plant"),
    Plant("control-vault", "check --size=vault", [], "no plant"),
    Plant("control-bounds-lifted-claims", "check --size=claims --set TENANTS=3", [], "lift a bound: three tenants race for the pair"),
    Plant("control-bounds-lifted-rotation", "check --size=rotation --set NODES=3 --set ROTATIONS=2", [], "lift a bound: three nodes, two rotations"),
    Plant("a-delete-forgets-the-ids-it-gave", "check --size=ids", FORGETS_IDS,
          "message dropped: a delete forgets every id given, and the allocator starts again from what is live (S-TENANT-09: 'never reused ... no later tenant or app can take them', L2-010)"),
    Plant("the-first-start-records-nothing", "check --size=boots", RECORDS_LATE,
          "reorder: the platform issuer is recorded at the second start, not the first (S-CLUSTER-02: 'the one exception is a cluster's very first start')"),
    Plant("a-vault-write-accepts-a-read-one-behind", "check --size=vault", CAS_ONE_BEHIND,
          "guard weakened: compare-and-set accepts a read one version behind (S-DOOR-03: 'by compare-and-set')"),
    Plant("a-bound-tenant-abandons-and-releases-the-pair", "check --size=claims",
          [(M, """            Step::Abandon(tenant) => {
                let t = &s.tenants[tenant as usize];
                if t.bound || t.abandoned || !t.asked {""", """            Step::Abandon(tenant) => {
                let t = &s.tenants[tenant as usize];
                if t.abandoned || !t.asked {""")],
          "guard weakened: a tenant that has bound may still abandon, and its claim goes back (S-AUTH-02, S-COMMIT-04)"),
    Plant("a-restarted-node-forgets-its-adopted-key", "check --size=rotation",
          [(M, """                if s.adopted[node as usize][tenant as usize] >= newest {
                    return None;
                }""", """                if s.adopted[node as usize][tenant as usize] >= newest {
                    next.adopted[node as usize][tenant as usize] = 0;
                    return Some(next);
                }""")],
          "message dropped: a node that restarts forgets the key it adopted and decides under its first (S-POLICY-04, S-LOG-11)"),
    Plant("answer-checks-the-nodes-one-rotation-behind", "check --size=rotation --set ROTATIONS=2",
          [(M, "s.adopted.iter().any(|node| node[tenant as usize] < newest)", "s.adopted.iter().any(|node| node[tenant as usize] + 1 < newest)")],
          "bound off by one: a rotation is answered once every node has adopted the one before it (S-POLICY-04)"),
    Plant("a-rotation-answered-before-it-commits", "check --size=rotation --set ROTATIONS=2",
          [(M, "                next.tenants[tenant as usize].rotation_answered = Some(newest);",
            "                next.tenants[tenant as usize].rotation_answered = Some(newest + 1);")],
          "reorder: a rotation's answer names the next rotation, before that one commits (S-POLICY-04: answered once adopted)"),
    # This model's own, aimed at what it added: a delete that takes back only the newest id, which the allocator's list can't show.
    Plant("a-delete-gives-back-the-newest-id", "check --size=ids",
          [(M, """                next.deletes += 1;
                next.tenants[tenant as usize].deleted = true;""", """                next.deletes += 1;
                next.tenants[tenant as usize].deleted = true;
                if let Some(newest) = next.ids.pop() {
                    next.next_id = newest;
                }""")],
          "message dropped: a delete forgets the newest id it gave and hands it out again (S-TENANT-09, L2-010)"),
]

if __name__ == "__main__":
    harness.STATERIGHT = HERE.parent
    harness.load = lambda model: sys.modules[__name__]
    sys.argv[1:1] = [HERE.name]
    harness.main()
