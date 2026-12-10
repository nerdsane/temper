#!/usr/bin/env -S python3 -I
"""The second plant round's plants on other-apps (../plant-round-2/plants/other-apps.py), each aimed at this model, run by the
round's own harness (../plant-round-2/plants.py): each plant is the same exact edit to a scratch copy of models/kernel/stateright, so
no model's folder changes, and each property that fails is searched again for its shortest run. RESULTS.md says what each found. On a
workspace, never on the laptop:

    python3 -I models/kernel/stateright/other-apps-held/plants.py [plant name ...]
    python3 -I models/kernel/stateright/other-apps-held/plants.py --list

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
SEND_GUARD = "if !may_send || !can_land || s.sender_deleted || s.refused_at_the_sender"
COPIES_LOST = [(M, """                next.on_the_wire -= 1;
                if s.receiver_deleted || !s.receiver_has_a_bundle {""", """                next.on_the_wire -= 1;
                if true || s.receiver_deleted || !s.receiver_has_a_bundle {""")]
NO_POSITION = [(M, """                next.refused_at_the_sender = true;
                next.sender_position_read = Some(s.tenant_log);""", """                next.refused_at_the_sender = true;""")]
SENDS_AFTER_DELETE = [(M, SEND_GUARD, "if !may_send || !can_land || s.refused_at_the_sender")]
SHAPE_AT_SEND = [
    (M, "    pub applied_without_authorization: bool,\n}", "    pub applied_without_authorization: bool,\n    pub shape_at_send: bool,\n}"),
    (M, "            applied_without_authorization: false,\n        }]", "            applied_without_authorization: false,\n            shape_at_send: true,\n        }]"),
    (M, "                next.sender_position_read = Some(s.tenant_log);\n            }\n            Step::RefuseAtTheSender",
     "                next.sender_position_read = Some(s.tenant_log);\n                next.shape_at_send = s.receiver_shape_fits;\n            }\n            Step::RefuseAtTheSender"),
    (M, "} else if !s.receiver_shape_fits && self.has(\"checked_against_what_it_serves_now\") {",
     "} else if !s.shape_at_send && self.has(\"checked_against_what_it_serves_now\") {"),
]

PLANTS = [
    Plant("control", "check --size=default", [], "no plant"),
    Plant("control-gone", "check --size=gone", [], "no plant"),
    Plant("control-changed-mind", "check --size=changed-mind", [], "no plant"),
    Plant("control-all", "check --size=all", [], "no plant"),
    Plant("control-bounds-lifted", "check --size=all --set COPIES=3 --set CHANGES=2", [],
          "lift a bound: three copies, two changes of the receiver (the round's probe-holds: every probe is a property here)"),
    Plant("sender-sends-to-an-app-with-no-bundle", "check --size=gone",
          [(M, "let can_land = (s.receiver_has_a_bundle && !s.receiver_deleted) ||", "let can_land = !s.receiver_deleted ||")],
          "guard weakened: the sender's holder refuses only a deleted receiver, not one with no bundle yet (S-WORK-06, S-LOG-11)"),
    Plant("a-refusal-at-the-sender-names-no-position", "check --size=gone", NO_POSITION,
          "guard weakened: the sender refuses without naming the position it read (S-WORK-06: 'naming the position it read')"),
    Plant("the-receiver-checks-the-shape-at-the-send", "check --size=default", SHAPE_AT_SEND,
          "reorder: the receiver checks the shape the receiver served when the copy left, not what it serves at delivery (S-WORK-06, S-EVOLVE-06)"),
    Plant("a-deploy-loses-the-dedup-entry", "check --size=default",
          [(M, "                next.changes += 1;\n                match change {", "                next.changes += 1;\n                next.decided = None;\n                match change {")],
          "message dropped: a new receiver version loses the message's dedup entry (S-WORK-06 'dedupes it in its own commit', S-COMMIT-03)"),
    Plant("a-deploy-loses-the-dedup-entry-of-a-refusal", "check --size=changed-mind",
          [(M, "                next.changes += 1;\n                match change {", "                next.changes += 1;\n                if s.decided == Some(Outcome::Refused) { next.decided = None; }\n                match change {")],
          "message dropped: a new receiver version loses a refusal's dedup entry, so a late copy is decided again"),
    Plant("every-copy-is-lost", "check --size=default", COPIES_LOST,
          "message dropped: every copy is lost on the wire, and nothing ends the message (S-WORK-06: 'at least once ... after which it ends unknown in the sender's log')"),
    Plant("a-deleted-sender-keeps-sending", "check --size=all", SENDS_AFTER_DELETE,
          "guard weakened: a deleted sender's holder still sends copies (S-WORK-06's default: only 'a message a deleted app already sent still lands')"),
    Plant("the-receivers-policy-before-what-it-publishes", "check --size=changed-mind",
          [(M, """                let why = if !s.receiver_publishes && self.has("only_what_it_publishes") {
                    Some(Why::NotPublished)
                } else if""", """                let why = if !s.receiver_policy_permits && self.has("authorized_by_the_receiver") {
                    Some(Why::ItsPolicy)
                } else if !s.receiver_publishes && self.has("only_what_it_publishes") {
                    Some(Why::NotPublished)
                } else if""")],
          "reorder: the receiver's authorizer decides before the check of what it publishes, so the typed reason names its policy (S-WORK-06: 'refuses an action it does not publish whatever its policy says')"),
    Plant("an-outcome-heard-twice-is-journaled-twice", "check --size=default",
          [(M, "                } else if s.outcome_in_the_sender.is_none() {\n                    next.outcome_in_the_sender = Some(heard);",
            "                } else {\n                    next.outcome_in_the_sender = Some(heard);")],
          "guard weakened: the sender journals each answer it hears, so a late answer overwrites the first (S-WORK-05, S-WORK-06)"),
    # This model's own, aimed at OA-1's full reading: a refusal that names a position, but not one at which the log showed it gone.
    Plant("a-refusal-at-the-sender-names-the-position-before-the-delete", "check --size=all",
          [(M, """                next.refused_at_the_sender = true;
                next.sender_position_read = Some(s.tenant_log);""", """                next.refused_at_the_sender = true;
                next.sender_position_read = Some(s.tenant_log.saturating_sub(1));""")],
          "bound off by one: the refusal names the position before the one it read, where the log may still show the receiver live (S-WORK-06, S-LOG-11)"),
]

if __name__ == "__main__":
    harness.STATERIGHT = HERE.parent
    harness.load = lambda model: sys.modules[__name__]
    sys.argv[1:1] = [HERE.name]
    harness.main()
