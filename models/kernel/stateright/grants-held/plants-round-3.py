"""Plant round 3 on grants-held: plants by an agent that wrote none of this model, run by ../plant-round-3/plants.py.

Each plant is an exact edit of this model's source on a scratch copy, run at each size the README lists (and a larger one
where a plant needs it). RESULTS-round-3.md says what each found. Written before this model's own plants.py, and
../plant-round-2/plants/grants.py, were read. A plant named `reading-...` changes no step: it adds a property this
model does not have, to show whether the model as it stands allows what SPEC rules out.
"""

SIZES = ["--size=default", "--size=two-versions", "--size=lost-tail", "--size=adoption", "--size=lease"]
DOOR = ["--size=default", "--size=two-versions"]
NODES = ["--size=lost-tail", "--size=adoption", "--size=lease"]

M = "src/model.rs"
P = "src/props.rs"

ANSWER_CHECKS = """                if held.answered.contains(&decision) && self.has("an_answer_is_journaled_once") {
                    return true;
                }
                if self.has("an_approval_is_bound_to_its_content") && shown != held.content {
                    return true;
                }
                let may_stand_for = match by {"""

APPROVER_CHECKS = """                if self.has("an_approval_is_bound_to_its_content") && shown != held.content {
                    return true;
                }
                match asked {
                    Asked::Role(who) => who == Who::Approver"""

LAST_PROPERTY = """        Property::always("the_projection_is_what_the_log_says", the_projection_is_what_the_log_says),
"""

CALL_ON_ITS_WAY = (M, """        for (position, entry) in s.log.iter().enumerate() {
            if matches!(entry, Entry::Ask(_)) {""", """        if let Some(Entry::Ask(_)) = s.tail {
            steps.push(Step::AskApprover(s.log.len() as u8));
        }
        for (position, entry) in s.log.iter().enumerate() {
            if matches!(entry, Entry::Ask(_)) {""")

OWN_COPY = (M, "let reads = if self.has(\"only_what_is_in_the_log_decides\") { s.log.len() } else { Self::seen(s).len() } as u8;",
            "let reads = s.nodes[node as usize].position;")

SENT_TO_THE_APPROVER = [
    (M, "    pub approver_asked: Vec<u8>,\n}", "    pub approver_asked: Vec<u8>,\n    /// Ghost: each call of the approver, by position and what was asked there when it went.\n    pub approver_was_sent: Vec<(u8, Asked)>,\n}"),
    (M, "            approver_asked: vec![],\n        }]", "            approver_asked: vec![],\n            approver_was_sent: vec![],\n        }]"),
    (M, "                let answered = fold(&s.log).answered.contains(&decision);", """                let answered = fold(&s.log).answered.contains(&decision);
                if let Some(Entry::Ask(asked)) = s.log.get(decision as usize).copied().or(s.tail) {
                    if !next.approver_was_sent.contains(&(decision, asked)) {
                        next.approver_was_sent.push((decision, asked));
                        next.approver_was_sent.sort();
                    }
                }"""),
    (P, LAST_PROPERTY, LAST_PROPERTY + """        Property::always("each_approver_answer_answers_the_ask_it_was_sent", |_: &Grants, s: &State| {
            s.log.iter().all(|entry| match *entry {
                Entry::ByApprover { decision, .. } => match s.log.get(decision as usize) {
                    Some(Entry::Ask(asked)) => s.approver_was_sent.contains(&(decision, *asked)),
                    _ => true,
                },
                _ => true,
            })
        }),
"""),
]

CATCH_UP = (P, LAST_PROPERTY, LAST_PROPERTY + """        Property::always("a_node_holding_its_lease_can_catch_up", |m: &Grants, s: &State| {
            let end = s.log.len() as u8;
            (0..m.size.nodes).all(|n| {
                let i = n as usize;
                let gets_there = |st: &State| {
                    (0..2u8).any(|r| {
                        st.nodes[i].reads[r as usize] == Some(end)
                            && m.next_state(st, Step::Hear(n, r)).is_some_and(|after| after.nodes[i].position == end)
                    })
                };
                s.nodes[i].lease_lost
                    || s.nodes[i].position >= end
                    || gets_there(s)
                    || m.next_state(s, Step::Read(n)).is_some_and(|st| gets_there(&st))
                    || (0..2u8).any(|r| {
                        m.next_state(s, Step::Hear(n, r)).is_some_and(|st| m.next_state(&st, Step::Read(n)).is_some_and(|st2| gets_there(&st2)))
                    })
            })
        }),
""")

PLANTS = [
    Plant("control", "check", [], "no plant: every property holds, and which witnesses each size reaches", SIZES + ["--size=long"]),

    # The door: who may answer, and what an answer is bound to.
    Plant(
        "anyone-answers-a-role-ask",
        "check",
        # Re-anchored (models-round4) onto the person branch as F4's rule rewrote it: the same wrong change.
        [(M, """                    other => {
                        let erased = self.has("an_erased_person_answers_nothing") && held.erased.contains(&other);
                        other.is_a_person() && (owner_powers(other) || (held.roles.contains(&other) && !erased))
                    }""", "                    other => other.is_a_person(),")],
        "S-POLICY-05 (its planted variant: one that holds no grant gives a permission), S-POLICY-03: the door lets any person, "
        "with no grant at all, answer a pending ask for the role, so a member can give itself the role",
        DOOR,
    ),
    Plant(
        "approvers-answer-not-bound-to-content",
        "check",
        [(M, APPROVER_CHECKS, """                match asked {
                    Asked::Role(who) => who == Who::Approver""")],
        "S-POLICY-05: every approval commits only if the content it names is still what would take effect. The approver's path "
        "forgets the content check (the journaled input hash taken for it), while a person's answer keeps it",
        DOOR,
    ),
    Plant(
        "a-person-answers-what-the-approver-answered",
        "check",
        [(M, ANSWER_CHECKS, ANSWER_CHECKS.replace(
            "if held.answered.contains(&decision) && self.has(\"an_answer_is_journaled_once\") {",
            "if seen.iter().any(|e| matches!(*e, Entry::Answer { decision: d, .. } if d == decision)) && self.has(\"an_answer_is_journaled_once\") {"))],
        "S-POLICY-05 (an approval names one pending decision), S-POLICY-10 (the answer is journaled): a person's answer checks "
        "only earlier persons' answers, so a decision the approver already answered is answered again",
        DOOR,
    ),
    Plant(
        "an-agent-deploys-for-an-erased-owner",
        "check",
        [(M, "Entry::Deploy { by, content } => !by_owner(by) || content == held.content,",
          "Entry::Deploy { by, content } => !(by_owner(by) || (matches!(by, Who::AgentForFirstOwner | Who::TimerOfFirstOwner) && held.owners.contains(&Who::FirstOwner))) || content == held.content,")],
        "S-POLICY-10 (the standing policy changes only by an owner's move), S-POLICY-09 (an erased owner's grant is a pseudonym no "
        "one acts as), decision 134: the door gives an agent or a timer of the first owner that person's deploy, reading the owner "
        "rows without the erasure",
        DOOR,
    ),
    Plant(
        "an-agent-for-an-owner-adds-an-owner",
        "check",
        [(M, """                if held.live_owners() == 0 {
                    return self.has("only_the_platform_records_a_new_owner_after_the_last_is_erased");
                }
                self.has("only_an_owner_changes_the_owners") && !by_owner(by)""",
          """                if held.live_owners() == 0 {
                    return self.has("only_the_platform_records_a_new_owner_after_the_last_is_erased");
                }
                self.has("only_an_owner_changes_the_owners") && !(by_owner(by) || (by == Who::AgentForFirstOwner && held.is_owner(Who::FirstOwner)))""")],
        "decision 134 read at the owners: an agent acting for a live owner holds that person's ownership at the door, so it adds an "
        "owner. S-POLICY-09 says owners change only by a move a current owner makes; whether the agent's move is one is a reading",
        ["--size=default"],
    ),
    Plant(
        "the-approvers-yes-on-a-role-also-makes-an-owner",
        "check",
        [(M, """                    Asked::Role(who) => {
                        held.roles.insert(*who);
                    }""", """                    Asked::Role(who) => {
                        held.roles.insert(*who);
                        if matches!(entry, Entry::ByApprover { .. }) {
                            held.owners.insert(*who);
                        }
                    }""")],
        "S-POLICY-10 (its planted variant: the kernel commits a lasting grant wider than the request asked; the move writes only "
        "the grant the answer approves), S-POLICY-09: the projection takes the approver's yes on a role as ownership too",
        DOOR,
    ),
    Plant(
        "approver-called-about-an-ask-on-its-way",
        "check",
        [(M, """        for (position, entry) in s.log.iter().enumerate() {
            if matches!(entry, Entry::Ask(_)) {""", """        if let Some(Entry::Ask(_)) = s.tail {
            steps.push(Step::AskApprover(s.log.len() as u8));
        }
        for (position, entry) in s.log.iter().enumerate() {
            if matches!(entry, Entry::Ask(_)) {""")],
        "S-POLICY-10 (the kernel sends the decision's id and content hash, and commits the approver's answer to that decision), "
        "S-POLICY-04 (nothing takes effect before its commit): the kernel calls the approver about an ask still on its way; the "
        "ask's commit is lost and another ask lands at its position, and the approver's answer to the first commits to the second",
        ["--size=default --set TAILS_LOST=1", "--size=two-versions --set TAILS_LOST=1"],
    ),

    # The barrier and the leases.
    Plant(
        "the-barrier-counts-a-node-at-the-change-as-past-it",
        "check",
        [(M, "nodes.iter().all(|node| node.position > position || node.lease_lost)",
          "nodes.iter().all(|node| node.position >= position || node.lease_lost)")],
        "S-POLICY-04, S-CLUSTER-01: a change is answered once every node has adopted it. Off by one: a node whose position is the "
        "change's own (it has adopted what came before, not the change) counts as having adopted it",
        NODES,
    ),
    Plant(
        "the-barrier-asks-only-the-first-node",
        "check",
        [(M, "nodes.iter().all(|node| node.position > position || node.lease_lost)",
          "nodes.iter().take(1).all(|node| node.position > position || node.lease_lost)")],
        "S-POLICY-04, S-CLUSTER-01: every node that may commit or answer for the app's actors. The barrier's membership is one node "
        "short, as a stale member list would make it",
        NODES,
    ),
    Plant(
        "renew-caught-up-to-the-lapse",
        "check",
        [(M, "if s.nodes[node as usize].position as usize != s.log.len() && self.has(\"a_lease_comes_back_only_caught_up\") {",
          "if s.nodes[node as usize].position < s.nodes[node as usize].lapsed_at && self.has(\"a_lease_comes_back_only_caught_up\") {")],
        "S-POLICY-04: a node whose lease ran out decides nothing until it has adopted every change committed meanwhile. The renewal "
        "checks only that the node has what was committed before its lapse",
        ["--size=lease", "--size=lease --set ENTRIES=3"],
    ),
    Plant(
        "a-read-serves-the-nodes-own-copy",
        "check",
        [(M, "let reads = if self.has(\"only_what_is_in_the_log_decides\") { s.log.len() } else { Self::seen(s).len() } as u8;",
          "let reads = s.nodes[node as usize].position;")],
        "S-POLICY-04 (the authority is the projection of committed entries up to the position the node has adopted, with no "
        "decision cache), S-CLUSTER-01: a node's read of the control log is served from its own copy, so it never adopts a change "
        "and the barrier never answers one. Safe; a liveness defect",
        NODES,
    ),

    # Readings: properties this model doesn't have, added with no change to a step.
    Plant(
        "reading-an-erased-person-makes-no-move",
        "check",
        [(P, LAST_PROPERTY, LAST_PROPERTY + """        Property::always("an_erased_person_makes_no_move", |_: &Grants, s: &State| {
            s.log.iter().enumerate().all(|(i, entry)| {
                let by = match *entry {
                    Entry::GiveOwner { by, .. } | Entry::TakeOwner { by, .. } | Entry::GiveRole { by, .. } | Entry::TakeRole { by, .. } => by,
                    Entry::GiveLink { by } | Entry::TakeLink { by } | Entry::Deploy { by, .. } | Entry::Answer { by, .. } => by,
                    _ => return true,
                };
                !fold(&s.log[..i]).erased.contains(&by)
            })
        }),
""")],
        "S-POLICY-09 and S-LOG-08: an erased person's grant stays on the log under a pseudonym no one can act as. Reads that no "
        "entry is a move by a person erased before it",
        ["--size=default", "--size=long"],
    ),
    Plant(
        "reading-no-ask-about-the-owners-goes-to-the-approver",
        "check",
        [(P, LAST_PROPERTY, LAST_PROPERTY + """        Property::always("no_ask_about_the_owners_goes_to_the_approver", |_: &Grants, s: &State| {
            s.approver_asked.iter().all(|d| !matches!(s.log.get(*d as usize), Some(Entry::Ask(Asked::Ownership(_)))))
        }),
""")],
        "S-POLICY-10: a request about the owners (or the approver, its envelope, the standing policy) goes only to an owner. Reads "
        "that the kernel never calls the approver about an ask for ownership",
        ["--size=default"],
    ),

    # Readings for the two plants above the model doesn't catch: the property each needs, alone and beside its plant.
    Plant("reading-the-approvers-answer-commits-to-what-it-was-sent", "check", SENT_TO_THE_APPROVER,
          "S-POLICY-10: the approver's answer is committed to the decision it was sent, by id and content. A ghost keeps each call's "
          "position and ask; the property reads that each approver's answer on the log answers the ask its call was about. No plant",
          DOOR + ["--size=default --set TAILS_LOST=1"]),
    Plant("reading-the-approvers-answer-commits-to-what-it-was-sent-with-the-early-call", "check",
          SENT_TO_THE_APPROVER + [CALL_ON_ITS_WAY],
          "the same property beside approver-called-about-an-ask-on-its-way",
          ["--size=default --set TAILS_LOST=1", "--size=two-versions --set TAILS_LOST=1"]),
    Plant("reading-a-node-holding-its-lease-can-catch-up", "check", [CATCH_UP],
          "S-POLICY-04, S-CLUSTER-01, in G-6's shape: a node that holds its lease can always read and hear its way to the log's end, "
          "read through next_state. No plant", NODES),
    Plant("reading-a-node-holding-its-lease-can-catch-up-with-its-own-copy", "check", [CATCH_UP, OWN_COPY],
          "the same property beside a-read-serves-the-nodes-own-copy", NODES),
]
