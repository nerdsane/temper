#!/usr/bin/env -S python3 -I
"""The second plant round's plants on pending-work (../plant-round-2/plants/pending-work.py), each aimed at this model, run
by the round's own harness (../plant-round-2/plants.py): each plant is the same exact edit to a scratch copy of
models/kernel/stateright, so no model's folder changes, and each property that fails is searched again for its shortest run.
RESULTS.md says what each found. On a workspace, never on the laptop:

    python3 -I models/kernel/stateright/pending-work-held/plants.py [plant name ...]
    python3 -I models/kernel/stateright/pending-work-held/plants.py --list

PLANT_HARNESS names another copy of the harness.

A plant's text is the round's where this model's text is the same. Where this model changed the text a plant edits (it named
three guards as rules, so each has a race), the plant makes the same change to the new text, and its `aims` says so. The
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
SEND_GUARD = '                if (Self::ended(s, Work::Message) && self.has("ended_work_is_never_sent_again")) || s.message_out {'
BEGIN_GUARD = '                if (Self::ended(s, Work::Call) && self.has("ended_work_is_never_sent_again")) || Self::began(s) {'
UNKNOWN_GUARD = '                if Self::ended(s, work) || (!Self::past_its_bound(s, work) && self.has("work_ends_unknown_only_past_its_bound")) {'
FAIL_OUTCOME = '                            _ if self.has("a_move_ends_its_work_as_it_names") => Outcome::Failed,'

# The round's plants on pending-work, in its order.
PLANTS = [
    Plant("control", "check --size=default", [], "no plant"),
    Plant("control-at-most-once", "check --size=at-most-once", [], "no plant"),
    Plant("control-two-cancels", "check --size=two-cancels", [], "no plant, at a size the model has and no check runs"),
    Plant("control-bounds-lifted", "check --size=default --set CANCELS=2 --set RETRIES=2 --set CRASHES=1 --threads=4", [],
          "lift a bound: two cancels or fails, two retries, a crash"),
    Plant("cancel-takes-the-intent-with-no-outcome", "check --size=default",
          [(M, "                        next.log.push(Entry::Ended(work, outcome));", "                        let _ = outcome;"),
           (M, "                if Self::ended(s, Work::Intent) {", "                if Self::ended(s, Work::Intent) || s.log.contains(&Entry::Cancel(Work::Intent)) {")],
          "message dropped: a cancel journals its move and removes the work, with no outcome (S-WORK-17's planted defect)"),
    Plant("a-cancel-ends-the-work-done", "check --size=default",
          [(M, "                            (_, Entry::Cancel(_)) => Outcome::Cancelled,\n",
            "                            (_, Entry::Cancel(_)) => Outcome::Done,\n")],
          "a cancel's journaled outcome says the work ran (S-WORK-17: 'ends the work in a typed outcome journaled with its cause'); the round's edit, of the one line it changes"),
    Plant("a-fail-ends-cancelled", "check --size=default",
          [(M, FAIL_OUTCOME, '                            _ if self.has("a_move_ends_its_work_as_it_names") => Outcome::Cancelled,')],
          "a fail's journaled outcome says cancelled (S-WORK-17's typed outcome); the same change on this model's text, where the fail's line is a named rule's"),
    Plant("bound-refused-only-for-calls", "check --size=default",
          [(M, "if Self::past_its_bound(s, work) && self.has(", "if Self::past_its_bound(s, work) && work == Work::Call && self.has(")],
          "guard weakened: a retry past its bound is refused for a call, not a message (S-WORK-17, S-WORK-06)"),
    Plant("the-authorizer-skips-retries", "check --size=default",
          [(M, "                if !permitted {\n                    if self.has(\"a_move_on_pending_work_requires_authorization\") {",
            "                if !permitted {\n                    if self.has(\"a_move_on_pending_work_requires_authorization\") && !matches!(entry, Entry::Retry(_)) {")],
          "guard weakened: the authorizer is asked for a cancel or a fail, not a retry (S-WORK-17: 'passes the one authorizer')"),
    Plant("a-sent-call-ends-unknown-only-after-a-retry", "check --size=default",
          [(M, "(Work::Call, _) if Self::began(s) && self.has(", "(Work::Call, _) if s.sent.len() > 1 && self.has(")],
          "guard weakened: a cancel ends a sent call unknown only once it was sent twice (S-WORK-17, S-DOOR-12)"),
    Plant("a-fail-of-a-sent-call-ends-failed", "check --size=default",
          [(M, "(Work::Call, _) if Self::began(s) && self.has(", "(Work::Call, Entry::Cancel(_)) if Self::began(s) && self.has(")],
          "guard narrowed: only a cancel of a sent call ends unknown, a fail ends it failed (S-WORK-17: 'an outside call already sent ends unknown')"),
    Plant("a-cancelled-message-is-sent-again", "check --size=default",
          [(M, SEND_GUARD, "                if s.message_out {")],
          "guard weakened: a message whose outcome is journaled is sent again (S-WORK-17: a cancel 'ends the work'); the same change on this model's text, where the guard is a named rule's"),
    Plant("a-message-ends-unknown-before-its-bound", "check --size=default",
          [(M, UNKNOWN_GUARD, "                if Self::ended(s, work) {")],
          "reorder: a message or a call ends unknown before its bound has passed (S-WORK-17, S-WORK-06); the same change on this model's text"),
]

# This model's own, beside the round's: PW-2's other road, a call's first attempt begun after a cancel ended it.
PLANTS += [
    Plant("an-ended-call-begins", "check --size=default",
          [(M, BEGIN_GUARD, "                if Self::began(s) {")],
          "guard weakened: a call whose outcome is journaled (a cancel before it was sent) begins its first attempt (S-WORK-17: a cancel 'ends the work')"),
]

if __name__ == "__main__":
    harness.STATERIGHT = HERE.parent
    harness.load = lambda model: sys.modules[__name__]
    sys.argv[1:1] = [HERE.name]
    harness.main()
