#!/usr/bin/env -S python3 -I
"""The second plant round's plants on ../messages (../../plant-round-2/plants/on-host-messages.py), each aimed at this model,
run by the round's own harness (../../plant-round-2/plants.py) with the round's own judge for this model: each plant is the
same exact edit to a scratch copy of models/kernel/stateright/on-host, so no model's folder changes. RESULTS.md says what each
found. On a workspace, never on the laptop:

    python3 -I models/kernel/stateright/on-host/messages-held/plants.py [plant name ...]
    python3 -I models/kernel/stateright/on-host/messages-held/plants.py --list

PLANT_HARNESS names another copy of the harness, PLANT_ROUND another copy of the round's plants for ../messages.

A plant's text is the round's wherever this model's text is the same. Where this model changed the text a plant edits, the
plant makes the same change to the new text (REAIMED below), and its `aims` says so. The round's probe of MF-1 is this model's
own MU-1 now, so the probe's rows are not here and the plain plant reads MU-1. The plants of G-RECHECK and G-POS are run both
at the rule's definition and at its call, and by the rule's name (`--set G_RECHECK=out`, `--set G_POS=out`), since this model's
merges ask the step itself (MF-2); with G-POS out a part lands again and again, so those runs bound an area at MAX_AREA, and a
control shows the bound cuts nothing with G-POS in.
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
_spec, theirs = _load("plants_on_host_messages", os.environ.get("PLANT_ROUND", str(ROUND / "plants" / "on-host-messages.py")))
theirs.Plant = Plant
_spec.loader.exec_module(theirs)
judge = theirs.judge

S, SEARCH = "src/steps.rs", "src/search.rs"

# The round's texts this model changed, each with the text that says the same here.
REAIMED = {
    # G-POS: the round's line is one call of the rule's definition here; the plant edits the definition's arm.
    "when!(store.area(epoch).is_some_and(|area| area.records.len() == position as usize)); // G-POS":
        "            _ => area.is_some_and(|area| area.records.len() == position as usize),",
    # G-RECHECK out of Recheck: the round's line reads the rule's definition here.
    "        when!(store.epoch == local.epoch); // G-RECHECK\n        let area = store.area(local.epoch)?;":
        "        when!(self.recheck_finds_its_own_epoch(store, &local)); // G-RECHECK\n        let area = store.area(local.epoch)?;",
    # R13 and R18 (the round's controls with the merges out): each asks Recheck here too.
    "            if local.epoch != current && local.in_flight.is_some() {":
        "            if local.epoch != current && local.in_flight.is_some() && !let_through[node] {",
    "            if local.is_recovering_or_holder() && local.epoch < newest {":
        "            if local.is_recovering_or_holder() && local.epoch < newest && !let_through[node] {",
    "            forget_what_a_later_snap_cut_off(&mut next);":
        "            forget_what_a_later_snap_cut_off(self, &mut next);",
}
REPLACED_BY = {
    "when!(store.area(epoch).is_some()); // G-POS": "            _ => area.is_some(),",
    "            if false && local.epoch != current && local.in_flight.is_some() {":
        "            if false && local.epoch != current && local.in_flight.is_some() && !let_through[node] {",
    "            if false && local.is_recovering_or_holder() && local.epoch < newest {":
        "            if false && local.is_recovering_or_holder() && local.epoch < newest && !let_through[node] {",
}
# The probe of MF-1 is MU-1 here.
PROBE_TEXTS = {edit[1] for edit in theirs.PROBE_UNKNOWN}
MAX_AREA = "--set MAX_AREA=8"
WITH_A_BOUND = {"area-position-unchecked", "area-position-unchecked-r11-off", "control-o0-r11-filled-off"}


def aimed(p):
    edits, moved = [], []
    for file, text, replacement in p.edits:
        if text in PROBE_TEXTS:
            continue
        if text in REAIMED:
            moved.append(file)
            text, replacement = REAIMED[text], REPLACED_BY.get(replacement, replacement)
        edits.append((file, text, replacement))
    args = p.args + (f" {MAX_AREA}" if p.name.split("@")[0] in WITH_A_BOUND else "")
    aims = p.aims + (f" [re-aimed: the same edit to this model's text in {', '.join(sorted(set(moved)))}]" if moved else "")
    if p.name.split("@")[0] in WITH_A_BOUND:
        aims += " [MAX_AREA 8: with G-POS out a part lands without end]"
    return Plant(p.name.replace("+probe", ""), args, edits, aims)


DROPPED = {"probe-unknown-holds", "unknown-without-twice-the-skew+probe"}
PLANTS = []
for p in theirs.PLANTS:
    if p.name in DROPPED:
        continue
    if p.name == "unknown-without-twice-the-skew+probe@probe-U":
        p = Plant("unknown-without-twice-the-skew@MU-1", p.args.replace("--show=probe-U", "--show=MU-1"), p.edits, "shortest run of unknown-without-twice-the-skew to MU-1")
    PLANTS.append(aimed(p))

DFS = theirs.DFS
SLICE, O0, W0M1X = theirs.SLICE, theirs.O0, theirs.W0M1X
RECHECK_CALL = (S, "        when!(self.recheck_finds_its_own_epoch(store, &local)); // G-RECHECK\n        let area = store.area(local.epoch)?;",
                "        let area = store.area(local.epoch)?;")
RECHECK_DEFINITION = (S, "        !self.config.g_recheck || store.epoch == local.epoch\n", "        let _ = (store, local);\n        true\n")
G_POS_CALL = (S, "        when!(self.part_lands_at_its_position(store.area(epoch), position, &record)); // G-POS\n",
              "        when!(if matches!(record.operation, Operation::Snap(_)) { store.area(epoch).is_none() } else { store.area(epoch).is_some() }); // G-POS\n")
G_POS_DEFINITION = (S, "            _ => area.is_some_and(|area| area.records.len() == position as usize),", "            _ => area.is_some(),")

# This model's own: each rule MF-2 names, out at its definition, at its call and by its name, at the sizes the round used;
# the bound the G-POS runs need, with no plant; and MU-1's plant at the round's size with every kind of decision.
PLANTS += [
    Plant("control-slice-max-area", f"{SLICE} {MAX_AREA}", [], "no plant: reply-slice with MAX_AREA 8, which must cut nothing (the count of control-slice)"),
    Plant("control-o0-max-area", f"{O0} {MAX_AREA}", [], "no plant: reply-o0 with MAX_AREA 8, which must cut nothing (the count of control-o0)"),
    Plant("recheck-without-the-epoch-in-its-definition", SLICE, [RECHECK_DEFINITION],
          "rule out: G-RECHECK's definition lets every node through (S-CLUSTER-05), so Recheck confirms without reading the epoch record"),
    Plant("recheck-without-the-epoch-o0", O0, [RECHECK_CALL], "rule out: as recheck-without-the-epoch, at reply-o0, where the round caught it with the merges out"),
    Plant("recheck-without-the-epoch-in-its-definition-o0", O0, [RECHECK_DEFINITION], "rule out: as recheck-without-the-epoch-in-its-definition, at reply-o0"),
    Plant("rule-g-recheck-out-o0", f"{O0} --set G_RECHECK=out", [], "the rule out by its name: G_RECHECK=out (MF-2), at reply-o0"),
    Plant("area-position-unchecked-at-its-call-o0", f"{O0} {MAX_AREA}", [G_POS_CALL],
          "guard weakened at its call: StoreReceive takes a part at its area's end whatever position it names (G-POS), at reply-o0, MAX_AREA 8"),
    Plant("area-position-unchecked-o0", f"{O0} {MAX_AREA}", [G_POS_DEFINITION], "guard weakened: as area-position-unchecked, at reply-o0, MAX_AREA 8"),
    Plant("rule-g-pos-out-o0", f"{O0} --set G_POS=out {MAX_AREA}", [], "the rule out by its name: G_POS=out (MF-2), at reply-o0, MAX_AREA 8"),
    Plant("control-c3-max-area", f"{theirs.C3} {MAX_AREA}", [], "no plant: reply-c3 with MAX_AREA 8, which must cut nothing (the count of control-c3)"),
    Plant("area-position-unchecked-c3", f"{theirs.C3} {MAX_AREA}", [G_POS_DEFINITION],
          "guard weakened: as area-position-unchecked, at reply-c3, three messages and no fault, where a search with G-POS out can end"),
    Plant("rule-g-pos-out-c3", f"{theirs.C3} --set G_POS=out {MAX_AREA}", [], "the rule out by its name: G_POS=out (MF-2), at reply-c3, MAX_AREA 8"),
    Plant("unknown-without-twice-the-skew-w0m1", theirs.W0M1X.replace(" --set WITNESS=exact", ""), [(S, *theirs.END_UNKNOWN)],
          "as unknown-without-twice-the-skew, with the witness ghost out of the state's identity: MU-1's ghosts are in it always"),
]


def shortest(plant, show):
    base = next(p for p in PLANTS if p.name == plant)
    words = [w for w in base.args.split() if w not in ("--mode=dfs", "--sym") and not w.startswith("--threads")]
    return Plant(f"{plant}@{show}", " ".join(words) + f" --mode=shortest --show={show}", base.edits, f"shortest run of {plant} to {show}")


PLANTS += [shortest("recheck-without-the-epoch-o0", "M-4"), shortest("area-position-unchecked-o0", "M-1")]

if __name__ == "__main__":
    harness.STATERIGHT = HERE.parent
    harness.load = lambda model: sys.modules[__name__]
    sys.argv[1:1] = [HERE.name]
    harness.main()
