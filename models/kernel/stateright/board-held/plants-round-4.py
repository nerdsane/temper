"""Plant round 4 on board-held, run by ../plant-round-4/plants.py.

These are round 4's plants. Each was described by an agent that saw only this model's property list and SPEC rows, never its
code; those descriptions (round4-plants/board-held.md) are the source RESULTS-round-4.md cites. The edits below are a second
agent's, who kept to the descriptions: each makes the model do the wrong thing its description says and nothing else. A
description the model as it stands can't express is in NOT_EXPRESSIBLE, with what the model lacks.
"""

SIZES = [
    "--size=default",
    "--size=restart",
    "--size=restart --set RESTARTS=2",
    "--size=two-from-one-base",
    "--size=two-asks",
]

M = "src/model.rs"

START_GUARD = """            Step::Start { actor, is_move } => {
                if !s.actors[actor as usize].snapshot {
                    return None;
                }
"""

PLANTS = [
    Plant("control", "check", [], "no plant", SIZES),
    # A node comes back only as a new life here (no lease lapses), so only the sizes with a restart.
    Plant(
        "a-node-back-from-a-lost-lease-serves-under-its-old-row",
        "check",
        [(M, """                next.node = Node {
                    life: s.node.life + 1,
""", """                // The new life seeds its row from the row it held before, and its handlers start at once.
                next.node = Node {
                    life: s.node.life + 1,
                    row: s.node.row,
""")],
        "S-EVOLVE-03 (a node decides nothing until it has adopted the deploy), S-CLUSTER-02 (it serves what it adopted, read from "
        "the control actor's holder): a new life seeds its row from the last life's and starts handlers before its first read",
        ["--size=restart", "--size=restart --set RESTARTS=2"],
    ),
    # Only the control actor's writes have a reply check here, so this is the deploy's half of the description.
    Plant(
        "the-reply-check-is-begun-before-the-write-lands",
        "check",
        [(M, "                if !s.control.snapshot || s.control.checked as usize >= s.control.log.len() {",
          """                // The check is begun when the handler returns, before its write has landed, and its pass is kept.
                if !s.control.snapshot || s.control.checked as usize >= s.control.log.len() + usize::from(s.control.tail.is_some()) {""")],
        "S-LOG-02 (the holder still owns the actor, confirmed after the write), section 0: the reply check passes a control "
        "entry while its write is still on its way, and the pass stands if the write is lost with its life",
        SIZES,
    ),
    # `two-from-one-base` starts no handler at all (no moves, no reads), so the lock has nothing to stop there.
    Plant(
        "moves-wait-while-an-admission-runs",
        "check",
        [(M, START_GUARD, START_GUARD + """                // No handler starts while one of the app's proposals has an admission start with no end in the control log. A
                // start of an older life has ended unknown.
                let admission_runs = (0..self.size.proposals.len() as u8).any(|p| {
                    Self::proposal(s, p).is_some_and(|(_, _, life)| life == s.node.life) && Self::end_of(s, p).is_none()
                });
                if admission_runs {
                    return None;
                }
""")],
        "S-VERIFY-02 (the app serves its old hash with no gap while admission runs), S-EVOLVE-03 (the barrier stops no new "
        "move): nodes start no handler from an admission's start to its end",
        ["--size=default", "--size=restart", "--size=restart --set RESTARTS=2", "--size=two-asks"],
    ),
]

NOT_EXPRESSIBLE = [
    ("a-message-runs-before-its-receiver-takes-up-the-senders-position",
     "No messages between the app's actors, and one node whose one row every actor's handlers read, so no actor adopts a "
     "deploy before another."),
    ("the-count-takes-a-replaced-holders-acknowledgement",
     "One node: no takeover of an actor by another node, no actor epochs and no acknowledgements; the count is this node's "
     "own barrier row."),
    ("a-read-reply-leaves-before-what-it-read-has-landed",
     "A read here reads only the row: its handler has no commit and is landed from its start, and it reads none of its actor's "
     "moves, so there is no write it read for its reply to wait on, and no wait on the read path to drop."),
    ("a-move-takes-its-bundle-and-its-position-at-different-times",
     "A handler reads the row, decides and writes its commit in the one Start step; nothing of its commit is read later, so "
     "the row can't move between its read of the bundle and its commit."),
]
