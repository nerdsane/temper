#!/usr/bin/env -S python3 -I
"""The second plant round's plants on ../claims (../../plant-round-2/plants/on-host-claims.py), each aimed at this model, run
by the round's own harness (../../plant-round-2/plants.py) with the round's own judge for this model: each plant is the same
exact edit to a scratch copy of models/kernel/stateright/on-host, so no model's folder changes. RESULTS.md says what each found.
On a workspace, never on the laptop:

    python3 -I models/kernel/stateright/on-host/claims-held/plants.py [plant name ...]
    python3 -I models/kernel/stateright/on-host/claims-held/plants.py --list

PLANT_HARNESS names another copy of the harness, PLANT_ROUND another copy of the round's plants for ../claims.

Every plant's text is the round's: this model added lines beside the ones the plants edit and changed none of them. The round's
probe of CL-1 is this model's own U-5 now, so the probe's rows are not here and the plain plant reads U-5. The plants of the two
guards CL-2 and CL-3 name run at the sizes the round ran them, and beside them at two steals with no reload, a size this file
adds to see whether a search there ends.
"""
import importlib.util
import os
import sys
from pathlib import Path

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent
ROUND = HERE.parent.parent / "plant-round-2"


def _load(name, where):
    spec = importlib.util.spec_from_file_location(name, where)
    module = importlib.util.module_from_spec(spec)
    sys.modules[name] = module
    return spec, module


_spec, harness = _load("plant_round_2_harness", os.environ.get("PLANT_HARNESS", str(ROUND / "plants.py")))
_spec.loader.exec_module(harness)
Plant = harness.Plant
_spec, theirs = _load("plants_on_host_claims", os.environ.get("PLANT_ROUND", str(ROUND / "plants" / "on-host-claims.py")))
theirs.Plant = Plant
_spec.loader.exec_module(theirs)
judge = theirs.judge

PROBE_TEXTS = {edit[1] for edit in theirs.U5}
PLANTS = []
for p in theirs.PLANTS:
    if p.name.startswith("probe-holds-"):
        continue
    edits = [edit for edit in p.edits if edit[1] not in PROBE_TEXTS]
    PLANTS.append(Plant(p.name.replace("+probe", "-reads-u5"), p.args, edits, p.aims.replace("with the proposed U-5 added", "which this model's U-5 reads")))

TWO_STEALS = "--size=reply-slice --set CRASHES=0 --set DROPS=0 --set STEALS=2 --set RELOADS=0 --mode=dfs --sym --threads=4 --time=1100"
PLANTS += [
    Plant("control-slice-two-steals-no-reload", f"check {TWO_STEALS}", [], "no plant: two claimers with two steals and no reload, to see whether the search ends"),
    Plant("grant-answers-taken-from-a-stale-view-two-steals-no-reload", f"check {TWO_STEALS} --until-failure", [theirs.STALE],
          "as grant-answers-taken-from-a-stale-view, with two steals and no reload, by a search that ends at its first failure"),
    Plant("claim-id-without-its-position-slice", theirs.SLICE, [theirs.POS],
          "as claim-id-without-its-position, at reply-slice C0D0, where a takeover of reg can end an attempt"),
]

# Every edit here is to src/model.rs unless it names its file.
for p in PLANTS:
    p.edits = [e if len(e) == 3 else (theirs.M, *e) for e in p.edits]

if __name__ == "__main__":
    harness.STATERIGHT = HERE.parent
    harness.load = lambda model: sys.modules[__name__]
    sys.argv[1:1] = [HERE.name]
    harness.main()
