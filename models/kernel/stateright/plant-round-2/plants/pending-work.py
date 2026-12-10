"""pending-work: S-WORK-17's retry, cancel and fail of pending work, racing that work, with S-WORK-09's journaled outcome."""

M = "src/model.rs"
P = "src/props.rs"
FIRST_PROP = '        Property::always("no_work_leaves_with_nothing_journaled", no_work_leaves_with_nothing_journaled),'


def prop(name, body):
    """A candidate property, `probe_<name>`: offered, not a change to the model."""
    return (P, FIRST_PROP, f'        Property::always("probe_{name}", {body}),\n{FIRST_PROP}')


def ghost(name):
    return [
        (M, "    pub fired_early: bool,\n}", "    pub fired_early: bool,\n    pub ghost: bool,\n}"),
        (M, "            fired_early: false,\n", "            fired_early: false,\n            ghost: false,\n"),
        prop(name, "|_: &PendingWork, s: &State| !s.ghost"),
    ]


# Each move that ends work is followed, in its commit, by that work's outcome of the kind the move names.
ENDS_AS_IT_SAYS = prop("each_move_ends_its_work_as_it_says", """|_: &PendingWork, s: &State| s.log.iter().enumerate().all(|(i, entry)| match entry {
            Entry::Cancel(w) => matches!(s.log.get(i + 1), Some(Entry::Ended(x, o)) if x == w && (*o == Outcome::Cancelled || (*w == Work::Call && *o == Outcome::Unknown))),
            Entry::Fail(w) => matches!(s.log.get(i + 1), Some(Entry::Ended(x, o)) if x == w && (*o == Outcome::Failed || (*w == Work::Call && *o == Outcome::Unknown))),
            _ => true,
        })""")
OUTCOME = "                            (_, Entry::Cancel(_)) => Outcome::Cancelled,\n                            _ => Outcome::Failed,"
CANCEL_DONE = (M, OUTCOME, "                            (_, Entry::Cancel(_)) => Outcome::Done,\n                            _ => Outcome::Failed,")
FAIL_CANCELLED = (M, OUTCOME, "                            (_, Entry::Cancel(_)) => Outcome::Cancelled,\n                            _ => Outcome::Cancelled,")
SEND_GUARD = "                if Self::ended(s, Work::Message) || s.message_out {\n                    return None;\n                }"
SEND_AFTER_END = (M, SEND_GUARD, "                if s.message_out {\n                    return None;\n                }\n                if Self::ended(s, Work::Message) {\n                    next.ghost = true;\n                }")
SEND_AGAIN = (M, SEND_GUARD, "                if s.message_out {\n                    return None;\n                }")
SEND_GHOST_ONLY = (M, SEND_GUARD, SEND_GUARD + "\n                if Self::ended(s, Work::Message) {\n                    next.ghost = true;\n                }")

PLANTS = [
    Plant("control", "check --size=default", [], "no plant"),
    Plant("control-at-most-once", "check --size=at-most-once", [], "no plant"),
    Plant("control-two-cancels", "check --size=two-cancels", [], "no plant, at a size the model has and no check runs"),
    Plant("control-bounds-lifted", "check --size=default --set CANCELS=2 --set RETRIES=2 --set CRASHES=1 --threads=4", [],
          "lift a bound: two cancels or fails, two retries, a crash"),
    # SPEC's planted defect, by another road than the author's rule: the cancel journals its move, the intent is gone, no outcome.
    Plant("cancel-takes-the-intent-with-no-outcome", "check --size=default",
          [(M, "                        next.log.push(Entry::Ended(work, outcome));", "                        let _ = outcome;"),
           (M, "                if Self::ended(s, Work::Intent) {", "                if Self::ended(s, Work::Intent) || s.log.contains(&Entry::Cancel(Work::Intent)) {")],
          "message dropped: a cancel journals its move and removes the work, with no outcome (S-WORK-17's planted defect)"),
    Plant("a-cancel-ends-the-work-done", "check --size=default", [CANCEL_DONE],
          "a cancel's journaled outcome says the work ran (S-WORK-17: 'ends the work in a typed outcome journaled with its cause')"),
    Plant("a-fail-ends-cancelled", "check --size=default", [FAIL_CANCELLED],
          "a fail's journaled outcome says cancelled (S-WORK-17's typed outcome)"),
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
    Plant("a-cancelled-message-is-sent-again", "check --size=default", [SEND_AGAIN],
          "guard weakened: a message whose outcome is journaled is sent again (S-WORK-17: a cancel 'ends the work')"),
    Plant("a-message-ends-unknown-before-its-bound", "check --size=default",
          [(M, "                if Self::ended(s, work) || !Self::past_its_bound(s, work) {", "                if Self::ended(s, work) {")],
          "reorder: a message or a call ends unknown before its bound has passed (S-WORK-17, S-WORK-06)"),
    # Probes.
    Plant("a-cancel-ends-the-work-done+probe", "check --size=default", [CANCEL_DONE, ENDS_AS_IT_SAYS], "the plant, with the candidate property"),
    Plant("a-fail-ends-cancelled+probe", "check --size=default", [FAIL_CANCELLED, ENDS_AS_IT_SAYS], "the plant, with the candidate property"),
    Plant("probe-ends-as-it-says-holds", "check --size=default", [ENDS_AS_IT_SAYS], "the candidate property, no plant"),
    Plant("a-cancelled-message-is-sent-again+probe", "check --size=default", [*ghost("nothing_ended_is_sent_again"), SEND_AFTER_END],
          "the plant, with the candidate property"),
    Plant("probe-nothing-ended-is-sent-again-holds", "check --size=default", [*ghost("nothing_ended_is_sent_again"), SEND_GHOST_ONLY],
          "the candidate property, no plant"),
]

UNKNOWN_EARLY = (M, "                if Self::ended(s, work) || !Self::past_its_bound(s, work) {", "                if Self::ended(s, work) {")
UNKNOWN_ONLY_PAST = prop("nothing_ends_unknown_before_its_bound", """|_: &PendingWork, s: &State| s.log.iter().enumerate().all(|(i, entry)| match entry {
            Entry::Ended(w, Outcome::Unknown) => {
                s.log[..i].contains(&Entry::PastItsBound(*w)) || matches!(s.log[..i].last(), Some(Entry::Cancel(x) | Entry::Fail(x)) if x == w)
            }
            _ => true,
        })""")
PLANTS += [
    Plant("a-message-ends-unknown-before-its-bound+probe", "check --size=default", [UNKNOWN_EARLY, UNKNOWN_ONLY_PAST], "the plant, with the candidate property"),
    Plant("probe-unknown-only-past-the-bound-holds", "check --size=default", [UNKNOWN_ONLY_PAST], "the candidate property, no plant"),
]
