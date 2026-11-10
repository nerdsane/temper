#!/usr/bin/env -S python3 -I
"""The second plant round's plants on ../restore-cut (../plant-round-2/plants/restore-cut.py), each aimed at this model, run by
the round's own harness (../plant-round-2/plants.py): each plant is the same exact edit to a scratch copy of
models/kernel/stateright, so no model's folder changes, and each property that fails is searched again for its shortest run.
RESULTS.md says what each found. On a workspace, never on the laptop:

    python3 -I models/kernel/stateright/restore-cut-held/plants.py [plant name ...]
    python3 -I models/kernel/stateright/restore-cut-held/plants.py --list

PLANT_HARNESS names another copy of the harness.

Every text below is the round's and occurs once in this model too. The round's `+probe` rows and its two no-plant probes aren't
here: the probe is a property of this model now, `a_copy_reaches_every_move_before_it_was_taken`, beside a stronger one, so the
plain plant reads it, and the no-plant probes are the controls at the same sizes. One plant is new: a copy that misses only
commits of its own tick, which the round's property can't see and the stronger one can.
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

COPY = """                copy.log_to = length;
                copy.snapshot_to = length.min(copy.snapshot_to + 1).max(copy.snapshot_to);
                copy.taken_at = s.now;"""
COPY_DROPS_NEWEST = [(M, COPY, """                copy.log_to = length.saturating_sub(1).max(copy.log_to);
                copy.snapshot_to = copy.log_to.min(copy.snapshot_to + 1).max(copy.snapshot_to);
                copy.taken_at = s.now;""")]
COPY_RECORDED_NOT_STORED = [(M, COPY, """                if actor + 1 < self.size.actors {
                    copy.log_to = length;
                    copy.snapshot_to = length.min(copy.snapshot_to + 1).max(copy.snapshot_to);
                }
                copy.taken_at = s.now;""")]

PLANTS = [
    Plant("control", "check --size=default", [], "no plant; the round's probe-holds, whose property is this model's"),
    Plant("control-erasure", "check --size=erasure", [], "no plant"),
    Plant("control-small", "check --size=small", [], "no plant"),
    Plant("control-bounds-lifted-time", "check --size=default --set MAX_TIME=3 --threads=4", [], "lift a bound: a third tick"),
    Plant("control-bounds-lifted-erasure", "check --size=erasure --set COMMITS=4 --set INTERVAL=2 --set MAX_TIME=3", [],
          "lift a bound: four commits, a wider interval, three ticks"),
    Plant("control-erasure-wider", "check --size=erasure --set INTERVAL=2 --set MAX_TIME=3", [],
          "no plant; the round's probe-holds-erasure, whose property is this model's"),
    Plant("restore-moves-back-in-one-pass", "check --size=default",
          [(M, "            if !moved {\n                break;\n            }", "            let _ = moved;\n            break;")],
          "bound: the move-back takes one pass over the actors, not as many as it needs (S-LOG-12, 'moved back as far as needed')"),
    Plant("restore-keeps-the-move-that-rests-on-nothing", "check --size=default",
          [(M, "                        if rests.at_position >= cut[rests.on_actor as usize] {\n                            cut[actor] = position as u8;",
            "                        if rests.at_position >= cut[rests.on_actor as usize] && position as u8 + 1 < cut[actor] {\n                            cut[actor] = position as u8 + 1;")],
          "off by one: a move-back stops one past the move that rests on what wasn't restored (S-LOG-12)"),
    Plant("restore-keeps-a-move-resting-on-the-cut-itself", "check --size=default",
          [(M, "                        if rests.at_position >= cut[rests.on_actor as usize] {",
            "                        if rests.at_position > cut[rests.on_actor as usize] {")],
          "guard weakened: a move resting on the position just past the other actor's cut is kept (S-LOG-12)"),
    Plant("restore-moves-back-to-the-last-offender-first", "check --size=default",
          [(M, "                            cut[actor] = position as u8;\n                            moved = true;\n                            break;",
            "                            cut[actor] = position as u8;\n                            moved = true;")],
          "reorder: within an actor the move-back lands on its last offending move first, then goes on"),
    Plant("copy-drops-its-newest-entry", "check --size=default", COPY_DROPS_NEWEST,
          "message dropped: a copy leaves out the newest entry of the log it copies (S-LOG-12, 'loses at most the moves since the last copy')"),
    Plant("copy-recorded-but-not-stored", "check --size=default", COPY_RECORDED_NOT_STORED,
          "message dropped: the last actor's copy is recorded as taken, and nothing new of its log is stored (S-LOG-12)"),
    Plant("schedule-watches-one-actors-copy", "check --size=default",
          [(M, "let overdue = s.copies.iter().any(|copy| s.now + 1 - copy.taken_at > self.size.interval);",
            "let overdue = s.copies.iter().take(1).any(|copy| s.now + 1 - copy.taken_at > self.size.interval);")],
          "guard weakened: the copy schedule watches only the first actor's copy (SPEC's variant: copy less often than the interval)"),
    Plant("schedule-one-tick-late", "check --size=default",
          [(M, "let overdue = s.copies.iter().any(|copy| s.now + 1 - copy.taken_at > self.size.interval);",
            "let overdue = s.copies.iter().any(|copy| s.now - copy.taken_at > self.size.interval);")],
          "bound off by one: a copy may be one tick past the interval (S-LOG-12)"),
    Plant("restore-reads-the-snapshot-on-one-actor", "check --size=default",
          [(M, "        s.copies.iter().map(|copy| if self.has(\"the_copy_holds_the_log_past_its_snapshot\") { copy.log_to } else { copy.snapshot_to }).collect()",
            "        s.copies.iter().enumerate().map(|(actor, copy)| if self.has(\"the_copy_holds_the_log_past_its_snapshot\") && actor > 0 { copy.log_to } else { copy.snapshot_to }).collect()")],
          "SPEC's planted defect on one actor: the first actor's copy is read to its snapshot, not its log (v1's stale restore)"),
    # New: what only the stronger RX-1 property reads.
    Plant("copy-misses-the-commits-of-its-own-tick", "check --size=default",
          [(M, "                copy.log_to = length;\n", "                copy.log_to = s.logs[actor as usize].iter().filter(|commit| commit.at < s.now).count() as u8;\n")],
          "message dropped: a copy holds the log as it stood when its tick began, not when it was taken, so commits of its own tick are in no copy (S-LOG-12: a point-in-time copy)"),
]

if __name__ == "__main__":
    harness.STATERIGHT = HERE.parent
    harness.load = lambda model: sys.modules[__name__]
    sys.argv[1:1] = [HERE.name]
    harness.main()
