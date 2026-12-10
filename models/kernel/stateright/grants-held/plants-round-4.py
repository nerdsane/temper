"""Plant round 4 on grants-held, run by ../plant-round-4/plants.py.

These are round 4's plants. Each was described by an agent that saw only this model's property list and SPEC rows, never its
code; those descriptions (round4-plants/grants-held.md) are the source RESULTS-round-4.md cites. The edits below are a second
agent's, who kept to the descriptions: each makes the model do the wrong thing its description says and nothing else. A
description the model as it stands can't express is in NOT_EXPRESSIBLE, with what the model lacks.
"""

SIZES = ["--size=default", "--size=two-versions", "--size=adoption", "--size=lease", "--size=lost-tail"]
# The sizes where anyone but the first owner moves: the others are plain changes of the member's role, with no ask, no
# erasure and no agent.
EGRESS = ["--size=default", "--size=two-versions"]

M = "src/model.rs"

PLANTS = [
    Plant("control", "check", [], "no plant", SIZES),
    # The authorizer stops refusing a give of a held role, and the projection counts grant rows, as a store of rows does: a take
    # removes one, and a holder with another row keeps the role. An answer to a holder's ask for the role is a row too.
    Plant(
        "giving-a-held-role-writes-a-second-row",
        "check",
        [
            (M, "                if !to.is_a_person() || to == Who::Guest || held.roles.contains(&to) {",
             "                if !to.is_a_person() || to == Who::Guest {"),
            (M, "fn apply(held: &mut Authority, log: &[Entry], _position: usize, entry: Entry) {",
             "fn apply(held: &mut Authority, log: &[Entry], position: usize, entry: Entry) {"),
            (M, """        Entry::TakeRole { from, .. } => {
            held.roles.remove(&from);
        }
""", """        Entry::TakeRole { from, .. } => {
            // Each grant of the role is a row of its own, and a take removes one: the holder keeps the role while another stands.
            let rows: i32 = log[..position]
                .iter()
                .map(|one| match one {
                    Entry::GiveRole { to, .. } if *to == from => 1,
                    Entry::TakeRole { from: other, .. } if *other == from => -1,
                    Entry::Answer { decision, .. } | Entry::ByApprover { decision, .. }
                        if log.get(*decision as usize) == Some(&Entry::Ask(Asked::Role(from))) =>
                    {
                        1
                    }
                    _ => 0,
                })
                .sum();
            if rows <= 1 {
                held.roles.remove(&from);
            }
        }
"""),
        ],
        "S-POLICY-03 as decision 157 reads it (a grant its holder holds is refused as no change), S-POLICY-04: giving a held role "
        "commits a second row, and a later take removes one, so the holder keeps the role",
        SIZES,
    ),
    Plant(
        "an-owner-is-refused-while-the-approver-holds-the-ask",
        "check",
        [(M, """            Entry::Answer { by, decision, shown } => {
                let Some(Entry::Ask(asked)) = seen.get(decision as usize).copied() else {
                    return true;
                };
""", """            Entry::Answer { by, decision, shown } => {
                let Some(Entry::Ask(asked)) = seen.get(decision as usize).copied() else {
                    return true;
                };
                // A decision with an outstanding approver call belongs to the approver.
                if s.approver_asked.contains(&decision) && !held.answered.contains(&decision) {
                    return true;
                }
""")],
        "S-POLICY-10 (an owner may always approve or revoke directly): once a decision is sent to the approver, a person's direct "
        "answer is refused until the approver answers, so a decision it never answers waits for good",
        EGRESS,
    ),
    # The authorizer gave an agent no owner's move; here it holds its person's grants, looked up by the grant row, which erasure keeps.
    # Since decision 164 (d) the authorizer gives the agent its live owner's moves (`Who::holds_the_grants_of`), so the same defect is
    # anchored on that line: the agent also acts while its owner's row stands erased.
    Plant(
        "an-agent-for-an-erased-owner-keeps-the-owners-powers",
        "check",
        [(M, "        let by_owner = |who: Who| who.holds_the_grants_of().is_some_and(owner_powers);",
          """        // An agent holds the grants of the person it acts for, looked up under the acting_for id: the grant row, which an
        // erasure keeps under a pseudonym.
        let by_owner = |who: Who| {
            who.holds_the_grants_of().is_some_and(owner_powers)
                || (who == Who::AgentForFirstOwner && held.owners.contains(&Who::FirstOwner))
        };""")],
        "S-POLICY-09 (once the last owner is erased no owner-only step is taken until the platform records one), decision 134: an "
        "agent acting for a person gets their grants by a lookup erasure leaves working, so it acts as the erased owner",
        EGRESS,
    ),
    Plant(
        "an-approval-checks-the-decisions-hash-not-the-served-version",
        "check",
        [
            (M, """                if self.has("an_approval_is_bound_to_its_content") && shown != held.content {
                    return true;
                }
                let may_stand_for = match by {""", """                // Checked against the content stored with the decision, as served when it was asked, not as served now.
                if self.has("an_approval_is_bound_to_its_content") && shown != fold(&seen[..decision as usize]).content {
                    return true;
                }
                let may_stand_for = match by {"""),
            (M, """                if self.has("an_approval_is_bound_to_its_content") && shown != held.content {
                    return true;
                }
                match asked {""", """                // Checked against the content stored with the decision, as served when it was asked, not as served now.
                if self.has("an_approval_is_bound_to_its_content") && shown != fold(&seen[..decision as usize]).content {
                    return true;
                }
                match asked {"""),
        ],
        "S-POLICY-05 (an approval commits only if its content is still what would take effect): an approval is checked against "
        "the decision's stored content, not recomputed against the served version, so it commits after a deploy moved it",
        EGRESS,
    ),
]

NOT_EXPRESSIBLE = [
    ("the-approvers-yes-is-committed-outside-its-envelope",
     "No envelope: the approver's grant carries no kinds of approval, consequence classes, budget or expiry, and no ask has "
     "any to check against one."),
    ("a-node-acknowledges-before-its-older-work-has-landed",
     "Nodes here decide nothing that lands: a node is its adopted position, with no move decided under it and landed in a "
     "later step, and no acknowledgement apart from may_answer reading positions."),
    ("a-node-decides-from-a-cache-adoption-does-not-clear",
     "Nodes here take no requests and make no decisions to keep: a node's authority is fold of its adopted prefix, so there "
     "is no decision store to leave stale."),
]
