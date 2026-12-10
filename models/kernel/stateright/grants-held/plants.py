#!/usr/bin/env -S python3 -I
"""The second plant round's plants on the old grants model (since deleted, decision 192 (d)), each aimed at this model, run by the
round's own harness (../plant-round-2/plants.py): each plant is the same exact edit to a scratch copy of
models/kernel/stateright, so no model's folder changes, and each property that fails is searched again for its shortest run.
RESULTS.md says what each found. On a workspace, never on the laptop:

    python3 -I models/kernel/stateright/grants-held/plants.py [plant name ...]
    python3 -I models/kernel/stateright/grants-held/plants.py --list

PLANT_HARNESS names another copy of the harness. The runs RESULTS.md names used one copied from work/plant-round-2 at
d566795cf, the same file (sha256 8052a14f...) as main's.

A plant's text is the round's where this model's text is the same. Where this model changed the text a plant edits, the plant
makes the same change to the new text, and its `aims` says so. A plant that only worked because a guard was missing here is
also run with this model's new guard taken out, as `<plant>-unguarded`.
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
RENEW = 'if s.nodes[node as usize].position as usize != s.log.len() && self.has("a_lease_comes_back_only_caught_up") {'
ASKED = "the_approver_answers_only_what_it_was_asked"

# The round's plants on ../grants, in its order. Every text below is the round's, and occurs once in this model too: what this
# model added sits beside the lines they edit. The round's `+probe` rows and `control+probes` are not here: each probe is a
# property of this model now, under the name RESULTS.md gives, so the plain plant reads it.
PLANTS = [
    Plant("control", "check --size=default", [], "no plant: the authorizer, every caller"),
    Plant("control-two-versions", "check --size=two-versions", [], "no plant, two contents"),
    Plant("control-lost-tail", "check --size=lost-tail", [], "no plant, a lost tail and a node"),
    Plant("control-adoption", "check --size=adoption", [], "no plant, two nodes"),
    Plant("control-lease", "check --size=lease", [], "no plant, two nodes and a lapse"),
    Plant("control-long", "check --size=long --threads=4", [], "lift a bound: no plant, four entries at the authorizer"),
    Plant("control-lease-bounds-lifted", "check --size=lease --set ENTRIES=3 --set LEASES_LOST=2 --set TAILS_LOST=1 --threads=4", [],
          "lift a bound: no plant, three changes, both leases lapsing, a lost tail"),
    # The authorizer.
    Plant("last-owner-counted-with-the-erased", "check --size=default",
          [(M, 'if self.has("the_last_owner_is_never_taken") && held.live_owners() == 1 && held.is_owner(from) {',
            'if self.has("the_last_owner_is_never_taken") && held.owners.len() == 1 && held.is_owner(from) {')],
          "guard weakened: the last-owner check counts an erased owner's row, so the last live owner can be taken (S-POLICY-09: 'never removes the last owner')"),
    Plant("a-member-deploys", "check --size=default",
          [(M, "Entry::Deploy { by, content } => !by_owner(by) || content == held.content,",
            "Entry::Deploy { by, content } => !(by_owner(by) || by == Who::Member) || content == held.content,")],
          "guard out: a member with no owner grant moves the served version (S-POLICY-05, S-POLICY-10: the standing policy changes 'only by an owner's move')"),
    Plant("a-member-makes-a-link", "check --size=default",
          [(M, "Entry::GiveLink { by } => held.link || !by_owner(by),",
            "Entry::GiveLink { by } => held.link || !(by_owner(by) || by == Who::Member),")],
          "guard out: a member makes an anyone-with-the-link grant policy doesn't let it make (S-POLICY-11, S-POLICY-03)"),
    Plant("a-member-takes-a-role", "check --size=default",
          [(M, "Entry::TakeRole { by, from } => !held.roles.contains(&from) || !by_owner(by),",
            "Entry::TakeRole { by, from } => !held.roles.contains(&from) || !(by_owner(by) || by == Who::Member),")],
          "guard out: a member revokes another's role (S-POLICY-03/04: a grant changes only by a move policy allows)"),
    Plant("the-approver-is-never-called", "check --size=default",
          [(M, "            if matches!(entry, Entry::Ask(_)) {", "            if matches!(entry, Entry::Ask(_)) && false {")],
          "message dropped: the approver is never called (S-POLICY-10). Here its answers can't commit without the call, so this is an approver that never answers"),
    Plant("the-approver-is-never-called-unguarded", f"check --size=default --without={ASKED}",
          [(M, "            if matches!(entry, Entry::Ask(_)) {", "            if matches!(entry, Entry::Ask(_)) && false {")],
          "the same with this model's new guard out, so the approver's answers still commit, as the round's plant did on ../grants"),
    Plant("approval-bound-to-the-content-at-its-ask", "check --size=two-versions",
          [(M, """                if self.has("an_approval_is_bound_to_its_content") && shown != held.content {
                    return true;
                }
                let may_stand_for""", """                if self.has("an_approval_is_bound_to_its_content") && shown != fold(&seen[..decision as usize]).content {
                    return true;
                }
                let may_stand_for""")],
          "guard weakened: a person's approval is checked against what was live at the ask, not at the answer (S-POLICY-05's planted defect)"),
    Plant("platform-records-an-owner-beside-one-live-owner", "check --size=default",
          [(M, 'return self.has("the_platform_records_an_owner_only_then") && held.live_owners() > 0;',
            'return self.has("the_platform_records_an_owner_only_then") && held.live_owners() > 1;')],
          "bound off by one: the platform records an owner while one live owner remains (S-POLICY-09, S-AUTH-03)"),
    Plant("an-erased-owner-still-acts", "check --size=default",
          [(M, "        self.owners.contains(&who) && !self.erased.contains(&who)\n", "        self.owners.contains(&who)\n")],
          "guard weakened: the authorizer lets an erased owner's pseudonym act as an owner (S-POLICY-09)"),
    Plant("a-lost-change-stays-in-the-integrations-view", "check --size=default --set TAILS_LOST=1",
          # Re-anchored (models-round4) past plant round 3's F1 ghost, which now ends the state and its first value.
          [(M, "    pub approver_was_sent: Vec<(u8, Asked)>,\n}", "    pub approver_was_sent: Vec<(u8, Asked)>,\n    pub phantom: Option<Entry>,\n}"),
           (M, "            approver_was_sent: vec![],\n        }]", "            approver_was_sent: vec![],\n            phantom: None,\n        }]"),
           (M, "                next.tail = None;\n                next.tails_lost += 1;", "                next.phantom = s.tail;\n                next.tail = None;\n                next.tails_lost += 1;"),
           (M, "s.log.iter().chain(s.tail.iter()).copied().collect()", "s.log.iter().chain(s.phantom.iter()).chain(s.tail.iter()).copied().collect()")],
          "message dropped: a lost commit stays in the authorizer's memory (S-POLICY-04's planted defect, L2-105)"),
    Plant("fold-forgets-a-revocation", "check --size=default",
          [(M, "        Entry::TakeRole { from, .. } => {\n            held.roles.remove(&from);\n        }",
            "        Entry::TakeRole { from, .. } => {\n            let _ = from;\n        }")],
          "rule out of the projection: a revoked role stays held, in the fold that the authorizer and the properties share (S-POLICY-04: 'the projection of those committed entries')"),
    # The nodes.
    Plant("answer-counts-a-read-served-not-heard", "check --size=adoption",
          [(M, "nodes.iter().all(|node| node.position > position || node.lease_lost)",
            "nodes.iter().all(|node| node.position > position || node.reads.iter().any(|r| r.is_some_and(|r| r > position)) || node.lease_lost)")],
          "reorder: the barrier counts a node once its read is served, before the node has adopted it (S-POLICY-04, S-CLUSTER-01)"),
    Plant("renew-before-adopting-the-read-on-its-way", "check --size=lease",
          [(M, RENEW, 'if s.nodes[node as usize].position as usize != s.log.len() && !s.nodes[node as usize].reads.contains(&Some(s.log.len() as u8)) && self.has("a_lease_comes_back_only_caught_up") {')],
          "reorder: a lapsed node renews once a caught-up read is on its way, before it adopts it (S-POLICY-04)"),
    Plant("renew-one-change-behind", "check --size=lease",
          [(M, RENEW, 'if s.nodes[node as usize].position as usize + 1 < s.log.len() && self.has("a_lease_comes_back_only_caught_up") {')],
          "bound off by one: a lapsed node renews one change behind the log (S-POLICY-04, S-CLUSTER-01)"),
    Plant("renew-caught-up-to-what-is-answered", "check --size=lease --set ENTRIES=3",
          [(M, RENEW, 'if s.answered.iter().any(|p| *p >= s.nodes[node as usize].position) && self.has("a_lease_comes_back_only_caught_up") {')],
          "guard weakened: a lapsed node renews once it has adopted every change answered, not every change committed (S-POLICY-04's words)"),
    Plant("hear-renews-a-lost-lease", "check --size=lease",
          [(M, "                    view.position = heard;\n                }", "                    view.position = heard;\n                    view.lease_lost = false;\n                }")],
          "the author's early draft: any reply heard renews a lapsed lease, a read begun before the lapse included (S-CLUSTER-01, S-POLICY-04)"),
    Plant("the-barrier-never-answers", "check --size=lease",
          [(M, "                if !self.may_answer(s, position) {", "                if true || !self.may_answer(s, position) {")],
          "step out: no change is ever answered (S-POLICY-04)"),
    Plant("the-barrier-never-answers-adoption", "check --size=adoption",
          [(M, "                if !self.may_answer(s, position) {", "                if true || !self.may_answer(s, position) {")],
          "the same at adoption, where the round's one witness of an answer was unreached anyway"),
]

if __name__ == "__main__":
    harness.STATERIGHT = HERE.parent
    harness.load = lambda model: sys.modules[__name__]
    sys.argv[1:1] = [HERE.name]
    harness.main()
