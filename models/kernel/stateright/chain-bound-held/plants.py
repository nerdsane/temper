#!/usr/bin/env -S python3 -I
"""The second plant round's plants on chain-bound (../plant-round-2/plants/chain-bound.py), each aimed at this model, run by
the round's own harness (../plant-round-2/plants.py): each plant is the same exact edit to a scratch copy of
models/kernel/stateright, so no model's folder changes, and each property that fails is searched again for its shortest run.
RESULTS.md says what each found. On a workspace, never on the laptop:

    python3 -I models/kernel/stateright/chain-bound-held/plants.py [plant name ...]
    python3 -I models/kernel/stateright/chain-bound-held/plants.py --list

PLANT_HARNESS names another copy of the harness.

A plant's text is the round's where this model's text is the same. Where this model changed the text a plant edits (it named
two guards as rules, so each has a race), the plant makes the same change to the new text, and its `aims` says so. The
round's `+probe` rows and `probe-...-holds` rows are not here: each probe is a property of this model now, under the name
README.md gives, so the plain plant reads it and the control shows it holds.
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
REFUSED = '        let refused = count > self.size.bound || (count == self.size.bound && !self.has("only_past_the_bound_is_refused"));'
REFUSED_PARENT = '                if !s.history[parent as usize].refused || !self.has("a_refused_commit_makes_nothing") {'
SILENT = (M, "                    Some(commit) => next.history.push(commit),",
          "                    Some(commit) => {\n                        if !commit.refused {\n                            next.history.push(commit);\n                        }\n                    }")
LOST = (M, "                next.on_their_way.push(s.on_their_way[i]);", "                next.on_their_way.remove(i);")
EGRESS_FAN = (M, "                if !self.may_make(s, parent, Next::Call) {", "                if s.made.contains(&(parent, Next::Call)) {")

# The round's plants on chain-bound, in its order.
PLANTS = [
    Plant("control", "check --size=default", [], "no plant"),
    Plant("control-small", "check --size=small", [], "no plant"),
    Plant("control-long", "check --size=long --threads=4", [], "no plant, at a size the model has and no check runs"),
    Plant("control-bounds-lifted", "check --size=small --set COPIES=2 --set RESTARTS=2 --set FAN_OUT=3 --threads=4", [],
          "lift a bound: two copies, two restarts, a fan-out of three"),
    Plant("refused-a-step-early", "check --size=default",
          [(M, REFUSED, "        let refused = count >= self.size.bound;")],
          "bound off by one, tighter: a follow-on at the bound is refused (S-WORK-16: 'stay within a stated kernel bound'); the round's change on this model's line"),
    Plant("refused-a-step-late", "check --size=default",
          [(M, REFUSED, "        let refused = count > self.size.bound + 1;")],
          "bound off by one, looser: one follow-on past the bound commits (S-WORK-16); the round's change on this model's line"),
    Plant("a-refusal-is-dropped-by-another-road", "check --size=default", [SILENT],
          "message dropped: a follow-on past the bound is decided and leaves nothing in the log, by a road the ghost doesn't watch (S-WORK-16: 'refused, journaled with its cause'; S-WORK-09)"),
    Plant("a-follow-on-is-lost-on-its-way", "check --size=small", [LOST],
          "message dropped: a follow-on on its way is lost, nothing decided or journaled (S-WORK-09)"),
    Plant("restart-forgets-the-dedup-index", "check --size=small",
          [(M, "            Step::Restart => next.restarts += 1,", "            Step::Restart => {\n                next.restarts += 1;\n                next.decided.clear();\n            }")],
          "a restart forgets which follow-ons were decided, so a copy commits again (S-WORK-05, S-COMMIT-03)"),
    Plant("count-from-the-receivers-own-last-commit", "check --size=default",
          [(M, "        let carried = if starts_again { 0 } else { parent.map_or(0, |p| p.count.saturating_add(1)) };",
            "        let receiver = match why {\n            Why::Message(_) => parent.map_or(0, |p| 1 - p.actor),\n            _ => parent.map_or(0, |p| p.actor),\n        };\n"
            "        let own = s.history.iter().rev().find(|c| c.actor == receiver).map_or(0, |c| c.count);\n"
            "        let carried = if starts_again { 0 } else { own.saturating_add(1) };")],
          "guard weakened: the count is read from the receiver's own log, not carried from the cause (S-WORK-16: 'carried with each follow-on ... since its receiver reads only its own log')"),
    Plant("the-egress-skips-the-fan-out", "check --size=default", [EGRESS_FAN],
          "guard weakened: an outside call is not counted in its move's fan-out (S-WORK-16)"),
    Plant("a-refused-commit-makes-follow-ons", "check --size=default",
          [(M, REFUSED_PARENT, "                if s.history.len() < 255 {")],
          "rule taken out: a refused follow-on still makes follow-ons and asks calls, as if it had committed as a move (S-WORK-16: 'the follow-on past the bound is refused'); the round's change on this model's line"),
    Plant("the-egress-skips-the-fan-out-two-commits", "check --size=default --set COMMITS=2", [EGRESS_FAN],
          "the same plant at two commits, since at four the round's search passed the memory cap"),
]

# The fan-out plant at the full size, by the small crate's shortest-run search alone: the round's full search of it passed the
# memory cap (26.8 million states), and a search that stops at its first failure needs no complete space.
PLANTS += [
    Plant("the-egress-skips-the-fan-out-shortest", "check --size=default --stop=no_move_passes_the_fan_out", [EGRESS_FAN],
          "the fan-out plant at the full size, its shortest run to the property its rule keeps"),
]

if __name__ == "__main__":
    harness.STATERIGHT = HERE.parent
    harness.load = lambda model: sys.modules[__name__]
    sys.argv[1:1] = [HERE.name]
    harness.main()
