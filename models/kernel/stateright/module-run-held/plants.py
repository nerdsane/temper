#!/usr/bin/env -S python3 -I
"""The second plant round's plants on ../module-run (../plant-round-2/plants/module-run.py), each aimed at this model, run by
the round's own harness (../plant-round-2/plants.py): each plant is the same exact edit to a scratch copy of
models/kernel/stateright, so no model's folder changes, and each property that fails is searched again for its shortest run.
RESULTS.md says what each found. On a workspace, never on the laptop:

    python3 -I models/kernel/stateright/module-run-held/plants.py [plant name ...]
    python3 -I models/kernel/stateright/module-run-held/plants.py --list

PLANT_HARNESS names another copy of the harness.

A plant's text is the round's where this model's text is the same. Where this model changed the text a plant edits, the plant
makes the same change to the new text, and its `aims` says so. The round's `+probe` rows aren't here: each probe is a property of
this model now, under the name RESULTS.md gives, so the plain plant reads it; and the round's step for a destination that answers
once is this model's own. What this model changed is also run taken out again, as `<what>-as-in-module-run`, so each new guard
or step is shown to be what the property needs.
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

UNKNOWN_OWN = (M, '                if (life == s.life && self.has("unknown_only_when_the_kernel_cannot_yet_tell")) || Self::end_of(s, place).is_some() {',
               "                if Self::end_of(s, place).is_some() {")
TAKE_EARLY = (M, '                if Self::final_of(s).is_none() && (self.has("a_result_is_taken_after_its_final_outcome") || !matches!(self.next_of(s), Next::Finish(_))) {',
              "                if Self::final_of(s).is_none() && !matches!(self.next_of(s), Next::Finish(_)) {")
DROP_LAST = (M, "                next.journal.push(Entry::End { place, reply });",
             "                if reply != Reply::Last {\n                    next.journal.push(Entry::End { place, reply });\n                }")
# What ../module-run does where this model changed it.
SENDS_AFTER_THE_END = (M, '                if Self::final_of(s).is_some() && self.has("nothing_is_sent_once_the_run_ended") {\n                    return None;\n                }\n',
                       "")
SENDS_TO_THE_REMOVED = (M, '                if s.destination_removed && self.has("the_door_decides_each_send_under_what_its_node_adopted") {',
                        '                if false && s.destination_removed && self.has("the_door_decides_each_send_under_what_its_node_adopted") {')
# The whole of this model's answer-once step out, so no count of answers grows without bound.
ANSWERS_AGAIN = (M, """                let received = s.sent.iter().filter(|(p, _, _)| *p == place).count();
                if s.answered.iter().filter(|p| **p == place).count() >= received {
                    return None;
                }
                next.answered.push(place);
                next.answered.sort();
""", "")

PLANTS = [
    Plant("control", "check --size=everything", [], "no plant"),
    Plant("control-default", "check --size=default", [], "no plant"),
    Plant("control-crash", "check --size=crash", [], "no plant"),
    Plant("control-drift", "check --size=drift", [], "no plant"),
    Plant("control-cancel", "check --size=cancel", [], "no plant; the round's probe-nothing-is-sent-once-the-run-ended, whose property is this model's"),
    Plant("control-removal", "check --size=removal", [], "no plant; the round's probe-nothing-is-sent-to-a-removed-destination, whose property is this model's"),
    Plant("control-budget", "check --size=budget", [], "no plant"),
    Plant("control-late", "check --size=late", [], "no plant"),
    Plant("control-bounds-lifted", "check --size=everything --set CRASHES=2 --set MOST_CALLS=3 --set USES=2 --set ERASURES=1", [],
          "lift a bound: two crashes, three most calls, two uses, an erasure beside the cancel"),
    # A rule taken out or a guard weakened.
    Plant("unknown-while-its-own-life-may-hear", "check --size=crash", [UNKNOWN_OWN],
          "guard weakened: the life that journaled a start may journal it unknown while its own answer may still come (S-MODULE-11, S-WORK-07; 'unknown only when the kernel cannot yet tell'). The round's edit, on this model's text, where the guard is a rule"),
    Plant("the-same-life-sends-a-start-twice", "check --size=crash",
          [(M, "                if s.sent.contains(&this) {", "                if s.sent.iter().filter(|sent| **sent == this).count() >= 2 {")],
          "guard weakened: a life sends a journaled start a second time (S-MODULE-11: 'S-WORK-07's resend with the same key being the only resend')"),
    Plant("most-calls-off-by-one", "check --size=default",
          [(M, "if place >= self.size.most_calls && self.has(", "if place > self.size.most_calls && self.has(")],
          "bound off by one: the run may make one call past its most calls (S-MODULE-09)"),
    Plant("any-claim-lets-a-call-start", "check --size=budget",
          [(M, "                    && !s.journal.contains(&Entry::Claimed(place))",
            "                    && !s.journal.iter().any(|entry| matches!(entry, Entry::Claimed(_)))")],
          "guard weakened: a start needs some claim, not its own place's (S-POLICY-04: 'with its place in the claim's id')"),
    Plant("drift-checked-only-where-no-end-is", "check --size=drift",
          [(M, "s.journal.iter().any(|entry| matches!(entry, Entry::Start { place, digest, .. } if *digest != self.digest_now(s, *place)))",
            "s.journal.iter().any(|entry| matches!(entry, Entry::Start { place, digest, .. } if *digest != self.digest_now(s, *place) && Self::end_of(s, *place).is_none()))")],
          "guard weakened: a replayed request is compared only at places with no end yet (S-MODULE-11: 'a request whose digest differs from the journaled one')"),
    Plant("drift-ends-the-run-and-sends-the-new-request", "check --size=drift",
          [(M, "                    next.journal.push(Entry::Ended(Ended::Failed));\n                    return Some(next);\n                }\n                if Self::start_of(s, place).is_some() {",
            "                    next.journal.push(Entry::Ended(Ended::Failed));\n                    next.sent.push((place, self.digest_now(s, place), s.life));\n                    next.sent.sort();\n                    return Some(next);\n                }\n                if Self::start_of(s, place).is_some() {")],
          "a request that differs ends the run, and is sent anyway (S-MODULE-11: 'with nothing sent')"),
    # SPEC's planted defect for S-WORK-17, and a removed destination's refusal dropped.
    Plant("cancel-journals-no-outcome", "check --size=cancel",
          [(M, "                next.journal.push(Entry::Cancelled);\n                next.journal.push(Entry::Ended(Ended::Failed));",
            "                next.journal.push(Entry::Cancelled);")],
          "message dropped: a cancel ends the run with no outcome journaled (S-WORK-17's planted defect)"),
    Plant("a-removed-destinations-refusal-is-dropped", "check --size=removal",
          [(M, "                    next.journal.push(Entry::End { place, reply: Reply::Refused });\n                    return Some(next);\n                }\n                next.journal.push(Entry::Start",
            "                    return Some(next);\n                }\n                next.journal.push(Entry::Start")],
          "message dropped: a removed destination's refusal never reaches the journal (S-EVOLVE-10: 'a removed destination answering refused')"),
    Plant("a-reply-is-dropped-by-the-runner", "check --size=default", [DROP_LAST],
          "message dropped: the runner takes a last reply off the wire and journals no end (S-MODULE-11: 'journaled ... again when it ends')"),
    Plant("a-reply-is-dropped-by-the-runner-crash", "check --size=crash", [DROP_LAST],
          "the same, with two crashes (the round's +answered-once-crash row; the step is this model's)"),
    # Two steps reordered.
    Plant("take-before-the-final-outcome-commits", "check --size=cancel", [TAKE_EARLY],
          "reorder: the spec takes the run's result before its final outcome is journaled (S-MODULE-11: 'its result goes to the spec'; S-MODULE-06). The round's edit, on this model's text, where the guard is a rule"),
    Plant("late-guard-read-at-the-runs-end", "check --size=late",
          [(M, "                let guard_holds = s.status == Status::Waiting;",
            "                let guard_holds = !s.journal.iter().take_while(|entry| !matches!(entry, Entry::Ended(_))).any(|entry| *entry == Entry::MovedOn);")],
          "reorder: the spec's guard is read on the record as it stood when the run ended, not as it stands at the take (S-MODULE-06: 'the current state')"),
    # What this model changed, taken out again: each is ../module-run's behaviour there.
    Plant("sends-after-the-run-ended-as-in-module-run", "check --size=cancel", [SENDS_AFTER_THE_END],
          "MR-3 as ../module-run has it: a call journaled before a cancel or an erasure is sent after the run ended (S-WORK-17, S-MODULE-11)"),
    Plant("sends-to-a-removed-destination-as-in-module-run", "check --size=removal", [SENDS_TO_THE_REMOVED],
          "MR-4 as ../module-run has it: the door decides only at the start, so a call journaled before the removal is sent after it (S-EVOLVE-10, S-DOOR-10)"),
    Plant("a-reply-is-dropped-by-the-runner-answered-again-as-in-module-run", "check --size=default", [ANSWERS_AGAIN, DROP_LAST],
          "MR-5 as ../module-run has it: the destination answers as often as asked, so a second answer makes good the dropped reply"),
    # Plants of this round's own, on the new guards.
    Plant("only-a-cancel-stops-a-send", "check --size=cancel",
          [(M, '                if Self::final_of(s).is_some() && self.has("nothing_is_sent_once_the_run_ended") {',
            '                if s.journal.contains(&Entry::Cancelled) && self.has("nothing_is_sent_once_the_run_ended") {')],
          "guard weakened: a send is stopped by a cancel, not by an owner's erasure (S-MODULE-11: 'an owner's erasure ending the run failed'; S-LOG-08)"),
    Plant("the-door-journals-refused-and-sends-anyway", "check --size=removal",
          [(M, "                    next.journal.push(Entry::End { place, reply: Reply::Refused });\n                    return Some(next);\n                }\n                next.sent.push(this);",
            "                    next.journal.push(Entry::End { place, reply: Reply::Refused });\n                    next.sent.push(this);\n                    next.sent.sort();\n                    return Some(next);\n                }\n                next.sent.push(this);")],
          "the door journals the removed destination's refusal and sends the call anyway, so the journal says refused and the destination got it: the ghost reads what reached the destination, not the branch (S-EVOLVE-10)"),
]

if __name__ == "__main__":
    harness.STATERIGHT = HERE.parent
    harness.load = lambda model: sys.modules[__name__]
    sys.argv[1:1] = [HERE.name]
    harness.main()
