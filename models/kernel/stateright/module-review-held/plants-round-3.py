"""Plant round 3 on module-review-held: plants by an agent that wrote none of this model, run by ../plant-round-3/plants.py.

Each plant is an exact edit of this model's source on a scratch copy, run at each size the README lists. RESULTS-round-3.md
says what each found. Written before this model's own plants.py, and plant-round-2's module-review plants, were read.
"""

SIZES = [
    "--size=default",
    "--size=one",
    "--size=two-reviewers",
    "--size=three",
    "--size=new-verifier-refuses",
]

M = "src/model.rs"

PLANTS = [
    Plant("control", "check", [], "no plant: every property holds; which witnesses are reached at which size", SIZES),
    # A wrong rule: a module asked before any reviewer was configured counts as reviewed once another module was.
    Plant(
        "no-reviewer-on-one-module-is-forgiven-once-another-was-reviewed",
        "check",
        [(M, "Some(Heard::NoReviewer) => why.no_reviewer |= self.has(NO_REVIEWER),",
          "Some(Heard::NoReviewer) => why.no_reviewer |= self.has(NO_REVIEWER) && !heard.iter().any(|h| matches!(h, Some(Heard::Said(..)))),")],
        "S-VERIFY-08 (admitted only with a pass from the configured reviewer on each module; no reviewer configured refuses with "
        "a typed reason): a reviewer configured mid-admission, and the module asked before it read as clean",
        SIZES,
    ),
    # A step changed: a silence is retried until the reviewer answers, so a reviewer gone for good holds the proposal for ever.
    Plant(
        "a-silence-is-asked-again-until-answered",
        "check",
        [
            (M, "let again = matches!(attempt.heard[m], Some(Heard::Said(Said::Reject, _))) && !self.has(FINAL);",
             "let again = (matches!(attempt.heard[m], Some(Heard::Said(Said::Reject, _))) && !self.has(FINAL)) || matches!(attempt.heard[m], Some(Heard::Said(Said::Nothing, _)));"),
            (M, "let waiting = attempt.heard.iter().any(Option::is_none);",
             "let waiting = attempt.heard.iter().any(|one| one.is_none() || matches!(one, Some(Heard::Said(Said::Nothing, _))));"),
        ],
        "S-VERIFY-08 (no reviewer reachable refuses it with a typed reason), S-VERIFY-01 (an unreachable reviewer counts as a "
        "failed step): the deadline's silence is asked again, and admission ends only on a pass or a rejection",
        SIZES,
    ),
    # A wrong rule: a replay runs the current verifier's steps.
    Plant(
        "a-replay-runs-the-current-verifier",
        "check",
        [(M, "next.replay_differed |= self.verdict(proposal.bundle, record.verifier, &heard) != record.verdict;",
          "next.replay_differed |= self.verdict(proposal.bundle, s.verifier, &heard) != record.verdict;")],
        "S-COMMIT-05 (replay never re-runs guards, rules or a newer bundle), S-VERIFY-08 (replay asks nothing again): a replay "
        "judges the stored answers under the verifier configured now",
        SIZES,
    ),
    # A guard weakened: an approval may pass a refusal that wasn't the reviewer's rejection.
    Plant(
        "an-approval-passes-a-refusal-for-no-reviewer",
        "check",
        [(M, "if why.step || record.approved || self.has(APPROVAL) {",
          "if why.step || record.approved || (self.has(APPROVAL) && why.rejected.contains(&true)) {")],
        "S-VERIFY-08 (admitted only with a pass on each module; no reviewer configured or reachable refuses): 'never passed by "
        "any approval' read as for a rejection only, so an owner's approval passes a refusal for no reviewer or a silence",
        SIZES,
    ),
    # A step widened: a later holder journals unknown a proposal it never began.
    Plant(
        "a-later-holder-ends-an-unbegun-proposal-unknown",
        "check",
        [(M, "let Standing::Started(life) = proposal.standing else { return None };",
          "let life = match proposal.standing {\n                    Standing::Started(life) => life,\n                    Standing::Proposed if s.crashes > 0 => s.life - 1,\n                    _ => return None,\n                };")],
        "S-VERIFY-01 (a start with no end ends unknown; a proposal's holder runs admission), S-WORK-07: at a takeover each "
        "proposal with no verdict is journaled unknown, one not yet begun included, so a good bundle is refused with no admission",
        SIZES,
    ),
    # A wrong fence: the new holder takes over the running admission as its own.
    Plant(
        "a-crash-hands-the-running-admission-to-the-new-holder",
        "check",
        [(M, """                next.crashes += 1;
                next.life += 1;
""", """                next.crashes += 1;
                next.life += 1;
                for proposal in &mut next.proposals {
                    if let Some(attempt) = proposal.attempt.as_mut() {
                        attempt.life = next.life;
                    }
                }
""")],
        "S-VERIFY-01, S-WORK-07 (a start with no end ends unknown; the end is the holder's that began it): the admission task "
        "takes the current holder's epoch for its end, so the replaced run's end is journaled under the new holder",
        SIZES,
    ),
    # A wrong rule: an answer stored under the version configured when it was heard.
    Plant(
        "an-answer-is-stored-under-the-version-configured-when-heard",
        "check",
        [(M, "attempt.heard[module as usize] = Some(Heard::Said(said, version));",
          "attempt.heard[module as usize] = Some(Heard::Said(said, s.reviewer.unwrap_or(version)));")],
        "S-VERIFY-08 (each answer stored under the reviewer's version), decision 157's reading (an answer counts under the "
        "version it was asked of): the verdict record names the version configured at the answer, not the one asked",
        SIZES,
    ),
    # A wrong rule: a stored silence isn't read as an answer, so a replay asks again.
    Plant(
        "a-replay-asks-again-where-it-heard-nothing",
        "check",
        [(M, "stored.is_some_and(|one| self.has(STORED) && (self.has(ANY_VERSION) || one.version() == configured))",
          "stored.is_some_and(|one| !matches!(one, Heard::Said(Said::Nothing, _)) && self.has(STORED) && (self.has(ANY_VERSION) || one.version() == configured))")],
        "S-VERIFY-08 (each answer stored, so replay and re-admission never ask again): a deadline's silence is taken for no "
        "answer, and a replay of a refusal for an unreachable reviewer asks the reviewer afresh",
        SIZES,
    ),
]

# Probes: the readings RESULTS-round-3.md proposes for the plants above that no property caught, as properties and ghosts added
# to a scratch copy. Each must hold on the model as it stands and fail on the plant it answers.
P = "src/props.rs"
PROBE = [
    (M, """    pub readmission_admitted_a_step_refusal: bool,
}""", """    pub readmission_admitted_a_step_refusal: bool,
    /// Probe ghost: a proposal never begun was journaled unknown.
    pub unknown_with_no_start: bool,
    /// Probe ghost: an answer was stored under another version than the one it was asked of.
    pub answer_stored_off_its_ask: bool,
}"""),
    (M, """            readmission_admitted_a_step_refusal: false,
        };""", """            readmission_admitted_a_step_refusal: false,
            unknown_with_no_start: false,
            answer_stored_off_its_ask: false,
        };"""),
    (M, """                proposal.standing = Standing::Unknown;
                next.unknown_under_its_own_holder |= life == s.life;""", """                proposal.standing = Standing::Unknown;
                next.unknown_under_its_own_holder |= life == s.life;
                next.unknown_with_no_start |= s.proposals[p as usize].standing == Standing::Proposed;"""),
    (M, """                proposal.rejection_heard |= said == Said::Reject;""", """                let off = attempt.heard[module as usize] != Some(Heard::Said(said, version));
                proposal.rejection_heard |= said == Said::Reject;
                next.answer_stored_off_its_ask |= off;"""),
    # an_admission_ends_under_the_holder_that_began_it, read from the journaled start, not from the run's own word.
    (M, """                proposal.attempt = None;
                proposal.standing = Standing::Judged(Record {""", """                let started_under_another = matches!(proposal.standing, Standing::Started(life) if life != s.life);
                proposal.attempt = None;
                proposal.standing = Standing::Judged(Record {"""),
    (M, "                next.ended_under_another_holder |= replaced;",
     "                next.ended_under_another_holder |= replaced || started_under_another;"),
    (P, """        Property::always("a_proposal_ends_unknown_only_once_its_holder_changed", a_proposal_ends_unknown_only_once_its_holder_changed),
""", """        Property::always("a_proposal_ends_unknown_only_once_its_holder_changed", a_proposal_ends_unknown_only_once_its_holder_changed),
        Property::always("a_fully_heard_admission_can_end", |m: &ModuleReview, s: &State| {
            s.proposals.iter().enumerate().all(|(p, one)| {
                let Some(attempt) = &one.attempt else { return true };
                let ready = one.standing == Standing::Started(attempt.life)
                    && attempt.life == s.life
                    && attempt.heard.iter().all(Option::is_some)
                    && attempt.asking.iter().all(Option::is_none);
                !ready
                    || <ModuleReview as stateright::Model>::next_state(m, s, Step::End(p as u8))
                        .is_some_and(|t| matches!(t.proposals[p].standing, Standing::Judged(_)))
            })
        }),
        Property::always("a_proposal_ends_unknown_only_from_a_start", |_: &ModuleReview, s: &State| !s.unknown_with_no_start),
        Property::always("each_answer_is_stored_under_the_version_it_was_asked_of", |_: &ModuleReview, s: &State| {
            !s.answer_stored_off_its_ask
        }),
"""),
]
_by = {p.name: p for p in PLANTS}
PLANTS += [Plant("probe-control", "check", PROBE, "probe: the four proposed readings, on the model as it stands", SIZES)] + [
    Plant(f"probe-{name}", "check", _by[name].edits + PROBE, "probe: the proposed readings, on the plant they answer", SIZES)
    for name in [
        "a-silence-is-asked-again-until-answered",
        "a-later-holder-ends-an-unbegun-proposal-unknown",
        "a-crash-hands-the-running-admission-to-the-new-holder",
        "an-answer-is-stored-under-the-version-configured-when-heard",
    ]
]
