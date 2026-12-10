#!/usr/bin/env -S python3 -I
"""The second plant round's plants on ../stream (../plant-round-2/plants/stream.py), each aimed at this model, run by the
round's own harness (../plant-round-2/plants.py): each plant is the same exact edit to a scratch copy of
models/kernel/stateright, so no model's folder changes, and each property that fails is searched again for its shortest run.
RESULTS.md says what each found. On a workspace, never on the laptop:

    python3 -I models/kernel/stateright/stream-held/plants.py [plant name ...]
    python3 -I models/kernel/stateright/stream-held/plants.py --list

PLANT_HARNESS names another copy of the harness; by default it is main's.

A plant's text is the round's where this model's text is the same. Where this model changed the text a plant edits (an item
handed over now goes on the wire, and a reconnect with a position goes on from the client's `got`), the plant makes the same
change to the new text, and its `aims` says so. The round's `+probe` and `probes-hold` rows are not here: each probe is a
property of this model now, under the name RESULTS.md gives, so the plain plant reads it. Two plants are new and say so.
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
RESUME = "                    next.seen = s.got.clone();"

def lose(name, body):
    """A step of the plant's own, beside Deliver: `body` is what it does."""
    return [
        (M, "    Deliver(u8),\n    Receive,\n", f"    Deliver(u8),\n    Receive,\n    {name}(u8),\n"),
        (M, "steps.extend([Step::Commit(actor), Step::Confirm(actor), Step::Feed(actor), Step::Deliver(actor)]);",
         f"steps.extend([Step::Commit(actor), Step::Confirm(actor), Step::Feed(actor), Step::Deliver(actor), Step::{name}(actor)]);"),
        (M, "            Step::TakeGrant => {\n                if s.grant_taken {",
         f"            Step::{name}(actor) => {{\n{body}\n            }}\n            Step::TakeGrant => {{\n                if s.grant_taken {{"),
    ]

LOSE_AN_ITEM = lose("LoseAnItem", """                let i = actor as usize;
                if s.client != Client::Open || s.seen[i] >= s.fed[i] {
                    return None;
                }
                next.seen[i] = s.seen[i] + 1;""")
LOSE_ON_THE_WIRE = lose("LoseOnTheWire", """                if s.client != Client::Open || s.wire.first().is_none_or(|item| item.actor != actor) {
                    return None;
                }
                next.wire.remove(0);""")

PLANTS = [
    Plant("control", "check --size=default", [], "no plant"),
    Plant("control-reconnect", "check --size=reconnect", [], "no plant"),
    Plant("control-pages", "check --size=pages", [], "no plant"),
    Plant("control-preview", "check --size=preview", [], "no plant"),
    Plant("control-bounds-lifted-reconnect", "check --size=default --set HOLDER_CHANGES=1", [],
          "lift a bound: two actors, revocations and a break together"),
    Plant("control-bounds-lifted-pages", "check --size=pages --set COMMITS=3 --set PAGES=3", [], "lift a bound: three commits, three pages"),
    Plant("control-bounds-lifted-preview", "check --size=preview --set PREVIEWS=3 --set COMMITS=1", [], "lift a bound: three previews beside a commit"),
    Plant("reconnect-resumes-one-past-its-position", "check --size=reconnect",
          [(M, RESUME, RESUME + """
                    for i in 0..s.got.len() {
                        if s.got[i] < s.fed[i] {
                            next.seen[i] = s.got[i] + 1;
                        }
                    }""")],
          "guard weakened, off by one: a reconnect with a position resumes one past it (S-READ-06); aimed here at the position the client names"),
    Plant("an-item-is-lost-on-its-way", "check --size=reconnect", LOSE_AN_ITEM,
          "message dropped: the holder's cursor moves past an item it never hands over (S-READ-06)"),
    Plant("an-item-is-lost-on-its-way-default", "check --size=default", LOSE_AN_ITEM, "the same, at default"),
    Plant("an-item-is-lost-on-the-wire", "check --size=default", LOSE_ON_THE_WIRE,
          "new: message dropped: an item on the wire is lost with the stream still open, the holder's cursor past it (S-READ-06)"),
    Plant("reconnect-resumes-from-the-start", "check --size=reconnect",
          [(M, RESUME, "                    next.seen = vec![0; s.seen.len()];")],
          "reorder: a reconnect with a position replays from the start (S-READ-06, each item once in log order); aimed here at the new resume"),
    Plant("a-record-is-decided-once-at-its-first-item", "check --size=default",
          [(M, "                if self.policy_allows(s) {\n                    next.wire.push(Item { actor, position });",
            "                if self.policy_allows(s) || s.delivered.iter().any(|item| item.actor == actor) {\n                    next.wire.push(Item { actor, position });")],
          "SPEC's planted defect, per record: an actor's items are decided once, at its first item, and never again (S-READ-06); aimed here at the wire"),
    Plant("deliver-ahead-of-the-feed", "check --size=default",
          [(M, "                if s.seen[i] >= s.fed[i] {\n                    return None;\n                }\n                let position",
            "                if s.seen[i] >= s.commits[i] {\n                    return None;\n                }\n                let position")],
          "reorder: the holder delivers from the actor's log ahead of its feed (S-READ-06's 'from its feeds', S-LOG-02)"),
    Plant("a-new-holder-starts-unadopted", "check --size=default --set HOLDER_CHANGES=1",
          [(M, "                next.client = Client::Broken;\n                next.holder_changes += 1;",
            "                next.client = Client::Broken;\n                next.holder_changes += 1;\n                next.adopted = false;")],
          "message dropped: the stream's new holder serves without the revocation its node adopted (S-READ-06, S-POLICY-04)"),
    Plant("wait-returns-an-unconfirmed-position", "check --size=default",
          [(M, """                if s.wait_answer.is_some() || s.confirmed[0] == 0 {
                    return None;
                }
                let allowed = self.policy_allows(s) || !self.has("a_wait_is_decided_at_the_position_it_returns");
                next.wait_answer = Some((s.confirmed[0], allowed));""", """                if s.wait_answer.is_some() || s.commits[0] == 0 {
                    return None;
                }
                let allowed = self.policy_allows(s) || !self.has("a_wait_is_decided_at_the_position_it_returns");
                next.wait_answer = Some((s.commits[0], allowed));""")],
          "guard weakened: a wait returns the actor's newest position, confirmed or not (S-WORK-04 'hears each commit ... confirms', S-LOG-02)"),
    Plant("a-preview-is-decided-once-at-the-first", "check --size=preview",
          [(M, "                let allowed = if self.has(\"a_preview_is_decided_at_delivery\") { !s.adopted } else { true };",
            "                let allowed = if self.has(\"a_preview_is_decided_at_delivery\") { !s.adopted || s.previews > 0 } else { true };")],
          "reorder: a call's previews are decided at the first and that decision kept (S-DOOR-13, S-READ-06)"),
    Plant("relay-after-the-call-ended", "check --size=preview",
          [(M, "                if !s.call_live || s.previews >= self.size.previews {", "                if s.previews >= self.size.previews {")],
          "guard weakened: the egress adapter relays a preview after the call's attempt has ended (S-DOOR-13)"),
    Plant("a-page-is-decided-once-for-the-walk", "check --size=pages",
          [(M, '                let allowed = self.policy_allows(s) || !self.has("each_page_is_decided_again");',
            '                let allowed = self.policy_allows(s) || !s.pages.is_empty() || !self.has("each_page_is_decided_again");')],
          "reorder: a history walk is decided at its first page and that decision kept for the rest (S-READ-05)"),
    Plant("a-page-reads-one-past-its-decision", "check --size=pages",
          [(M, '                let reaches = if self.has("a_page_stops_at_its_decision") { decided_at } else { s.commits[0] };',
            '                let reaches = if self.has("a_page_stops_at_its_decision") { (decided_at + 1).min(s.commits[0]) } else { s.commits[0] };')],
          "bound off by one: a page holds a move one past its decision's position (S-READ-05)"),
    # New here: what the client names is lost too, so a reconnect names a position from before what it got.
    Plant("the-client-names-a-position-from-before-the-break", "check --size=reconnect",
          [(M, "                next.got[item.actor as usize] = item.position + 1;", "                let _ = item;")],
          "new: the client names the position it held when the stream opened, not the last it got (S-READ-06); every item goes again, so the order property reads it"),
]

if __name__ == "__main__":
    harness.STATERIGHT = HERE.parent
    harness.load = lambda model: sys.modules[__name__]
    sys.argv[1:1] = [HERE.name]
    harness.main()
