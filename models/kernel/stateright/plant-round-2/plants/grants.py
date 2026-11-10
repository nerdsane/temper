"""grants: who may change the owners and give the role, what an approval is bound to, what a node may decide under.
S-POLICY-03, 04, 05, 09, 10, 11, with S-CLUSTER-01's lease and S-AUTH-03's platform record."""

M = "src/model.rs"
RENEW = 'if s.nodes[node as usize].position as usize != s.log.len() && self.has("a_lease_comes_back_only_caught_up") {'

PLANTS = [
    Plant("control", "check --size=default", [], "no plant: the door, every caller"),
    Plant("control-two-versions", "check --size=two-versions", [], "no plant, two contents"),
    Plant("control-lost-tail", "check --size=lost-tail", [], "no plant, a lost tail and a node"),
    Plant("control-adoption", "check --size=adoption", [], "no plant, two nodes"),
    Plant("control-lease", "check --size=lease", [], "no plant, two nodes and a lapse"),
    Plant("control-long", "check --size=long --threads=4", [], "lift a bound: no plant, four entries at the door"),
    Plant("control-lease-bounds-lifted", "check --size=lease --set ENTRIES=3 --set LEASES_LOST=2 --set TAILS_LOST=1 --threads=4", [],
          "lift a bound: no plant, three changes, both leases lapsing, a lost tail"),
    # The door.
    Plant("last-owner-counted-with-the-erased", "check --size=default",
          [(M, 'if self.has("the_last_owner_is_never_taken") && held.live_owners() == 1 && held.is_owner(from) {',
            'if self.has("the_last_owner_is_never_taken") && held.owners.len() == 1 && held.is_owner(from) {')],
          "guard weakened: the last-owner check counts an erased owner's row, so the last live owner can be taken (S-POLICY-09: 'never removes the last owner')"),
    Plant("a-member-deploys", "check --size=default",
          [(M, "Entry::Deploy { by, content } => !by_owner(by) || content == held.content,",
            "Entry::Deploy { by, content } => !(by_owner(by) || by == Who::Member) || content == held.content,")],
          "guard out: a member with no owner grant moves the served version (S-POLICY-05: a change 'takes effect only as ... the approved change'; S-POLICY-10: the standing policy changes 'only by an owner's move')"),
    Plant("a-member-makes-a-link", "check --size=default",
          [(M, "Entry::GiveLink { by } => held.link || !by_owner(by),",
            "Entry::GiveLink { by } => held.link || !(by_owner(by) || by == Who::Member),")],
          "guard out: a member makes an anyone-with-the-link grant policy doesn't let it make (S-POLICY-11: 'a move that policy allows makes such a grant'; S-POLICY-03)"),
    Plant("a-member-takes-a-role", "check --size=default",
          [(M, "Entry::TakeRole { by, from } => !held.roles.contains(&from) || !by_owner(by),",
            "Entry::TakeRole { by, from } => !held.roles.contains(&from) || !(by_owner(by) || by == Who::Member),")],
          "guard out: a member revokes another's role (S-POLICY-03/04: a grant changes only by a move policy allows)"),
    Plant("the-approver-is-never-called", "check --size=default",
          [(M, "            if matches!(entry, Entry::Ask(_)) {", "            if matches!(entry, Entry::Ask(_)) && false {")],
          "message dropped: the approver is never called, and its answers still commit (S-POLICY-10: a request 'first goes to the app's approver ... and the answer is journaled')"),
    Plant("approval-bound-to-the-content-at-its-ask", "check --size=two-versions",
          [(M, """                if self.has("an_approval_is_bound_to_its_content") && shown != held.content {
                    return true;
                }
                let may_stand_for""", """                if self.has("an_approval_is_bound_to_its_content") && shown != fold(&seen[..decision as usize]).content {
                    return true;
                }
                let may_stand_for""")],
          "guard weakened: a person's approval is checked against what was live at the ask, not at the answer (S-POLICY-05's planted defect: 'commits only if that content is still what would take effect')"),
    Plant("platform-records-an-owner-beside-one-live-owner", "check --size=default",
          [(M, 'return self.has("the_platform_records_an_owner_only_then") && held.live_owners() > 0;',
            'return self.has("the_platform_records_an_owner_only_then") && held.live_owners() > 1;')],
          "bound off by one: the platform records an owner while one live owner remains (S-POLICY-09, S-AUTH-03)"),
    Plant("an-erased-owner-still-acts", "check --size=default",
          [(M, "        self.owners.contains(&who) && !self.erased.contains(&who)\n", "        self.owners.contains(&who)\n")],
          "guard weakened: the door lets an erased owner's pseudonym act as an owner (S-POLICY-09: 'a pseudonym no one can act as')"),
    Plant("a-lost-change-stays-in-the-doors-view", "check --size=default --set TAILS_LOST=1",
          [(M, "    pub approver_asked: Vec<u8>,\n}", "    pub approver_asked: Vec<u8>,\n    pub phantom: Option<Entry>,\n}"),
           (M, "            approver_asked: vec![],\n        }]", "            approver_asked: vec![],\n            phantom: None,\n        }]"),
           (M, "                next.tail = None;\n                next.tails_lost += 1;", "                next.phantom = s.tail;\n                next.tail = None;\n                next.tails_lost += 1;"),
           (M, "s.log.iter().chain(s.tail.iter()).copied().collect()", "s.log.iter().chain(s.phantom.iter()).chain(s.tail.iter()).copied().collect()")],
          "message dropped: a lost commit stays in the door's memory, so later moves are decided under it (S-POLICY-04's planted defect, L2-105)"),
    Plant("fold-forgets-a-revocation", "check --size=default",
          [(M, "        Entry::TakeRole { from, .. } => {\n            held.roles.remove(&from);\n        }",
            "        Entry::TakeRole { from, .. } => {\n            let _ = from;\n        }")],
          "rule out of the projection: a revoked role stays held, in the fold that the door and the properties share (S-POLICY-04: 'the projection of those committed entries')"),
    # The nodes.
    Plant("answer-counts-a-read-served-not-heard", "check --size=adoption",
          [(M, "nodes.iter().all(|node| node.position > position || node.lease_lost)",
            "nodes.iter().all(|node| node.position > position || node.reads.iter().any(|r| r.is_some_and(|r| r > position)) || node.lease_lost)")],
          "reorder: the barrier counts a node once its read is served, before the node has adopted it (S-POLICY-04, S-CLUSTER-01)"),
    Plant("renew-before-adopting-the-read-on-its-way", "check --size=lease",
          [(M, RENEW, 'if s.nodes[node as usize].position as usize != s.log.len() && !s.nodes[node as usize].reads.contains(&Some(s.log.len() as u8)) && self.has("a_lease_comes_back_only_caught_up") {')],
          "reorder: a lapsed node renews once a caught-up read is on its way, before it adopts it (S-POLICY-04: 'until it has adopted every change committed meanwhile')"),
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
          "step out: no change is ever answered (S-POLICY-04: a change 'is answered only once ...'; whether it is answered at all)"),
]

# Probes: the same plant with one property added in the scratch copy, the property SPEC's words ask for, to show the plant
# breaks a promise and not only a guard. Each probe is a proposal, not a change to the model.
P = "src/props.rs"
AT = '        Property::sometimes("an_owner_gives_ownership_to_another",'


def probe(name, body):
    return (P, AT, f'        Property::always("{name}", {body}),\n' + AT)


def by_an_owner(pattern):
    return ("|_: &Grants, s: &State| s.log.iter().enumerate().all(|(i, e)| match *e { " + pattern
            + " => { let h = fold(&s.log[..i]); by.is_a_person() && h.is_owner(by) } _ => true })")


LAST = probe("probe_no_move_takes_the_last_live_owner",
             "|_: &Grants, s: &State| s.log.iter().enumerate().all(|(i, e)| match *e { Entry::TakeOwner { from, .. } => { let h = fold(&s.log[..i]); !(h.is_owner(from) && h.live_owners() == 1) } _ => true })")
DEPLOY = probe("probe_each_deploy_was_an_owners", by_an_owner("Entry::Deploy { by, .. }"))
LINK = probe("probe_each_link_change_was_an_owners", by_an_owner("Entry::GiveLink { by } | Entry::TakeLink { by }"))
TAKE = probe("probe_each_role_taken_was_by_an_owner", by_an_owner("Entry::TakeRole { by, .. }"))
CALLED = probe("probe_each_approver_answer_follows_its_call",
               "|_: &Grants, s: &State| s.log.iter().all(|e| match *e { Entry::ByApprover { decision, .. } => s.approver_asked.contains(&decision), _ => true })")


def with_probe(name, edit):
    base = next(p for p in PLANTS if p.name == name)
    return Plant(name + "+probe", base.args, base.edits + [edit], base.aims + "; with a probe property")


PLANTS += [
    with_probe("last-owner-counted-with-the-erased", LAST),
    with_probe("a-member-deploys", DEPLOY),
    with_probe("a-member-makes-a-link", LINK),
    with_probe("a-member-takes-a-role", TAKE),
    with_probe("the-approver-is-never-called", CALLED),
    Plant("control+probes", "check --size=default", [LAST, DEPLOY, LINK, TAKE, CALLED],
          "no plant, with the five probe properties: which of them the model as it stands already breaks"),
]
