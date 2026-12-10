"""stream: S-READ-06 (the stream and a wait, decided at delivery), S-READ-05 (pages), S-DOOR-13 (previews), S-WORK-04."""

M = "src/model.rs"
P = "src/props.rs"
ANCHOR = '        Property::always("no_item_leaves_after_an_answered_revocation", no_item_leaves_after_an_answered_revocation),'

DELIVER_ALLOWED = """                if self.policy_allows(s) {
                    next.delivered.push(Item { actor, position });
                    next.item_after_the_answer |= s.answered;
                    next.unconfirmed_delivered |= position >= s.confirmed[i];
                }"""

# The probe for what the client got: a ghost of what the egress adapter refused, and a property that reads the client's items, not the
# holder's cursor.
REFUSED_GHOST = [
    (M, "    pub delivered: Vec<Item>,\n", "    pub delivered: Vec<Item>,\n    pub refused: Vec<Item>,\n"),
    (M, "            delivered: vec![],\n", "            delivered: vec![],\n            refused: vec![],\n"),
    (M, DELIVER_ALLOWED, DELIVER_ALLOWED + " else {\n                    next.refused.push(Item { actor, position });\n                }"),
    (P, ANCHOR,
     '        Property::always("probe_every_confirmed_item_reached_the_client_or_was_refused", |m: &Stream, s: &State| {\n'
     '            !m.at_rest(s) || s.client != Client::Open || (0..s.confirmed.len()).all(|i| (0..s.confirmed[i]).all(|p| {\n'
     '                let item = Item { actor: i as u8, position: p };\n'
     '                s.delivered.contains(&item) || s.refused.contains(&item)\n'
     '            }))\n'
     '        }),\n' + ANCHOR),
]

RECONNECT_ONE_PAST = [(M, """            Step::ReconnectWithAPosition => {
                if s.client != Client::Broken {
                    return None;
                }
                next.client = Client::Open;""", """            Step::ReconnectWithAPosition => {
                if s.client != Client::Broken {
                    return None;
                }
                next.client = Client::Open;
                for i in 0..s.seen.len() {
                    if s.seen[i] < s.fed[i] {
                        next.seen[i] = s.seen[i] + 1;
                    }
                }""")]

LOSE_AN_ITEM = [
    (M, "    Deliver(u8),\n    TakeGrant,", "    Deliver(u8),\n    LoseAnItem(u8),\n    TakeGrant,"),
    (M, "steps.extend([Step::Commit(actor), Step::Confirm(actor), Step::Feed(actor), Step::Deliver(actor)]);",
     "steps.extend([Step::Commit(actor), Step::Confirm(actor), Step::Feed(actor), Step::Deliver(actor), Step::LoseAnItem(actor)]);"),
    (M, "            Step::TakeGrant => {\n                if s.grant_taken {",
     """            // An item handed to the wire is lost on its way, and the holder's cursor has moved past it.
            Step::LoseAnItem(actor) => {
                let i = actor as usize;
                if s.client != Client::Open || s.seen[i] >= s.fed[i] {
                    return None;
                }
                next.seen[i] = s.seen[i] + 1;
            }
            Step::TakeGrant => {
                if s.grant_taken {"""),
]

WAIT_UNCONFIRMED = [(M, """                if s.wait_answer.is_some() || s.confirmed[0] == 0 {
                    return None;
                }
                let allowed = self.policy_allows(s) || !self.has("a_wait_is_decided_at_the_position_it_returns");
                next.wait_answer = Some((s.confirmed[0], allowed));""", """                if s.wait_answer.is_some() || s.commits[0] == 0 {
                    return None;
                }
                let allowed = self.policy_allows(s) || !self.has("a_wait_is_decided_at_the_position_it_returns");
                next.wait_answer = Some((s.commits[0], allowed));""")]

WAIT_PROBE = [(P, ANCHOR,
               '        Property::always("probe_a_wait_returns_only_a_confirmed_position", |_: &Stream, s: &State| {\n'
               '            s.wait_answer.is_none_or(|(position, _)| position <= s.confirmed[0])\n'
               '        }),\n' + ANCHOR)]

RELAY_AFTER_END = [(M, """                if !s.call_live || s.previews >= self.size.previews {""",
                    """                if s.previews >= self.size.previews {""")]

RELAY_PROBE = [
    (M, "    pub previews: u8,\n    pub preview_commits: u8,\n", "    pub previews: u8,\n    pub preview_commits: u8,\n    pub preview_after_the_end: bool,\n"),
    (M, "            previews: 0,\n", "            previews: 0,\n            preview_after_the_end: false,\n"),
    (M, "                next.previews += 1;\n", "                next.previews += 1;\n                next.preview_after_the_end |= !s.call_live;\n"),
    (P, ANCHOR,
     '        Property::always("probe_no_preview_after_its_call_ended", |_: &Stream, s: &State| !s.preview_after_the_end),\n' + ANCHOR),
]

PLANTS = [
    Plant("control", "check --size=default", [], "no plant"),
    Plant("control-reconnect", "check --size=reconnect", [], "no plant"),
    Plant("control-pages", "check --size=pages", [], "no plant"),
    Plant("control-preview", "check --size=preview", [], "no plant"),
    Plant("control-bounds-lifted-reconnect", "check --size=default --set HOLDER_CHANGES=1", [],
          "lift a bound: two actors, revocations and a break together"),
    Plant("control-bounds-lifted-pages", "check --size=pages --set COMMITS=3 --set PAGES=3", [], "lift a bound: three commits, three pages"),
    Plant("control-bounds-lifted-preview", "check --size=preview --set PREVIEWS=3 --set COMMITS=1", [], "lift a bound: three previews beside a commit"),
    Plant("probes-hold", "check --size=default --set HOLDER_CHANGES=1", REFUSED_GHOST + WAIT_PROBE + RELAY_PROBE,
          "no plant: the three proposed properties, which must hold on the model as it stands"),
    Plant("probes-hold-reconnect", "check --size=reconnect", REFUSED_GHOST + WAIT_PROBE, "no plant: the proposed properties at reconnect"),
    Plant("probes-hold-preview", "check --size=preview --set COMMITS=1", RELAY_PROBE + WAIT_PROBE, "no plant: the proposed properties at preview"),
    Plant("reconnect-resumes-one-past-its-position", "check --size=reconnect", RECONNECT_ONE_PAST,
          "guard weakened, off by one: a reconnect with a position resumes one past it (S-READ-06)"),
    Plant("reconnect-resumes-one-past-its-position+probe", "check --size=reconnect", RECONNECT_ONE_PAST + REFUSED_GHOST, "the same, with the probe"),
    Plant("an-item-is-lost-on-its-way", "check --size=reconnect", LOSE_AN_ITEM,
          "message dropped: an item handed to the wire is lost and the holder's cursor moves past it (S-READ-06)"),
    Plant("an-item-is-lost-on-its-way-default", "check --size=default", LOSE_AN_ITEM, "the same, at default"),
    Plant("an-item-is-lost-on-its-way+probe", "check --size=reconnect", LOSE_AN_ITEM + REFUSED_GHOST, "the same, with the probe"),
    Plant("reconnect-resumes-from-the-start", "check --size=reconnect",
          [(M, """                next.client = Client::Open;
                if !self.has("a_reconnect_with_a_position_resumes_from_it") {""", """                next.client = Client::Open;
                next.seen = vec![0; s.seen.len()];
                if !self.has("a_reconnect_with_a_position_resumes_from_it") {""")],
          "reorder: a reconnect with a position replays from the start (S-READ-06, each item once in log order)"),
    Plant("a-record-is-decided-once-at-its-first-item", "check --size=default",
          [(M, "                if self.policy_allows(s) {\n                    next.delivered.push(Item { actor, position });",
            "                if self.policy_allows(s) || s.delivered.iter().any(|item| item.actor == actor) {\n                    next.delivered.push(Item { actor, position });")],
          "SPEC's planted defect, per record: an actor's items are decided once, at its first item, and never again (S-READ-06)"),
    Plant("deliver-ahead-of-the-feed", "check --size=default",
          [(M, "                if s.seen[i] >= s.fed[i] {\n                    return None;\n                }\n                let position",
            "                if s.seen[i] >= s.commits[i] {\n                    return None;\n                }\n                let position")],
          "reorder: the holder delivers from the actor's log ahead of its feed (S-READ-06's 'from its feeds', S-LOG-02)"),
    Plant("a-new-holder-starts-unadopted", "check --size=default --set HOLDER_CHANGES=1",
          [(M, "                next.client = Client::Broken;\n                next.holder_changes += 1;",
            "                next.client = Client::Broken;\n                next.holder_changes += 1;\n                next.adopted = false;")],
          "message dropped: the stream's new holder serves without the revocation its node adopted (S-READ-06, S-POLICY-04)"),
    Plant("wait-returns-an-unconfirmed-position", "check --size=default", WAIT_UNCONFIRMED,
          "guard weakened: a wait returns the actor's newest position, confirmed or not (S-WORK-04 'hears each commit ... confirms', S-LOG-02)"),
    Plant("wait-returns-an-unconfirmed-position+probe", "check --size=default", WAIT_UNCONFIRMED + WAIT_PROBE, "the same, with the probe"),
    Plant("a-preview-is-decided-once-at-the-first", "check --size=preview",
          [(M, "                let allowed = if self.has(\"a_preview_is_decided_at_delivery\") { !s.adopted } else { true };",
            "                let allowed = if self.has(\"a_preview_is_decided_at_delivery\") { !s.adopted || s.previews > 0 } else { true };")],
          "reorder: a call's previews are decided at the first and that decision kept (S-DOOR-13, S-READ-06)"),
    Plant("relay-after-the-call-ended", "check --size=preview", RELAY_AFTER_END,
          "guard weakened: the egress adapter relays a preview after the call's attempt has ended (S-DOOR-13)"),
    Plant("relay-after-the-call-ended+probe", "check --size=preview", RELAY_AFTER_END + RELAY_PROBE, "the same, with the probe"),
    Plant("a-page-is-decided-once-for-the-walk", "check --size=pages",
          [(M, '                let allowed = self.policy_allows(s) || !self.has("each_page_is_decided_again");',
            '                let allowed = self.policy_allows(s) || !s.pages.is_empty() || !self.has("each_page_is_decided_again");')],
          "reorder: a history walk is decided at its first page and that decision kept for the rest (S-READ-05)"),
    Plant("a-page-reads-one-past-its-decision", "check --size=pages",
          [(M, '                let reaches = if self.has("a_page_stops_at_its_decision") { decided_at } else { s.commits[0] };',
            '                let reaches = if self.has("a_page_stops_at_its_decision") { (decided_at + 1).min(s.commits[0]) } else { s.commits[0] };')],
          "bound off by one: a page holds a move one past its decision's position (S-READ-05)"),
]
