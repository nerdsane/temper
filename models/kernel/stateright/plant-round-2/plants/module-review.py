"""module-review: S-VERIFY-08's review step in the install checks, with S-VERIFY-01's start and end."""

M = "src/model.rs"
SILENCE = "                Some(Heard::Said(Said::Nothing, _)) => why.unreachable |= self.has(NO_REVIEWER),"
APPROVE = "                if why.step || record.approved || self.has(APPROVAL) {"
READMIT_VERDICT = "                let verdict = self.verdict(proposal.bundle, s.verifier, &heard);"
STEPS_PASS = "            steps_pass: vec![[true, true], [false, false]],"
# A size where the new verifier's steps refuse the bundle the old one passed, so a re-admission has something to refuse for.
VERIFIER_REFUSES = (M, STEPS_PASS, "            steps_pass: vec![[true, false], [false, false]],")

PLANTS = [
    Plant("control", "check --size=default", [], "no plant: the model as it stands"),
    Plant("control-one", "check --size=one", [], "no plant, one proposal"),
    Plant("control-two-reviewers", "check --size=two-reviewers", [], "no plant, two new reviewers"),
    Plant("control-three", "check --size=three", [], "no plant, three proposals"),
    Plant("control-bounds-lifted", "check --size=one --set CRASHES=2 --set REVIEWER_CHANGES=2", [],
          "lift a bound: no plant, two crashes and two new reviewers on one proposal"),
    Plant("control-new-verifier-refuses", "check --size=default", [VERIFIER_REFUSES],
          "no defect, a size the model lacks: the new verifier's steps refuse the bundle the old one passed (S-EVOLVE-12's re-admission)"),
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
          [(M, "                if life == s.life || !self.has(UNKNOWN) {", "                if (life == s.life && false) || !self.has(UNKNOWN) {")],
          "guard weakened: an admission is journaled unknown, and so refused, while the holder that began it still runs (S-VERIFY-01: refused only 'for a false or unproven claim or a failed gate step')"),
    Plant("the-deadline-never-fires", "check --size=default",
          [(M, "                let version = attempt.asking[module as usize].take()?;",
            "                if said == Said::Nothing {\n                    return None;\n                }\n                let version = attempt.asking[module as usize].take()?;")],
          "message dropped: the deadline's answer, Nothing, never comes, so an ask to a reviewer that doesn't answer waits for good (S-VERIFY-08: 'no reviewer configured or reachable refuses it with a typed reason')"),
    Plant("replay-asks-again-after-a-silence", "check --size=default",
          [(M, "        stored.is_some_and(|one| self.has(STORED) && (self.has(ANY_VERSION) || one.version() == configured))",
            "        stored.is_some_and(|one| !matches!(one, Heard::Said(Said::Nothing, _)) && self.has(STORED) && (self.has(ANY_VERSION) || one.version() == configured))")],
          "guard weakened: a replay or a re-admission takes a stored answer, except a silence, which it asks again (S-VERIFY-08: 'each answer is stored ... so replay and background re-admission never ask again')"),
    Plant("readmission-keeps-the-old-verdict", "check --size=default",
          [(M, READMIT_VERDICT, "                let verdict = { let _ = &heard; record.verdict.clone() };")],
          "rule out: a background re-admission after a verifier change keeps the first verdict and runs nothing new (S-EVOLVE-12, S-VERIFY-08)"),
    Plant("readmission-keeps-the-old-verdict-new-verifier-refuses", "check --size=default",
          [VERIFIER_REFUSES, (M, READMIT_VERDICT, "                let verdict = { let _ = &heard; record.verdict.clone() };")],
          "the same, at a size where the new verifier's steps refuse the bundle (S-EVOLVE-12: re-admission under the new verifier)"),
]

# What this round proposes, tried in the scratch copy only: each shows a property or step that catches a plant above and holds on
# the model as it stands.
P = "src/props.rs"
GHOSTS = [
    (M, "    pub replayed_under_another_reviewer: bool,\n}",
     "    pub replayed_under_another_reviewer: bool,\n    pub unknown_under_its_own_holder: bool,\n    pub readmission_admitted_a_step_refusal: bool,\n    pub reviewer_gone: bool,\n}"),
    (M, "            replayed_under_another_reviewer: false,\n        };",
     "            replayed_under_another_reviewer: false,\n            unknown_under_its_own_holder: false,\n            readmission_admitted_a_step_refusal: false,\n            reviewer_gone: false,\n        };"),
]
UNKNOWN_ONLY_AFTER_A_CHANGE = [
    (M, "                proposal.standing = Standing::Unknown;\n",
     "                proposal.standing = Standing::Unknown;\n                next.unknown_under_its_own_holder |= life == s.life;\n"),
    (P, "        Property::always(\"a_readmission_refuses_only_for_the_new_verifier\", a_readmission_refuses_only_for_the_new_verifier),\n",
     "        Property::always(\"a_readmission_refuses_only_for_the_new_verifier\", a_readmission_refuses_only_for_the_new_verifier),\n"
     "        Property::always(\"proposed_a_proposal_ends_unknown_only_once_its_holder_changed\", |_: &ModuleReview, s: &State| !s.unknown_under_its_own_holder),\n"),
]
READMISSION_RUNS_THE_NEW_VERIFIER = [
    (M, "                let for_a_review = verdict != Verdict::Admitted && self.steps_pass(proposal.bundle, s.verifier);\n",
     "                let for_a_review = verdict != Verdict::Admitted && self.steps_pass(proposal.bundle, s.verifier);\n"
     "                let admitted_a_step_refusal = verdict == Verdict::Admitted && !self.steps_pass(proposal.bundle, s.verifier);\n"),
    (M, "                next.readmission_refused_for_a_review |= for_a_review;\n",
     "                next.readmission_refused_for_a_review |= for_a_review;\n                next.readmission_admitted_a_step_refusal |= admitted_a_step_refusal;\n"),
    (P, "        Property::always(\"a_readmission_refuses_only_for_the_new_verifier\", a_readmission_refuses_only_for_the_new_verifier),\n",
     "        Property::always(\"a_readmission_refuses_only_for_the_new_verifier\", a_readmission_refuses_only_for_the_new_verifier),\n"
     "        Property::always(\"proposed_a_readmission_refuses_what_the_new_verifiers_steps_refuse\", |_: &ModuleReview, s: &State| !s.readmission_admitted_a_step_refusal),\n"),
]
# A reviewer that can stop answering for good: after it, only the deadline's Nothing comes back.
REVIEWER_CAN_GO = [
    (M, "    NewVerifier,\n    /// An owner's or an agent's approval", "    NewVerifier,\n    ReviewerGone,\n    /// An owner's or an agent's approval"),
    (M, "        steps.extend([Step::Crash, Step::NewReviewer, Step::NewVerifier]);",
     "        steps.extend([Step::Crash, Step::NewReviewer, Step::NewVerifier, Step::ReviewerGone]);"),
    (M, "            Step::NewVerifier => {\n",
     "            Step::ReviewerGone => {\n                if s.reviewer_gone {\n                    return None;\n                }\n                next.reviewer_gone = true;\n            }\n            Step::NewVerifier => {\n"),
    (M, "                let version = attempt.asking[module as usize].take()?;",
     "                if s.reviewer_gone && said != Said::Nothing {\n                    return None;\n                }\n                let version = attempt.asking[module as usize].take()?;"),
]
by_name = {p.name: p for p in PLANTS}
PLANTS += [
    Plant("proposed-unknown-only-after-a-change-holds", "check --size=default", GHOSTS + UNKNOWN_ONLY_AFTER_A_CHANGE,
          "no defect: the proposed property, a proposal ends unknown only once its holder changed"),
    Plant("ends-unknown-while-its-holder-runs+proposed", "check --size=default",
          by_name["ends-unknown-while-its-holder-runs"].edits + GHOSTS + UNKNOWN_ONLY_AFTER_A_CHANGE,
          "ends-unknown-while-its-holder-runs, with that property"),
    Plant("proposed-readmission-property-holds", "check --size=default", [VERIFIER_REFUSES] + GHOSTS + READMISSION_RUNS_THE_NEW_VERIFIER,
          "no defect: the proposed property, a re-admission refuses what the new verifier's steps refuse, where they refuse"),
    Plant("readmission-keeps-the-old-verdict-new-verifier-refuses+proposed", "check --size=default",
          by_name["readmission-keeps-the-old-verdict-new-verifier-refuses"].edits + GHOSTS + READMISSION_RUNS_THE_NEW_VERIFIER,
          "readmission-keeps-the-old-verdict-new-verifier-refuses, with that property"),
    Plant("proposed-reviewer-can-go-holds", "check --size=default", GHOSTS + REVIEWER_CAN_GO,
          "no defect, a step the model lacks: the reviewer can stop answering for good, and only the deadline answers"),
    Plant("the-deadline-never-fires+reviewer-can-go", "check --size=default",
          by_name["the-deadline-never-fires"].edits + GHOSTS + REVIEWER_CAN_GO,
          "the-deadline-never-fires, where the reviewer can stop answering for good"),
]
