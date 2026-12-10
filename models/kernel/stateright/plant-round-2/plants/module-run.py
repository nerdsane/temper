"""module-run: S-MODULE-11's journal of a calling module's run, with S-MODULE-06, S-MODULE-09, S-POLICY-04, S-WORK-17, S-EVOLVE-10."""

M = "src/model.rs"
P = "src/props.rs"


def probe(name, *step_edits):
    """A candidate property, `probe_<name>`, that a ghost the scratch copy sets is never set: offered, not a change to the model."""
    return [
        (M, "    pub drifted: bool,\n}", "    pub drifted: bool,\n    pub ghost: bool,\n}"),
        (M, "            drifted: false,\n", "            drifted: false,\n            ghost: false,\n"),
        (P, '        Property::always("no_request_went_without_its_start", no_request_went_without_its_start),',
         f'        Property::always("probe_{name}", |_: &ModuleRun, s: &State| !s.ghost),\n'
         '        Property::always("no_request_went_without_its_start", no_request_went_without_its_start),'),
        *step_edits,
    ]


UNKNOWN_OWN = (M, "                if life == s.life || Self::end_of(s, place).is_some() {", "                if Self::end_of(s, place).is_some() {")
UNKNOWN_GHOST = (M, "next.journal.push(Entry::End { place, reply: Reply::Unknown });",
                 "next.journal.push(Entry::End { place, reply: Reply::Unknown });\n                if life == s.life {\n                    next.ghost = true;\n                }")
TAKE_EARLY = (M, "                Self::final_of(s)?;\n                if s.journal.iter().any(|entry| matches!(entry, Entry::Taken { .. })) {",
              "                if Self::final_of(s).is_none() && !matches!(self.next_of(s), Next::Finish(_)) {\n                    return None;\n                }\n"
              "                if s.journal.iter().any(|entry| matches!(entry, Entry::Taken { .. })) {")
TAKE_EARLY_GHOST = (M, "                let guard_holds = s.status == Status::Waiting;",
                    "                if Self::final_of(s).is_none() {\n                    next.ghost = true;\n                }\n                let guard_holds = s.status == Status::Waiting;")
SENT_AFTER_END = (M, "                next.sent.push(this);", "                if Self::final_of(s).is_some() {\n                    next.ghost = true;\n                }\n                next.sent.push(this);")
SENT_TO_REMOVED = (M, "                next.sent.push(this);", "                if s.destination_removed {\n                    next.ghost = true;\n                }\n                next.sent.push(this);")

PLANTS = [
    Plant("control", "check --size=everything", [], "no plant"),
    Plant("control-crash", "check --size=crash", [], "no plant"),
    Plant("control-drift", "check --size=drift", [], "no plant"),
    Plant("control-cancel", "check --size=cancel", [], "no plant"),
    Plant("control-removal", "check --size=removal", [], "no plant"),
    Plant("control-budget", "check --size=budget", [], "no plant"),
    Plant("control-late", "check --size=late", [], "no plant"),
    Plant("control-bounds-lifted", "check --size=everything --set CRASHES=2 --set MOST_CALLS=3 --set USES=2 --set ERASURES=1", [],
          "lift a bound: two crashes, three most calls, two uses, an erasure beside the cancel"),
    # A rule taken out or a guard weakened.
    Plant("unknown-while-its-own-life-may-hear", "check --size=crash", [UNKNOWN_OWN],
          "guard weakened: the life that journaled a start may journal it unknown while its own answer may still come (S-MODULE-11, S-WORK-07; 'unknown only when the kernel cannot yet tell')"),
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
    Plant("a-reply-is-dropped-by-the-runner", "check --size=default",
          [(M, "                next.journal.push(Entry::End { place, reply });", "                if reply != Reply::Last {\n                    next.journal.push(Entry::End { place, reply });\n                }")],
          "message dropped: the runner takes a last reply off the wire and journals no end (S-MODULE-11: 'journaled ... again when it ends')"),
    # Two steps reordered.
    Plant("take-before-the-final-outcome-commits", "check --size=cancel", [TAKE_EARLY],
          "reorder: the spec takes the run's result before its final outcome is journaled (S-MODULE-11: 'its result goes to the spec'; S-MODULE-06)"),
    Plant("late-guard-read-at-the-runs-end", "check --size=late",
          [(M, "                let guard_holds = s.status == Status::Waiting;",
            "                let guard_holds = !s.journal.iter().take_while(|entry| !matches!(entry, Entry::Ended(_))).any(|entry| *entry == Entry::MovedOn);")],
          "reorder: the spec's guard is read on the record as it stood when the run ended, not as it stands at the take (S-MODULE-06: 'the current state')"),
    # Probes: candidate properties, with and without a plant.
    Plant("unknown-while-its-own-life-may-hear+probe", "check --size=crash", probe("an_unknown_end_is_for_an_earlier_lifes_start", UNKNOWN_OWN, UNKNOWN_GHOST),
          "the plant, with the candidate property"),
    Plant("probe-unknown-holds", "check --size=everything", probe("an_unknown_end_is_for_an_earlier_lifes_start", UNKNOWN_GHOST),
          "the candidate property, no plant"),
    Plant("take-before-the-final-outcome-commits+probe", "check --size=cancel", probe("a_result_is_taken_only_after_the_final_outcome", TAKE_EARLY, TAKE_EARLY_GHOST),
          "the plant, with the candidate property"),
    Plant("probe-take-holds", "check --size=everything", probe("a_result_is_taken_only_after_the_final_outcome", TAKE_EARLY_GHOST),
          "the candidate property, no plant"),
    Plant("probe-nothing-is-sent-once-the-run-ended", "check --size=cancel", probe("nothing_is_sent_once_its_run_ended", SENT_AFTER_END),
          "no plant: a candidate property that no request leaves after the run's final outcome (S-WORK-17: a cancel 'drops its instance'; S-MODULE-11's erasure)"),
    Plant("probe-nothing-is-sent-to-a-removed-destination", "check --size=removal", probe("nothing_is_sent_to_a_removed_destination", SENT_TO_REMOVED),
          "no plant: a candidate property that nothing is sent once the destination is removed (S-EVOLVE-10, S-DOOR-10: the authorizer decides each call)"),
]

# A step the model needs, to show a dropped reply: a destination answers each request it got once, not as often as asked.
ANSWERED_ONCE = [
    (M, "    pub drifted: bool,\n}", "    pub drifted: bool,\n    pub answers: u8,\n}"),
    (M, "            drifted: false,\n", "            drifted: false,\n            answers: 0,\n"),
    (M, "                next.answer = Some((place, reply));", "                if s.answers as usize >= s.sent.len() {\n                    return None;\n                }\n                next.answers += 1;\n                next.answer = Some((place, reply));"),
]
DROP_LAST = (M, "                next.journal.push(Entry::End { place, reply });", "                if reply != Reply::Last {\n                    next.journal.push(Entry::End { place, reply });\n                }")
PLANTS += [
    Plant("a-reply-is-dropped-by-the-runner+answered-once", "check --size=default", [*ANSWERED_ONCE, DROP_LAST],
          "the plant, with a destination that answers each request once"),
    Plant("a-reply-is-dropped-by-the-runner+answered-once-crash", "check --size=crash", [*ANSWERED_ONCE, DROP_LAST],
          "the same, with two crashes"),
    Plant("answered-once-holds", "check --size=everything", ANSWERED_ONCE, "the proposed step, no plant"),
    Plant("answered-once-holds-crash", "check --size=crash", ANSWERED_ONCE, "the proposed step, no plant, with two crashes"),
]
