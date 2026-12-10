"""other-apps: S-WORK-06's two ends with faults (the sender's refusal, the receiver's schema and authorizer, a deleted sender)."""

M = "src/model.rs"
P = "src/props.rs"
ALL = "pub fn all() -> Vec<Property<OtherApps>> {\n    vec![\n"


def probe(name, body):
    return [(P, ALL, f"{body}\n\n{ALL}        Property::always(\"{name}\", {name}),\n")]


ENDS = probe("probe_at_rest_a_committed_message_has_an_end", """
fn probe_at_rest_a_committed_message_has_an_end(m: &OtherApps, s: &State) -> bool {
    !m.at_rest(s) || !s.committed || s.sender_deleted || s.receiver_deleted || s.refused_at_the_sender || s.outcome_in_the_sender.is_some()
}""")
NAMES = probe("probe_a_refusal_at_the_sender_names_the_position_it_read", """
fn probe_a_refusal_at_the_sender_names_the_position_it_read(_: &OtherApps, s: &State) -> bool {
    !s.refused_at_the_sender || s.sender_position_read.is_some_and(|at| at <= s.tenant_log)
}""")
AFTER_DELETE = probe("probe_no_copy_leaves_a_deleted_sender", """
fn probe_no_copy_leaves_a_deleted_sender(_: &OtherApps, s: &State) -> bool {
    !s.sent_after_the_sender_was_deleted
}""") + [
    (M, "    pub applied_without_authorization: bool,\n}", "    pub applied_without_authorization: bool,\n    pub sent_after_the_sender_was_deleted: bool,\n}"),
    (M, "            applied_without_authorization: false,\n        }]", "            applied_without_authorization: false,\n            sent_after_the_sender_was_deleted: false,\n        }]"),
    (M, "                next.sent_to_a_gone_app |= !s.receiver_has_a_bundle || s.receiver_deleted;",
     "                next.sent_to_a_gone_app |= !s.receiver_has_a_bundle || s.receiver_deleted;\n                next.sent_after_the_sender_was_deleted |= s.sender_deleted;"),
]

SEND_GUARD = "if !may_send || !can_land || s.sender_deleted || s.refused_at_the_sender"
COPIES_LOST = [(M, """                next.on_the_wire -= 1;
                if s.receiver_deleted || !s.receiver_has_a_bundle {""", """                next.on_the_wire -= 1;
                if true || s.receiver_deleted || !s.receiver_has_a_bundle {""")]
NO_POSITION = [(M, """                next.refused_at_the_sender = true;
                next.sender_position_read = Some(s.tenant_log);""", """                next.refused_at_the_sender = true;""")]
SENDS_AFTER_DELETE = [(M, SEND_GUARD, "if !may_send || !can_land || s.refused_at_the_sender")]
SHAPE_AT_SEND = [
    (M, "    pub applied_without_authorization: bool,\n}", "    pub applied_without_authorization: bool,\n    pub shape_at_send: bool,\n}"),
    (M, "            applied_without_authorization: false,\n        }]", "            applied_without_authorization: false,\n            shape_at_send: true,\n        }]"),
    (M, "                next.sender_position_read = Some(s.tenant_log);\n            }\n            Step::RefuseAtTheSender",
     "                next.sender_position_read = Some(s.tenant_log);\n                next.shape_at_send = s.receiver_shape_fits;\n            }\n            Step::RefuseAtTheSender"),
    (M, "} else if !s.receiver_shape_fits && self.has(\"checked_against_what_it_serves_now\") {",
     "} else if !s.shape_at_send && self.has(\"checked_against_what_it_serves_now\") {"),
]

PLANTS = [
    Plant("control", "check --size=default", [], "no plant"),
    Plant("control-gone", "check --size=gone", [], "no plant"),
    Plant("control-changed-mind", "check --size=changed-mind", [], "no plant"),
    Plant("control-all", "check --size=all", [], "no plant"),
    Plant("control-bounds-lifted", "check --size=all --set COPIES=3 --set CHANGES=2", [], "lift a bound: three copies, two changes of the receiver"),
    Plant("probe-holds", "check --size=all --set COPIES=3 --set CHANGES=2", ENDS + NAMES + AFTER_DELETE,
          "no plant: the three proposed properties hold on the model as it stands"),
    Plant("sender-sends-to-an-app-with-no-bundle", "check --size=gone",
          [(M, "let can_land = (s.receiver_has_a_bundle && !s.receiver_deleted) ||", "let can_land = !s.receiver_deleted ||")],
          "guard weakened: the sender's holder refuses only a deleted receiver, not one with no bundle yet (S-WORK-06, S-LOG-11)"),
    Plant("a-refusal-at-the-sender-names-no-position", "check --size=gone", NO_POSITION,
          "guard weakened: the sender refuses without naming the position it read (S-WORK-06: 'naming the position it read')"),
    Plant("a-refusal-at-the-sender-names-no-position+probe", "check --size=gone", NO_POSITION + NAMES, "the plant and the proposed property"),
    Plant("the-receiver-checks-the-shape-at-the-send", "check --size=default", SHAPE_AT_SEND,
          "reorder: the receiver checks the shape the receiver served when the copy left, not what it serves at delivery (S-WORK-06, S-EVOLVE-06)"),
    Plant("a-deploy-loses-the-dedup-entry", "check --size=default",
          [(M, "                next.changes += 1;\n                match change {", "                next.changes += 1;\n                next.decided = None;\n                match change {")],
          "message dropped: a new receiver version loses the message's dedup entry (S-WORK-06 'dedupes it in its own commit', S-COMMIT-03)"),
    Plant("a-deploy-loses-the-dedup-entry-of-a-refusal", "check --size=changed-mind",
          [(M, "                next.changes += 1;\n                match change {", "                next.changes += 1;\n                if s.decided == Some(Outcome::Refused) { next.decided = None; }\n                match change {")],
          "message dropped: a new receiver version loses a refusal's dedup entry, so a late copy is decided again"),
    Plant("every-copy-is-lost", "check --size=default", COPIES_LOST,
          "message dropped: every copy is lost on the wire, and nothing ends the message (S-WORK-06: 'at least once ... after which it ends unknown in the sender's log')"),
    Plant("every-copy-is-lost+probe", "check --size=default", COPIES_LOST + ENDS, "the plant and the proposed property"),
    Plant("a-deleted-sender-keeps-sending", "check --size=all", SENDS_AFTER_DELETE,
          "guard weakened: a deleted sender's holder still sends copies (S-WORK-06's default: only 'a message a deleted app already sent still lands')"),
    Plant("a-deleted-sender-keeps-sending+probe", "check --size=all", SENDS_AFTER_DELETE + AFTER_DELETE, "the plant and the proposed property"),
    Plant("the-receivers-policy-before-what-it-publishes", "check --size=changed-mind",
          [(M, """                let why = if !s.receiver_publishes && self.has("only_what_it_publishes") {
                    Some(Why::NotPublished)
                } else if""", """                let why = if !s.receiver_policy_permits && self.has("authorized_by_the_receiver") {
                    Some(Why::ItsPolicy)
                } else if !s.receiver_publishes && self.has("only_what_it_publishes") {
                    Some(Why::NotPublished)
                } else if""")],
          "reorder: the receiver's authorizer decides before the check of what it publishes, so the typed reason names its policy (S-WORK-06: 'refuses an action it does not publish whatever its policy says')"),
    Plant("an-outcome-heard-twice-is-journaled-twice", "check --size=default",
          [(M, "                } else if s.outcome_in_the_sender.is_none() {\n                    next.outcome_in_the_sender = Some(heard);",
            "                } else {\n                    next.outcome_in_the_sender = Some(heard);")],
          "guard weakened: the sender journals each answer it hears, so a late answer overwrites the first (S-WORK-05, S-WORK-06)"),
]
