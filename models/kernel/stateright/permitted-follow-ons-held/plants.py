#!/usr/bin/env -S python3 -I
"""The second plant round's plants on permitted-follow-ons (../plant-round-2/plants/permitted-follow-ons.py), each aimed at
this model, run by the round's own harness (../plant-round-2/plants.py): each plant is the same exact edit to a scratch copy of
models/kernel/stateright, so no model's folder changes, and each property that fails is searched again for its shortest run.
RESULTS.md says what each found. On a workspace, never on the laptop:

    python3 -I models/kernel/stateright/permitted-follow-ons-held/plants.py [plant name ...]
    python3 -I models/kernel/stateright/permitted-follow-ons-held/plants.py --list

PLANT_HARNESS names the harness where this tree has none yet (the round's branch, work/plant-round-2, until it lands).

A plant's text is the round's where this model's text is the same. Where this model changed the text a plant edits, the plant
makes the same change to the new text, and its `aims` says so. The round's two proposed properties and its owner-revocation
step are parts of this model now, so its `+proposed` and `+owner-revocable` runs are these plants as they stand.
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
    Plant("control", "check --size=default", [], "no plant: the model as it stands"),
    Plant("control-revocation", "check --size=revocation", [], "no plant, with one grant taken back"),
    Plant("control-comes-back", "check --size=comes-back", [], "no plant, three grant changes, a grant given back among them"),
    Plant("control-bounds-lifted", "check --size=revocation --set REVOCATIONS=4", [],
          "lift a bound: no plant, four grant changes"),
    Plant("obligation-dropped", "check --size=default",
          [(M, "        let permitted = armers.iter().all(|armer| bundle.pass.lets(*armer));",
            "        let permitted = armers.iter().all(|armer| bundle.pass.lets(*armer) || true);")],
          "rule out: SPEC's planted defect, admission drops the follow-on obligation altogether, so L2-045's bundle is admitted (S-AUTH-06)"),
    Plant("obligation-asks-only-the-member", "check --size=default",
          [(M, "                Allows::Both => &[Who::Owner, Who::Member],", "                Allows::Both => &[Who::Member],")],
          "guard weakened: for a bundle anyone may arm, admission asks of the member alone, the mirror of L2-045 (S-AUTH-06: 'any principal the policy lets arm')"),
    Plant("authorizer-ignores-a-revocation", "check --size=revocation",
          [(M, "        s.bundle.pass.lets(who) && (who != Who::Member || s.member_holds_its_role)",
            "        s.bundle.pass.lets(who) && (who != Who::Member || s.member_holds_its_role || true)")],
          "guard weakened: at fire the authorizer reads the statement and not what the member holds now (S-AUTH-06: 'at fire time the follow-on still passes the one authorizer', S-AUTH-04)"),
    Plant("authorizer-reads-the-grant-as-it-was-at-arming", "check --size=revocation",
          [(M, "    pub refusal_journaled: bool,\n}", "    pub refusal_journaled: bool,\n    pub held_at_arming: bool,\n}"),
           (M, "                            refusal_journaled: false,\n", "                            refusal_journaled: false,\n                            held_at_arming: true,\n"),
           (M, "                next.status = Status::Armed(who);\n", "                next.status = Status::Armed(who);\n                next.held_at_arming = s.member_holds_its_role;\n"),
           (M, "                if self.policy_permits(s, who) {",
            "                if s.bundle.pass.lets(who) && (who != Who::Member || s.held_at_arming) {")],
          "reorder: the authorizer's decision is taken at arming and applied at fire, so a grant revoked in between still passes (S-AUTH-06, S-AUTH-04). "
          "Its last edit names this model's call, self.policy_permits, where the round's named Self::policy_permits"),
    Plant("authorizer-at-fire-asks-the-arming-statement", "check --size=revocation",
          [(M, "        s.bundle.pass.lets(who) && (who != Who::Member || s.member_holds_its_role)",
            "        s.bundle.arm.lets(who) && (who != Who::Member || s.member_holds_its_role)")],
          "guard weakened: at fire the authorizer asks the arming statement, not the follow-on's (S-AUTH-04)"),
    Plant("refused-fire-leaves-the-record-armed", "check --size=revocation --without=undecided_is_refused",
          [(M, """                } else {
                    next.status = Status::Stuck;
                }""", """                } else {
                    return None;
                }""")],
          "rule out, with the stuck state in another shape: a bundle with no declared path is admitted, and a refused fire leaves the timer armed and the record where it was, which the model does not label Stuck (S-AUTH-06: 'never leaves its record stuck')"),
    Plant("declared-path-step-dropped", "check --size=revocation",
          [(M, """                } else if s.bundle.refused_path {
                    next.status = Status::RefusedPath;""", """                } else if s.bundle.refused_path {
                    return None;
                    next.status = Status::RefusedPath;""")],
          "message dropped: a fire the authorizer refuses is lost, so the declared path is never taken and the record stays armed (S-AUTH-06: 'takes its declared path with its refusal journaled')"),
    Plant("owner-armed-bundles-need-no-path", "check --size=revocation",
          [(M, "        let safe_when_refused = bundle.refused_path || !self.has(\"undecided_is_refused\");",
            "        let safe_when_refused = bundle.refused_path || !self.has(\"undecided_is_refused\") || bundle.arm == Allows::Owners;")],
          "guard weakened: admission asks for a declared path only where a member can arm, as if an owner's grant could not be taken back (decision 157's reading of S-AUTH-06)"),
    Plant("a-refusal-is-journaled-only-for-a-revocation", "check --size=revocation",
          [(M, "                    next.refusal_journaled = self.has(\"a_refusal_at_fire_is_journaled\");",
            "                    next.refusal_journaled = self.has(\"a_refusal_at_fire_is_journaled\") && !s.member_holds_its_role;")],
          "guard weakened: a refusal at fire is journaled only when the member's role was revoked, not for any other refusal (S-AUTH-06, S-WORK-09)"),
    Plant("a-role-comes-back", "check --size=revocation --set REVOCATIONS=2",
          [(M, """                if !s.member_holds_its_role || s.revocations >= self.size.revocations {
                    return None;
                }
                next.member_holds_its_role = false;""", """                if s.revocations >= self.size.revocations {
                    return None;
                }
                next.member_holds_its_role = !s.member_holds_its_role;""")],
          "bound lifted, no defect: the round's way of giving a role back, a revocation that toggles (S-AUTH-06: 'in every reachable state where it can fire')"),
]

# The round's plants at the sizes its own `+owner-revocable` runs had, two grant changes, and at `comes-back`.
by_name = {p.name: p for p in PLANTS}
PLANTS += [
    Plant(f"{name}-two-changes", "check --size=revocation --set REVOCATIONS=2", by_name[name].edits, by_name[name].aims + "; two grant changes")
    for name in ["owner-armed-bundles-need-no-path", "authorizer-ignores-a-revocation", "authorizer-at-fire-asks-the-arming-statement"]
] + [
    Plant(f"{name}-comes-back", "check --size=comes-back", by_name[name].edits, by_name[name].aims + "; three grant changes, one given back")
    for name in ["authorizer-reads-the-grant-as-it-was-at-arming", "authorizer-at-fire-asks-the-arming-statement", "a-refusal-is-journaled-only-for-a-revocation"]
]

if __name__ == "__main__":
    harness.STATERIGHT = HERE.parent
    harness.load = lambda model: sys.modules[__name__]
    sys.argv[1:1] = [HERE.name]
    harness.main()
