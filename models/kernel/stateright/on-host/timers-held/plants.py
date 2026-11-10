#!/usr/bin/env -S python3 -I
"""The second plant round's plants on ../timers (../../plant-round-2/plants/on-host-timers.py), each aimed at this model, run
by the round's own harness (../../plant-round-2/plants.py) with the round's judge for the on-host log and timers models
(../../plant-round-2/plants/judge_log_timers.py): each plant is the same exact edit to a scratch copy of
models/kernel/stateright/on-host, so no model's folder changes; each property that fails is searched again with this model's
own `--mode=shortest --stop=<id>` (BFS, one thread), at most three per plant. RESULTS.md says what each found. On a workspace,
never on the laptop:

    python3 -I models/kernel/stateright/on-host/timers-held/plants.py [plant name ...]
    python3 -I models/kernel/stateright/on-host/timers-held/plants.py --list

PLANT_HARNESS names another copy of the harness.

A plant's text is the round's where this model's text is the same. The round's sizes small-two, small-replace and
small-cancel are this model's own, so no plant adds them. Where this model changed the text a plant edits, the plant makes
the same change to the new text, and its `aims` says so. The round's probes (`+probe`, `probe-holds-*`) are not here: SC-5t
is a property of this model now, so the plain plant and the plain control read it. A plant that only acted because a guard
was missing here is also run with this model's new guard taken out, as `<plant>-unguarded`.
"""
import importlib.util
import os
import sys
from pathlib import Path

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent
ROUND = HERE.parent.parent / "plant-round-2"
_where = os.environ.get("PLANT_HARNESS", str(ROUND / "plants.py"))
_spec = importlib.util.spec_from_file_location("plant_round_2_harness", _where)
harness = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(harness)
Plant = harness.Plant

# The judge patches `__main__`'s `run` to see each run's binary and arguments: here that must be the harness, whose `main`
# calls it.
_main = sys.modules["__main__"]
sys.modules["__main__"] = harness
_jspec = importlib.util.spec_from_file_location("judge_log_timers", Path(_where).parent / "plants" / "judge_log_timers.py")
J = importlib.util.module_from_spec(_jspec)
_jspec.loader.exec_module(J)
sys.modules["__main__"] = _main
judge = J.make_judge(HERE.name)

M = "src/model.rs"
SERVING_OR_IN_FLIGHT = "!(x.up && x.role == Role::Holder && x.loaded)"
G_POS = (M, "        if s.store.areas[epoch as usize].len() != spot as usize {\n            return None; // G-POS\n        }\n", "")
RECLAIM = [
    (M, "t.nodes[n as usize] = NodeState { role: Role::Recovering, epoch: t.store.epoch, ..blank_node(x.offset) };",
     "t.nodes[n as usize] = NodeState { role: Role::Recovering, epoch: t.store.epoch, view: x.view.clone(), ..blank_node(x.offset) };"),
    (M, "let list = s.store.restore();", "let list = if x.view.is_empty() { s.store.restore() } else { x.view.clone() };"),
]
SECOND = (M, "        if !serving(x) || (self.size.clients_stop_before_the_last_tick && s.now >= self.size.last_time) {",
          f"        if {SERVING_OR_IN_FLIGHT} || (self.size.clients_stop_before_the_last_tick && s.now >= self.size.last_time) {{")

PLANTS = [
    # Controls, with no plant: the round's added sizes, which are this model's own now, and its bounds lifted.
    Plant("control-small-two", "check --size=small-two --threads=4", [], "no plant, at small-two"),
    Plant("control-small-replace", "check --size=small-replace --threads=4", [], "no plant, at small-replace"),
    Plant("control-small-cancel", "check --size=small-cancel --threads=4", [], "no plant, at small-cancel"),
    Plant("control-two-armings", "check --size=two-armings --threads=4", [], "no plant, at two-armings"),
    Plant("control-bounds-lifted", "check --size=small-two --set MAX_STEALS=2 --set MAX_CRASHES=2 --set MAX_UNLOADS=1 --threads=4", [],
          "lift a bound: two steals, two crashes and an unload at small-two (the round's TM-3: L-3q now excuses no node up)"),
    Plant("control-bounds-lifted-one-crash", "check --size=small-two --set MAX_STEALS=2 --set MAX_UNLOADS=1 --threads=4", [],
          "lift a bound: two steals and an unload at small-two, one crash, so a node always runs"),
    Plant("control-bounds-lifted-three-nodes-two-crashes", "check --size=two-crashes --threads=4", [],
          "the author's two-crashes size (three nodes, two crashes), by BFS here"),
    # The round's plants.
    Plant("reclaim-stages-its-own-memory", "check --size=small-two --threads=4", RECLAIM,
          "guard weakened: a node that takes the actor back stages its own memory as its Snap, not a restore from the bucket (S-LOG-06; S-WORK-03 'through ... failovers'; TM-1)"),
    Plant("recover-takes-next-from-the-oldest-commit", "check --size=small-two --threads=4",
          [(M, "y.timer = list.last().and_then(|newest| newest.next);", "y.timer = list.first().and_then(|oldest| oldest.next);")],
          "a takeover reads its row from the oldest restored commit, not the newest (OPEN-5; S-WORK-03 'every commit records its actor's next due time')"),
    Plant("next-forgets-an-earlier-epochs-arming", "check --size=small-two --threads=4",
          [(M, "record.next = after.iter().map(|(_, due)| *due).min(); // 3.2's `next`",
            "record.next = after.iter().filter(|(id, _)| *id as usize >= x.view.len() || x.view[*id as usize].epoch == x.epoch).map(|(_, due)| *due).min();")],
          "guard weakened: a commit's next due time counts only armings of its own epoch (S-WORK-03 'through ... failovers'; S-WORK-01)"),
    Plant("replace-keeps-the-old-arming-id", "check --size=small-replace --threads=4",
          [(M, "            live.push((position, due));\n", "            live.push((arming, due));\n")],
          "a replace keeps the arming it replaced as its id, not its own log position (S-WORK-01 'the arming log position')"),
    Plant("arming-named-by-its-spot-in-its-area", "check --size=small-two --threads=4",
          [(M, "        apply(&mut live, position as ArmingId, record.action);", "        apply(&mut live, record.spot.saturating_sub(1) as ArmingId, record.action);"),
           (M, "        apply(&mut after, x.view.len() as ArmingId, action);", "        apply(&mut after, x.next_spot.saturating_sub(1) as ArmingId, action);")],
          "an arming is named by its spot in its epoch's area, which matches its log position only until a takeover (S-WORK-01 'the arming log position')"),
    Plant("arming-named-by-its-spot-in-its-area-cancel", "check --size=small-cancel --threads=4",
          [(M, "        apply(&mut live, position as ArmingId, record.action);", "        apply(&mut live, record.spot.saturating_sub(1) as ArmingId, record.action);"),
           (M, "        apply(&mut after, x.view.len() as ArmingId, action);", "        apply(&mut after, x.next_spot.saturating_sub(1) as ArmingId, action);")],
          "the same, with a cancel that crosses a takeover"),
    Plant("cancel-of-a-dead-arming-commits", "check --size=small-cancel --threads=4",
          [(M, "            due_of(&fold(&x.view), arming)?;\n", "            let _ = due_of(&fold(&x.view), arming);\n")],
          "guard weakened: a cancel of an arming that is no longer live commits (README: a refused client move commits nothing); the round explained it"),
    Plant("the-row-is-set-only-once-the-commit-is-stored", "check --size=small-two --threads=4",
          [(M, "        x.timer = record.next;\n", ""),
           (M, "                y.view.push(stored);\n", "                y.view.push(stored);\n                y.timer = stored.next;\n")],
          "reorder: the row is set at the reply, after the store, not in the commit's own transaction (S-WORK-01 'in that same transaction'); "
          "this model's Recheck names the stored write `stored` already, so the plant sets the row from it beside the push"),
    Plant("a-request-while-a-write-is-in-flight", "check --size=small-two --threads=4", [SECOND],
          "guard weakened: a client move starts while the holder's write is on its way (S-LOG-06 'one handler at a time per actor'); "
          "with G-POS (TM-2) the space is bounded now, so this is a complete search"),
    Plant("unload-while-a-write-is-in-flight", "check --size=two-armings --threads=4",
          [(M, "        if !serving(&s.nodes[n as usize]) || s.spent.unloads >= self.size.max_unloads {",
            "        if !(s.nodes[n as usize].up && s.nodes[n as usize].role == Role::Holder && s.nodes[n as usize].loaded) || s.spent.unloads >= self.size.max_unloads {")],
          "reorder: the actor unloads while its write is on its way (4.2; S-WORK-03 'even on an unloaded actor')"),
]

# The round's form of the second-handler plant: with this model's G-POS out too, the space has no end again, so only a
# shortest-run search to each property, as the round ran it.
PLANTS += [
    Plant(f"a-request-while-a-write-is-in-flight-unguarded-{p.lower()}", f"check --size=small-two --mode=shortest --stop={p}", [SECOND, G_POS],
          f"a-request-while-a-write-is-in-flight with this model's G-POS out (the round's plant on ../timers), shortest run to {p} only")
    for p in ["SC-4", "NX-1", "NX-2", "L-3q", "SC-5t"]
]

if __name__ == "__main__":
    harness.STATERIGHT = HERE.parent
    harness.load = lambda model: sys.modules[__name__]
    sys.argv[1:1] = [HERE.name]
    harness.main()
