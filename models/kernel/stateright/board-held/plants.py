#!/usr/bin/env -S python3 -I
"""The second plant round's plants on ../board (../plant-round-2/plants/board.py), each aimed at this model, run by the
round's own harness (../plant-round-2/plants.py): each plant is the same exact edit to a scratch copy of
models/kernel/stateright, so no model's folder changes, and each property that fails is searched again for its shortest run.
RESULTS.md says what each found. On a workspace, never on the laptop:

    python3 -I models/kernel/stateright/board-held/plants.py [plant name ...]
    python3 -I models/kernel/stateright/board-held/plants.py --list

PLANT_HARNESS names the harness where this tree has none yet (the round's branch, work/plant-round-2, until it lands).

A plant's text is the round's where this model's text is the same. Where this model changed the text a plant edits, the plant
makes the same change to the new text, and its `aims` says so. The round's three `variant-window-across-lives` runs were its
proposed fix for B-1, which this model now is, so they are here as controls at two restarts, and two plants put B-1 back.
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
REPLY_GUARD = 'if !handler.landed && self.has("a_reply_waits_for_its_write") {'

PLANTS = [
    Plant("control", "check --size=default", [], "no plant: the model as it stands"),
    Plant("control-restart", "check --size=restart", [], "no plant, the process dies in the middle"),
    Plant("control-two-from-one-base", "check --size=two-from-one-base", [], "no plant, two proposals from one base"),
    Plant("control-two-actors", "check --size=two-actors", [], "no plant, two actors"),
    Plant("control-two-deploys", "check --size=two-deploys --threads=4", [], "no plant, two deploys"),
    Plant("control-two-asks", "check --size=two-asks --threads=4", [], "no plant, two deploys and two asks out"),
    Plant("control-bounds-lifted-restarts", "check --size=restart --set RESTARTS=2", [],
          "lift a bound: no plant, two restarts (B-1: ../board fails here with no plant)"),
    Plant("control-bounds-lifted-restarts-without-the-window", "check --size=restart --set RESTARTS=2 --without=a_restore_stops_at_the_first_snapshot", [],
          "the round's variant-...-without-the-window: two restarts with the author's restore rule out, so it is still needed"),
    Plant("control-bounds-lifted-work", "check --size=default --set ACTORS=2 --set READS=2", [],
          "lift a bound: no plant, two actors and two reads beside the two moves"),
    Plant("a-move-takes-its-bundle-at-landing", "check --size=default",
          [(M, "Self::land(&mut next, handler.actor, handler.commit?);",
            "Self::land(&mut next, handler.actor, Commit { bundle: s.node.row.map_or(0, |row| row.1), ..handler.commit? });")],
          "reorder: a move records the position it read at its start and the bundle the row names when it lands (S-EVOLVE-10)"),
    Plant("drain-counts-only-moves", "check --size=default",
          [(M, "next.node.older = next.open.iter().map(|handler| handler.id).collect();",
            "next.node.older = next.open.iter().filter(|handler| handler.commit.is_some()).map(|handler| handler.id).collect();")],
          "rule narrowed: the drain waits for open moves and not open reads (S-CLUSTER-01 for reads, S-POLICY-04)"),
    Plant("drain-ends-once-a-write-has-landed", "check --size=default",
          [(M, "next.node.older.retain(|id| s.open.iter().any(|handler| handler.id == *id));",
            "next.node.older.retain(|id| s.open.iter().any(|handler| handler.id == *id && !handler.landed));")],
          "guard weakened: a handler leaves the drain once its write has landed, before its reply (S-CLUSTER-01's drain)"),
    Plant("a-deploys-signal-to-its-node-is-lost", "check --size=default",
          [(M, "next.node.wants_row = Some(s.control.log.len() as u8 + 1);", "// the deploy's signal to its node is lost")],
          "message dropped: the deploy handler's word to its node never reaches the board (S-EVOLVE-03)"),
    Plant("restart-loses-the-older-lifes-owner-records", "check --size=restart",
          [(M, "actor.named_by_an_older_life = actor.claimed || actor.named_by_an_older_life;",
            "actor.named_by_an_older_life = false;")],
          "message dropped: a restart forgets which actors the older life held (S-CLUSTER-01's default)"),
    Plant("the-older-life-settles-at-a-claim-before-its-snapshot", "check --size=restart",
          [(M, "next.actors[actor as usize].claimed = true;",
            "next.actors[actor as usize].claimed = true;\n                next.actors[actor as usize].named_by_an_older_life = false;"),
           (M, "actor.claimed = true;", "actor.claimed = true;\n                            actor.named_by_an_older_life = false;")],
          "guard weakened: an older life's actor counts as settled once claimed, before its first snapshot is stored (S-CLUSTER-01's default)"),
    Plant("a-handler-starts-before-its-actors-first-snapshot", "check --size=restart",
          [(M, "if !s.actors[actor as usize].snapshot {", "if !s.actors[actor as usize].claimed {")],
          "guard weakened: a handler runs on a claimed actor before the life's first snapshot of it is stored (section 0, S-CLUSTER-02)"),
    Plant("a-restart-keeps-the-older-lifes-row", "check --size=restart",
          [(M, "life: s.node.life + 1,", "life: s.node.life + 1,\n                    row: s.node.row,\n                    adopted: s.node.adopted,")],
          "step taken out: a new life serves the row and adoption the older life left, with no read of the pointer (S-CLUSTER-02)"),
    Plant("writes-land-out-of-their-handlers-order", "check --size=default",
          [(M, "if handler.landed || earlier_waits {", "if handler.landed {")],
          "reorder: an actor's writes land in any order, not its handlers' (S-VERIFY-02)"),
    Plant("answer-once-adopted-not-once-drained", "check --size=default",
          [(M, "s.node.passed.is_none_or(|passed| passed < position) {", "s.node.adopted.is_none_or(|adopted| adopted < position) {")],
          "guard weakened: a deploy is answered once its node has adopted it, before the drain passes (S-CLUSTER-01, S-EVOLVE-03)"),
    Plant("the-control-actor-serves-before-its-snapshot", "check --size=restart",
          [(M, "s.control.snapshot && s.control.tail.is_none()", "s.control.claimed && s.control.tail.is_none()")],
          "guard weakened: the control actor serves before its first snapshot is stored (section 0, S-VERIFY-02)"),
    Plant("a-move-replies-before-its-write-lands", "check --size=restart",
          [(M, REPLY_GUARD, REPLY_GUARD.replace("if ", "if false && ", 1))],
          "rule taken out: a move's reply leaves before its write has landed (S-LOG-02). The guard here also reads this model's "
          "rule `a_reply_waits_for_its_write`, so the plant puts `false &&` before both, as the round's did before the one"),
    Plant("the-node-takes-a-signal-while-an-ask-is-out", "check --size=default",
          [(M, "if self.size.asks_out == 1 && !s.node.asking.is_empty() {", "if false && self.size.asks_out == 1 && !s.node.asking.is_empty() {")],
          "guard weakened: with one ask out, the node's turn still takes a new signal (the simulator's driver, S-EVOLVE-03)"),
    Plant("the-node-takes-a-signal-while-an-ask-is-out-two-deploys", "check --size=two-deploys --threads=4",
          [(M, "if self.size.asks_out == 1 && !s.node.asking.is_empty() {", "if false && self.size.asks_out == 1 && !s.node.asking.is_empty() {")],
          "the same, at two deploys"),
    Plant("starts-wait-while-a-deploy-is-unanswered", "check --size=default",
          [(M, "Step::Start { actor, is_move } => {",
            "Step::Start { actor, is_move } => {\n                let deploys = s.control.log.iter().enumerate().filter(|(_, e)| matches!(e, Entry::Deploy { .. }));\n"
            "                if deploys.map(|(i, _)| i as u8 + 1).any(|p| !s.answered.contains(&p)) {\n                    return None;\n                }")],
          "step added: no handler starts while a deploy that landed is unanswered, a freeze (S-EVOLVE-03, S-VERIFY-02: 'no gap')"),
    Plant("drain-ends-at-the-reply-before-the-write-lands", "check --size=default",
          [(M, REPLY_GUARD + "\n                    return None;\n                }",
            REPLY_GUARD + "\n                    next.node.older.retain(|one| *one != id);\n                    return Some(next);\n                }")],
          "guard weakened: the drain takes a move's reply sent as its end, while its write is still on its way (S-CLUSTER-01). "
          "Its text is the round's with this model's guard in place of the round's"),
    # B-1 put back, each half on its own: what the round found the model needs is what makes two restarts hold.
    Plant("b-1-the-window-from-this-lifes-flag", "check --size=restart --set RESTARTS=2",
          [(M, 'if held.stored_by.is_none_or(|by| by <= life) || !self.has("a_restore_stops_at_the_first_snapshot") {',
            'if { let _ = life; !held.snapshot } || !self.has("a_restore_stops_at_the_first_snapshot") {'),
           (M, 'if s.control.stored_by.is_none_or(|by| by <= life) || !self.has("a_restore_stops_at_the_first_snapshot") {',
            'if { let _ = life; !s.control.snapshot } || !self.has("a_restore_stops_at_the_first_snapshot") {')],
          "B-1 put back: a late write lands while this life has no snapshot of its actor, as ../board's per-life flag has it, "
          "though a life between has stored one (section 0: the restore starts from the newest area with a snapshot)"),
    Plant("b-1-a-restart-drops-an-older-lifes-late-control-entry", "check --size=restart --set RESTARTS=2",
          [(M, "                if let Some(entry) = s.control.tail {\n                    next.control.late.push((entry, s.node.life));\n                }",
            "                next.control.late = s.control.tail.map(|entry| vec![(entry, s.node.life)]).unwrap_or_default();")],
          "B-1's other half put back: a restart overwrites what is late of the control actor with its own tail, or with nothing"),
]

if __name__ == "__main__":
    harness.STATERIGHT = HERE.parent
    harness.load = lambda model: sys.modules[__name__]
    sys.argv[1:1] = [HERE.name]
    harness.main()
