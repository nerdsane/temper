#!/usr/bin/env -S python3 -I
"""Plants on module-run-moves-held, run by the second plant round's harness (../plant-round-2/plants.py): each plant is one exact
edit to a scratch copy of models/kernel/stateright, so no model's folder changes, and each property that fails is searched again
for its shortest run. RESULTS.md says what each found. On a workspace, never on the laptop:

    python3 -I models/kernel/stateright/module-run-moves-held/plants.py [plant name ...]
    python3 -I models/kernel/stateright/module-run-moves-held/plants.py --list

PLANT_HARNESS names another copy of the harness.

The plants aim at what this model adds to ../module-run-held: the asking move's commit, and the move the spec takes from the
run's end. Five of ../module-run-held's own plants are carried, each on this model's text, so what it holds there still holds
with the two ends added.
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

PLANTS = [
    Plant("control", "check --size=everything", [], "no plant"),
    Plant("control-default", "check --size=default", [], "no plant"),
    Plant("control-ask", "check --size=ask", [], "no plant"),
    Plant("control-crash", "check --size=crash", [], "no plant"),
    Plant("control-drift", "check --size=drift", [], "no plant"),
    Plant("control-cancel", "check --size=cancel", [], "no plant"),
    Plant("control-removal", "check --size=removal", [], "no plant"),
    Plant("control-budget", "check --size=budget", [], "no plant"),
    Plant("control-late", "check --size=late", [], "no plant"),
    Plant("control-bounds-lifted", "check --size=everything --set CRASHES=2 --set MOST_CALLS=3 --set USES=2", [],
          "lift a bound: two crashes, three most calls, two uses"),
    # The asking move's commit.
    Plant("a-run-starts-on-an-unconfirmed-commit", "check --size=ask",
          [(M, '            Asked::Committed => !self.has("a_run_starts_after_its_asking_commit_is_confirmed"),',
            "            Asked::Committed => true,")],
          "guard weakened: the runner begins once the asking move's commit is appended, before it is confirmed (S-MODULE-11: 'runs only after the commit of the move that asked for it is confirmed'; its planted defect). The same change as the race of a_run_starts_after_its_asking_commit_is_confirmed"),
    Plant("a-crash-loses-a-confirmed-ask", "check --size=ask",
          [(M, "                if s.crashes >= self.size.crashes || s.asked != Asked::Committed {",
            "                if s.crashes >= self.size.crashes || matches!(s.asked, Asked::NotYet | Asked::Lost) {")],
          "guard weakened: a crash may lose the asking move's commit after it was confirmed, as a store that loses a confirmed write would (S-MODULE-11, S-COMMIT-02)"),
    # The move the spec takes from the run's end.
    Plant("a-result-that-says-the-run-failed-moves-nothing", "check --size=default",
          [(M, '                } else if self.has("a_result_that_says_the_run_failed_takes_the_failed_move") {\n                    Took::FailedMove',
            '                } else if false && self.has("a_result_that_says_the_run_failed_takes_the_failed_move") {\n                    Took::FailedMove')],
          "this model's reading taken out: a result that says the run failed takes no path, so the record waits, which SPEC's S-MODULE-06 allows ('nothing moves when there is no answer') and work/module-calls's commit.rs does (ModuleEnded::Answered(None) => None); an agent run needs its failed move here, as v1's run had (README.md, Readings). The same change as the race of a_result_that_says_the_run_failed_takes_the_failed_move"),
    Plant("a-run-with-no-result-takes-the-done-move", "check --size=default",
          [(M, '                } else if self.has("a_run_with_no_result_takes_the_failed_move") {\n                    Took::FailedMove',
            '                } else if self.has("a_run_with_no_result_takes_the_failed_move") {\n                    Took::Done')],
          "paths swapped for one end: a run that ended failed with no result takes the done move (S-MODULE-06, S-MODULE-09)"),
    Plant("a-late-failure-still-moves", "check --size=late",
          [(M, "                let guard_holds = s.status == Status::Waiting;",
            "                let guard_holds = s.status == Status::Waiting || !matches!(ended, Ended::Result { ok: true });")],
          "guard weakened for failures only: a run's failure takes its failed move though a deadline moved the record on (S-MODULE-06: 'a late outcome ... when no guard holds, journaled as refused')"),
    Plant("a-failure-taken-before-the-run-ended", "check --size=cancel",
          [(M, '                    None if !self.has("a_result_is_taken_after_its_final_outcome") => finishing?,',
            "                    None => finishing?,")],
          "reorder: the spec takes the run's end before its final outcome is journaled (S-MODULE-11, S-MODULE-06). The same change as the race of a_result_is_taken_after_its_final_outcome"),
    Plant("a-second-take-with-its-guard-gone", "check --size=default",
          [(M, "                if s.journal.iter().any(|entry| matches!(entry, Entry::Taken(_))) {",
            "                if s.journal.iter().filter(|entry| matches!(entry, Entry::Taken(_))).count() >= 2 {"),
           (M, "                let guard_holds = s.status == Status::Waiting;", "                let guard_holds = true;")],
          "both things that keep one move a run taken out: the handler takes an end a second time, and reads no guard on the record as it stands (S-MODULE-06, S-COMMIT-05: an answer stored once). Two takes at most, so the search ends"),
    # Five of ../module-run-held's plants, on this model's text.
    Plant("unknown-while-its-own-life-may-hear", "check --size=crash",
          [(M, '                if (life == s.life && self.has("unknown_only_when_the_kernel_cannot_yet_tell")) || Self::end_of(s, place).is_some() {',
            "                if Self::end_of(s, place).is_some() {")],
          "guard weakened: the life that journaled a start may journal it unknown while its own answer may still come (S-MODULE-11, S-WORK-07). The same change as the race of unknown_only_when_the_kernel_cannot_yet_tell, as in ../module-run-held, where the guard is a rule"),
    Plant("the-same-life-sends-a-start-twice", "check --size=crash",
          [(M, "                if s.sent.contains(&this) {", "                if s.sent.iter().filter(|sent| **sent == this).count() >= 2 {")],
          "guard weakened: a life sends a journaled start a second time (S-MODULE-11)"),
    Plant("most-calls-off-by-one", "check --size=default",
          [(M, "if place >= self.size.most_calls && self.has(", "if place > self.size.most_calls && self.has(")],
          "bound off by one: the run may make one call past its most calls (S-MODULE-09)"),
    Plant("cancel-journals-no-outcome", "check --size=cancel",
          [(M, "                next.journal.push(Entry::Cancelled);\n                next.journal.push(Entry::Ended(Ended::Failed));",
            "                next.journal.push(Entry::Cancelled);")],
          "message dropped: a cancel ends the run with no outcome journaled (S-WORK-17's planted defect)"),
    Plant("a-reply-is-dropped-by-the-runner", "check --size=default",
          [(M, "                next.journal.push(Entry::End { place, reply });",
            "                if reply != Reply::Last {\n                    next.journal.push(Entry::End { place, reply });\n                }")],
          "message dropped: the runner takes a last reply off the wire and journals no end (S-MODULE-11)"),
]

if __name__ == "__main__":
    harness.STATERIGHT = HERE.parent
    harness.load = lambda model: sys.modules[__name__]
    sys.argv[1:1] = [HERE.name]
    harness.main()
