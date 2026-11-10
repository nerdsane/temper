#!/usr/bin/env -S python3 -I
"""The second plant round's plants on ../module-review (../plant-round-2/plants/module-review.py), each aimed at this model, run by the
round's own harness (../plant-round-2/plants.py): each plant is the same exact edit to a scratch copy of
models/kernel/stateright, so no model's folder changes, and each property that fails is searched again for its shortest run.
RESULTS.md says what each found. On a workspace, never on the laptop:

    python3 -I models/kernel/stateright/module-review-held/plants.py [plant name ...]
    python3 -I models/kernel/stateright/module-review-held/plants.py --list

PLANT_HARNESS names another copy of the harness, for a tree that has none.

A plant's text is the round's where this model's text is the same. Where this model changed the text a plant edits, the plant
makes the same change to the new text, and its `aims` says so. A plant that only worked because a guard was missing here is
also run with this model's new guard taken out, as `<plant>-unguarded`.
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
SILENCE = "                Some(Heard::Said(Said::Nothing, _)) => why.unreachable |= self.has(NO_REVIEWER),"
APPROVE = "                if why.step || record.approved || self.has(APPROVAL) {"
# This model's re-admission names the verifier it judges under, for its rule a_readmission_runs_the_new_verifiers_steps.
READMIT_VERDICT = "                let verdict = self.verdict(proposal.bundle, under, &heard);"
KEEPS_THE_OLD_VERDICT = "                let verdict = { let _ = (&heard, under); record.verdict.clone() };"

PLANTS = [
    Plant("control", "check --size=default", [], "no plant: the model as it stands"),
    Plant("control-one", "check --size=one", [], "no plant, one proposal"),
    Plant("control-two-reviewers", "check --size=two-reviewers", [], "no plant, two new reviewers"),
    Plant("control-three", "check --size=three", [], "no plant, three proposals"),
    Plant("control-bounds-lifted", "check --size=one --set CRASHES=2 --set REVIEWER_CHANGES=2", [],
          "lift a bound: no plant, two crashes and two new reviewers on one proposal"),
    Plant("control-new-verifier-refuses", "check --size=new-verifier-refuses", [],
          "no plant, this model's new size: the new verifier's steps refuse the bundle the old one passed (the round edited the size in)"),
    Plant("a-silence-reads-as-a-pass", "check --size=default",
          [(M, SILENCE, "                Some(Heard::Said(Said::Nothing, _)) => {}")],
          "guard weakened: a reviewer that says nothing by the deadline gives no reason, as #181's partial review read as clean (S-VERIFY-08: 'no reviewer ... reachable refuses it with a typed reason')"),
    Plant("a-silence-goes-unsaid-beside-a-rejection", "check --size=default",
          [(M, SILENCE, "                Some(Heard::Said(Said::Nothing, _)) => why.unreachable |= self.has(NO_REVIEWER) && !heard.iter().any(|h| matches!(h, Some(Heard::Said(Said::Reject, _)))),")],
          "guard weakened: a refusal that names a rejection leaves out that another module went unanswered (S-VERIFY-08's typed reason)"),
    Plant("approval-passes-a-refusal-for-no-reviewer", "check --size=default",
          [(M, APPROVE, "                if why.step || record.approved || (self.has(APPROVAL) && !(why.rejected == [false; MODULES] && (why.no_reviewer || why.unreachable))) {")],
          "guard weakened: an approval may not pass a rejection, but may pass a refusal for no reviewer configured or reachable (S-VERIFY-08, S-VERIFY-01: 'an unreachable reviewer included, counted as failed')"),
    Plant("approval-passes-a-refusal-a-step-made", "check --size=default",
          [(M, APPROVE, "                if record.approved || (self.has(APPROVAL) && !(why.step && why.rejected == [false; MODULES] && !why.no_reviewer && !why.unreachable)) {")],
          "guard weakened: an owner's approval may pass a refusal that only a deterministic step made (S-VERIFY-08: 'a pass never admits what a deterministic step refused', S-VERIFY-01)"),
    Plant("end-waits-only-for-asks-in-flight", "check --size=default",
          [(M, "                let waiting = attempt.heard.iter().any(Option::is_none);",
            "                let waiting = attempt.asking.iter().any(Option::is_some);")],
          "reorder: admission may end before a module is asked, as long as no ask is in flight (S-VERIFY-08: 'a pass ... on each module', #181)"),
    Plant("a-rejection-is-final-only-under-its-reviewer-version", "check --size=default",
          [(M, "                let again = matches!(attempt.heard[m], Some(Heard::Said(Said::Reject, _))) && !self.has(FINAL);",
            "                let again = matches!(attempt.heard[m], Some(Heard::Said(Said::Reject, v)) if Some(v) != s.reviewer)\n                    || (matches!(attempt.heard[m], Some(Heard::Said(Said::Reject, _))) && !self.has(FINAL));")],
          "guard weakened: a module rejected under one reviewer version is asked again once a new version is configured, in the same proposal (S-VERIFY-08: 'final for that proposal')"),
    Plant("a-crash-forgets-the-start", "check --size=default",
          [(M, "                next.crashes += 1;\n                next.life += 1;\n",
            "                next.crashes += 1;\n                next.life += 1;\n                for one in next.proposals.iter_mut() {\n                    if matches!(one.standing, Standing::Started(_)) {\n                        one.standing = Standing::Proposed;\n                        one.attempt = None;\n                    }\n                }\n")],
          "message dropped: a holder's crash loses admission's journaled start, so a new holder begins the proposal's admission again (S-VERIFY-01: 'a start with no end ends unknown and the proposal is refused'; S-VERIFY-08's finality)"),
    Plant("ends-unknown-while-its-holder-runs", "check --size=default",
          [(M, "                if (life == s.life && self.has(LATER)) || !self.has(UNKNOWN) {", "                if (life == s.life && false) || !self.has(UNKNOWN) {")],
          "guard weakened: an admission is journaled unknown, and so refused, while the holder that began it still runs (S-VERIFY-01: refused only 'for a false or unproven claim or a failed gate step'). The guard is this model's rule only_a_later_holder_ends_a_start_unknown, so the plant's text is that line's"),
    Plant("the-deadline-never-fires", "check --size=default",
          [(M, "                let version = attempt.asking[module as usize].take()?;",
            "                if said == Said::Nothing {\n                    return None;\n                }\n                let version = attempt.asking[module as usize].take()?;")],
          "message dropped: the deadline's answer, Nothing, never comes, so an ask to a reviewer that doesn't answer waits for good (S-VERIFY-08: 'no reviewer configured or reachable refuses it with a typed reason')"),
    Plant("replay-asks-again-after-a-silence", "check --size=default",
          [(M, "        stored.is_some_and(|one| self.has(STORED) && (self.has(ANY_VERSION) || one.version() == configured))",
            "        stored.is_some_and(|one| !matches!(one, Heard::Said(Said::Nothing, _)) && self.has(STORED) && (self.has(ANY_VERSION) || one.version() == configured))")],
          "guard weakened: a replay or a re-admission takes a stored answer, except a silence, which it asks again (S-VERIFY-08: 'each answer is stored ... so replay and background re-admission never ask again')"),
    Plant("readmission-keeps-the-old-verdict", "check --size=default",
          [(M, READMIT_VERDICT, KEEPS_THE_OLD_VERDICT)],
          "rule out: a background re-admission after a verifier change keeps the first verdict and runs nothing new (S-EVOLVE-12, S-VERIFY-08). The verdict line names the verifier it judges under here"),
    Plant("readmission-keeps-the-old-verdict-new-verifier-refuses", "check --size=new-verifier-refuses",
          [(M, READMIT_VERDICT, KEEPS_THE_OLD_VERDICT)],
          "the same, at this model's size where the new verifier's steps refuse the bundle (the round edited that size into the copy)"),
]

if __name__ == "__main__":
    harness.STATERIGHT = HERE.parent
    harness.load = lambda model: sys.modules[__name__]
    sys.argv[1:1] = [HERE.name]
    harness.main()
