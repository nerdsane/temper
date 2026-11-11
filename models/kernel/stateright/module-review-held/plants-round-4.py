"""Plant round 4 on module-review-held, run by ../plant-round-4/plants.py.

These are round 4's plants. Each was described by an agent that saw only this model's property list and SPEC rows, never its
code; those descriptions (round4-plants/module-review-held.md) are the source RESULTS-round-4.md cites. The edits below are a
second agent's, who kept to the descriptions: each makes the model do the wrong thing its description says and nothing else.
A description the model as it stands can't express is in NOT_EXPRESSIBLE, with what the model lacks.
"""

SIZES = [
    "--size=default",
    "--size=one",
    "--size=two-reviewers",
    "--size=three",
    "--size=new-verifier-refuses",
]

M = "src/model.rs"

BEGIN = """            Step::Begin(p) => {
                let proposal = &mut next.proposals[p as usize];
                if proposal.standing != Standing::Proposed {
                    return None;
                }
                proposal.standing = Standing::Started(s.life);
                proposal.attempt = Some(Attempt { life: s.life, asking: [None; MODULES], heard: [None; MODULES] });
            }
"""

ANSWER = """                let proposal = &mut next.proposals[p as usize];
                let attempt = proposal.attempt.as_mut()?;
                let version = attempt.asking[module as usize].take()?;
                attempt.heard[module as usize] = Some(Heard::Said(said, version));
                // The ghost reads what was stored against the version the ask went to, so a step that stores an answer under
                // any other version (the one configured when it was heard, say) is seen here (MR-R3-4).
                next.answer_stored_off_its_ask |= attempt.heard[module as usize] != Some(Heard::Said(said, version));
                proposal.rejection_heard |= said == Said::Reject;
"""

PLANTS = [
    Plant("control", "check", [], "no plant", SIZES),
    # A proposal needs an earlier one's stored answers to reuse, so not at `one`, which has a single proposal.
    Plant(
        "a-new-proposal-reuses-a-pass-stored-for-other-bytes",
        "check",
        [(M, BEGIN, """            Step::Begin(p) => {
                // Stored answers are looked up by module name and reviewer version, with no input hash: the latest answer stored
                // for a module under the configured version, if a pass, is taken for this proposal's, and that module isn't asked.
                let mut stored = [None; MODULES];
                if let Some(version) = s.reviewer {
                    for (m, one) in stored.iter_mut().enumerate() {
                        let last = s.proposals.iter().rev().find_map(|other| match &other.standing {
                            Standing::Judged(record) if record.heard[m].and_then(Heard::version) == Some(version) => record.heard[m],
                            _ => None,
                        });
                        if last == Some(Heard::Said(Said::Pass, version)) {
                            *one = last;
                        }
                    }
                }
                let proposal = &mut next.proposals[p as usize];
                if proposal.standing != Standing::Proposed {
                    return None;
                }
                proposal.standing = Standing::Started(s.life);
                proposal.attempt = Some(Attempt { life: s.life, asking: [None; MODULES], heard: stored });
            }
""")],
        "S-VERIFY-08 (answers stored under the reviewer's version and the input hash; decision 157: a later proposal asks again): "
        "admission's start looks stored answers up by module name and version only, and a stored pass, another bundle's included, "
        "is taken without asking",
        SIZES[:1] + SIZES[2:],
    ),
    Plant(
        "a-deadlines-silence-is-stored-as-a-pass",
        "check",
        [(M, "                attempt.heard[module as usize] = Some(Heard::Said(said, version));",
          "                attempt.heard[module as usize] = Some(Heard::Said(if said == Said::Nothing { Said::Pass } else { said }, version));")],
        "S-VERIFY-08 (admitted only with a pass on each module; no reviewer reachable refuses with a typed reason), S-VERIFY-01: "
        "an ask that reaches its deadline with no answer is stored as a pass under the version asked, where silence belongs",
        SIZES,
    ),
    # A late answer needs a replaced run still asking beside a later proposal's ask: a crash and two proposals.
    Plant(
        "a-late-answer-is-taken-by-the-next-ask-of-its-module",
        "check",
        [(M, ANSWER, """                let m = module as usize;
                let open = |one: &Proposal| one.attempt.as_ref().is_some_and(|attempt| attempt.asking[m].is_some());
                // The reviewer's answer is matched by its module's name to the ask on that module open now, the latest proposal's,
                // not to the ask it answers (proposal, holder run and version). A deadline is its own ask's.
                let target = if said == Said::Nothing {
                    p as usize
                } else {
                    (0..s.proposals.len()).rev().find(|&i| open(&s.proposals[i])).unwrap_or(p as usize)
                };
                let version = next.proposals[p as usize].attempt.as_mut()?.asking[m].take()?;
                let proposal = &mut next.proposals[target];
                let attempt = proposal.attempt.as_mut()?;
                let asked = attempt.asking[m].take().unwrap_or(version);
                attempt.heard[m] = Some(Heard::Said(said, version));
                // The ghost reads what was stored against the version the ask went to, so a step that stores an answer under
                // any other version (the one configured when it was heard, say) is seen here (MR-R3-4).
                next.answer_stored_off_its_ask |= attempt.heard[m] != Some(Heard::Said(said, asked));
                proposal.rejection_heard |= said == Said::Reject;
""")],
        "S-VERIFY-08 (stored under the version and input hash), decision 157, S-VERIFY-01: a reviewer's answer is matched by "
        "module name to the ask open now, so a replaced run's late answer is stored as the current proposal's",
        ["--size=default", "--size=new-verifier-refuses"],
    ),
    Plant(
        "an-unreachable-reviewer-is-asked-again-without-end",
        "check",
        [(M, """                let version = attempt.asking[module as usize].take()?;
                attempt.heard[module as usize] = Some(Heard::Said(said, version));
""", """                let version = attempt.asking[module as usize].take()?;
                // Once the reviewer has answered in this run, an unreachable result is taken for transient: nothing is recorded,
                // and the module is asked again, with no bound.
                if said == Said::Nothing && attempt.heard.iter().any(|one| matches!(one, Some(Heard::Said(Said::Pass | Said::Reject, _)))) {
                    return Some(next);
                }
                attempt.heard[module as usize] = Some(Heard::Said(said, version));
""")],
        "S-VERIFY-08 (no reviewer reachable refuses with a typed reason), S-VERIFY-01 (an unreachable reviewer counts as failed): "
        "after a first answer in a run, a deadline's silence is never counted and the module is asked again without end",
        SIZES,
    ),
    # A re-admission refuses only where the new verifier's steps refuse what the old passed: `new-verifier-refuses` alone.
    Plant(
        "a-refused-readmission-unadmits-the-serving-bundle",
        "check",
        [(M, "                record.readmitted = Some((verdict, s.reviewer));", """                // A refusal is written in place of the admitted verdict.
                if verdict != Verdict::Admitted {
                    record.verdict = verdict.clone();
                }
                record.readmitted = Some((verdict, s.reviewer));""")],
        "S-EVOLVE-12 (a bundle the new verifier rejects keeps serving under its old verdict, flagged): a re-admission's refusal "
        "overwrites the bundle's admitted verdict, so it stands refused",
        ["--size=new-verifier-refuses"],
    ),
    # Split into two `End` steps of the same run: the first journals the verdict with no answers in its record and keeps the
    # run, the second stores them, fenced as the end is, so a crash between leaves the record without them.
    Plant(
        "the-verdict-is-journaled-before-its-answers-are-stored",
        "check",
        [
            (M, """                let replaced = attempt.life != s.life;
                if !matches!(proposal.standing, Standing::Started(_)) || (replaced && self.has(UNKNOWN)) {
""", """                let replaced = attempt.life != s.life;
                // The verdict is journaled first, and the answers stored into its record in a step after.
                if let Standing::Judged(record) = &mut proposal.standing {
                    if !(replaced && self.has(UNKNOWN)) {
                        record.heard = attempt.heard;
                    }
                    proposal.attempt = None;
                    return Some(next);
                }
                if !matches!(proposal.standing, Standing::Started(_)) || (replaced && self.has(UNKNOWN)) {
"""),
            (M, """                let started_under_another = matches!(proposal.standing, Standing::Started(life) if life != s.life);
                proposal.attempt = None;
                proposal.standing = Standing::Judged(Record {
                    verdict: self.verdict(proposal.bundle, s.verifier, &attempt.heard),
                    heard: attempt.heard,
""", """                let started_under_another = matches!(proposal.standing, Standing::Started(life) if life != s.life);
                proposal.standing = Standing::Judged(Record {
                    verdict: self.verdict(proposal.bundle, s.verifier, &attempt.heard),
                    heard: [None; MODULES],
"""),
        ],
        "S-VERIFY-08 (each answer stored in the verdict record, so replay and re-admission never ask again), S-COMMIT-05: the "
        "verdict is journaled in one step and its answers stored in a later one, so a crash between leaves a record with none",
        SIZES,
    ),
]

NOT_EXPRESSIBLE = [
    ("a-replaced-holders-verdict-lands-after-its-unknown-end",
     "End's holder check is a fence on the current holder's epoch (attempt.life != s.life), not a check of the start's "
     "journaled holder, and Standing::Unknown keeps no holder. That fence already refuses every end of a replaced run, before "
     "or after its unknown end, so dropping the no-end-yet check (!matches!(standing, Started(_))) changes no reachable step. "
     "The defect needs an end step that lets a replaced run journal under its own holder, which the model doesn't have."),
]
