"""permitted-follow-ons: what S-AUTH-06's proof has to keep, over a family of bundles of one shape (L2-045's)."""

M = "src/model.rs"
ADMIT_ARMERS = """            match bundle.arm {
                Allows::Owners => &[Who::Owner],
                Allows::Members => &[Who::Member],
                Allows::Both => &[Who::Owner, Who::Member],
            }"""

PLANTS = [
    Plant("control", "check --size=default", [], "no plant: the model as it stands"),
    Plant("control-revocation", "check --size=revocation", [], "no plant, with a revocation"),
    Plant("control-bounds-lifted", "check --size=revocation --set REVOCATIONS=3", [],
          "lift a bound: no plant, three revocations allowed (the model's Revoke can fire once, since nothing gives the role back)"),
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
          "guard weakened: at fire the authorizer reads the statement and not what the armer holds now (S-AUTH-06: 'at fire time the follow-on still passes the one authorizer', S-AUTH-04)"),
    Plant("authorizer-reads-the-grant-as-it-was-at-arming", "check --size=revocation",
          [(M, "    pub refusal_journaled: bool,\n}", "    pub refusal_journaled: bool,\n    pub held_at_arming: bool,\n}"),
           (M, "                            refusal_journaled: false,\n", "                            refusal_journaled: false,\n                            held_at_arming: true,\n"),
           (M, "                next.status = Status::Armed(who);\n", "                next.status = Status::Armed(who);\n                next.held_at_arming = s.member_holds_its_role;\n"),
           (M, "                if Self::policy_permits(s, who) {",
            "                if s.bundle.pass.lets(who) && (who != Who::Member || s.held_at_arming) {")],
          "reorder: the authorizer's decision is taken at arming and applied at fire, so a grant revoked in between still passes (S-AUTH-06, S-AUTH-04)"),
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
          "guard weakened: a refusal at fire is journaled only when the role was revoked, not for any other refusal (S-AUTH-06, S-WORK-09)"),
    Plant("a-role-comes-back", "check --size=revocation --set REVOCATIONS=2",
          [(M, """                if !s.member_holds_its_role || s.revocations >= self.size.revocations {
                    return None;
                }
                next.member_holds_its_role = false;""", """                if s.revocations >= self.size.revocations {
                    return None;
                }
                next.member_holds_its_role = !s.member_holds_its_role;""")],
          "bound lifted, no defect: a grant can be revoked and given back, so a fire can meet either (S-AUTH-06: 'in every reachable state where it can fire')"),
]

# What this round proposes, tried in the scratch copy only, so the findings below show a property that catches them and holds
# on the model as it stands. (1) A ghost the fire itself sets from the grants it meets, not from the rule's branch: a follow-on
# that passes had, at fire, the role it needs. (2) "Stuck" by its shape, not by the model's label: an armed record's fire moves it.
P = "src/props.rs"
PROPOSED = [
    (M, "    pub through_with_no_permit: bool,\n", "    pub through_with_no_permit: bool,\n    pub passed_without_the_role: bool,\n"),
    (M, "                            through_with_no_permit: false,\n", "                            through_with_no_permit: false,\n                            passed_without_the_role: false,\n"),
    (M, "                    next.status = Status::Passed;\n                } else if !self.has(\"a_timer_fire_requires_authorization\") {",
     "                    next.status = Status::Passed;\n                    next.passed_without_the_role |= !(s.bundle.pass.lets(who) && (who != Who::Member || s.member_holds_its_role));\n                } else if !self.has(\"a_timer_fire_requires_authorization\") {"),
    (P, "        Property::always(\"a_refused_path_is_journaled\", a_refused_path_is_journaled),\n",
     "        Property::always(\"a_refused_path_is_journaled\", a_refused_path_is_journaled),\n"
     "        Property::always(\"proposed_a_follow_on_passes_only_with_the_role_it_needs_at_fire\", |_: &M, s: &State| !s.passed_without_the_role),\n"
     "        Property::always(\"proposed_an_armed_record_is_moved_by_its_fire\", |m: &M, s: &State| {\n"
     "            s.status != Status::Stuck && (!matches!(s.status, Status::Armed(_)) || stateright::Model::next_state(m, s, Step::Fire).is_some_and(|t| t.status != s.status))\n"
     "        }),\n"),
]
OWNER_REVOCABLE = [
    (M, "    pub member_holds_its_role: bool,\n", "    pub member_holds_its_role: bool,\n    pub owner_holds_its_role: bool,\n"),
    (M, "                            member_holds_its_role: true,\n", "                            member_holds_its_role: true,\n                            owner_holds_its_role: true,\n"),
    (M, "    Revoke,\n}", "    Revoke,\n    RevokeOwner,\n}"),
    (M, "Step::Fire, Step::Revoke]);", "Step::Fire, Step::Revoke, Step::RevokeOwner]);"),
    (M, "        s.bundle.pass.lets(who) && (who != Who::Member || s.member_holds_its_role)",
     "        s.bundle.pass.lets(who) && (who != Who::Member || s.member_holds_its_role) && (who != Who::Owner || s.owner_holds_its_role)"),
    (M, "            Step::Revoke => {", "            Step::RevokeOwner => {\n                if !s.owner_holds_its_role || s.revocations >= self.size.revocations {\n                    return None;\n                }\n                next.owner_holds_its_role = false;\n                next.revocations += 1;\n            }\n            Step::Revoke => {"),
]
by_name = {p.name: p for p in PLANTS}
PLANTS += [
    Plant("proposed-properties-hold", "check --size=revocation", PROPOSED, "no defect: the two proposed properties, on the model as it stands"),
    Plant("proposed-properties-hold-a-role-comes-back", "check --size=revocation --set REVOCATIONS=2",
          by_name["a-role-comes-back"].edits + PROPOSED, "no defect: the proposed properties, with a grant revoked and given back"),
] + [
    Plant(f"{name}+proposed", by_name[name].args, by_name[name].edits + PROPOSED, f"{name}, with the two proposed properties")
    for name in ["authorizer-ignores-a-revocation", "authorizer-reads-the-grant-as-it-was-at-arming", "refused-fire-leaves-the-record-armed", "declared-path-step-dropped"]
] + [
    Plant("owner-revocable", "check --size=revocation --set REVOCATIONS=2", OWNER_REVOCABLE,
          "no defect, a step the model lacks: an owner's grant can be taken back too (another owner removes them)"),
    Plant("owner-armed-bundles-need-no-path+owner-revocable", "check --size=revocation --set REVOCATIONS=2",
          by_name["owner-armed-bundles-need-no-path"].edits + OWNER_REVOCABLE, "owner-armed-bundles-need-no-path, where an owner's grant can be taken back"),
]
