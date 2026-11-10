"""Plant round 3 on board-held: plants by an agent that wrote none of this model, run by ../plant-round-3/plants.py.

Each plant is an exact edit of this model's source on a scratch copy, run at each size the README lists. RESULTS-round-3.md
says what each found. Written before this model's own plants.py, and plant-round-2's board plants, were read.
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

END_OF = """    fn end_of(s: &State, proposal: u8) -> Option<bool> {
        s.control.log.iter().chain(s.control.tail.iter()).find_map(|entry| match entry {"""

PLANTS = [
    Plant("control", "check", [], "no plant: every property holds; which witnesses are reached at which size", SIZES),
    # A wrong rule: the restore's window off by one life.
    Plant(
        "the-window-lets-in-the-life-before",
        "check",
        [(M, 'if held.stored_by.is_none_or(|by| by <= life) || !self.has("a_restore_stops_at_the_first_snapshot") {',
          'if held.stored_by.is_none_or(|by| by <= life + 1) || !self.has("a_restore_stops_at_the_first_snapshot") {')],
        "section 0's window, S-CLUSTER-02, S-EVOLVE-10: an actor's late write of life L lands while the newest stored snapshot is "
        "L+1's too, so the life just before the one that stored lands behind its snapshot",
        SIZES,
    ),
    # A missing step: a snapshot that doesn't mark its life.
    Plant(
        "an-actors-snapshot-keeps-the-first-lifes-mark",
        "check",
        [(M, "next.actors[actor as usize].stored_by = Some(s.node.life);",
          "next.actors[actor as usize].stored_by = held.stored_by.or(Some(s.node.life));")],
        "section 0: a restore starts from the newest area that holds a snapshot; here the area marker is written once, by the "
        "first life, and a later life's snapshot doesn't move it, so an older life's write lands behind it",
        SIZES,
    ),
    Plant(
        "the-control-snapshot-keeps-the-first-lifes-mark",
        "check",
        [(M, "next.control.stored_by = Some(s.node.life);", "next.control.stored_by = s.control.stored_by.or(Some(s.node.life));")],
        "section 0, S-EVOLVE-03: the control actor's snapshot marks only the first life, so a dead life's deploy lands behind a "
        "later life's snapshot",
        SIZES,
    ),
    # A wrong rule: what a move records.
    Plant(
        "a-move-records-the-checked-head-not-its-row",
        "check",
        [(M, "let commit = is_move.then_some(Commit { position: row.0, bundle: row.1 });",
          "let commit = is_move.then_some(Commit { position: s.control.checked, bundle: row.1 });")],
        "S-VERIFY-02, S-EVOLVE-10: a move records the control log's checked length, not the position its row named, beside the "
        "row's bundle",
        SIZES,
    ),
    # A wrong rule: the barrier passes what the node heard wanted, not what it adopted.
    Plant(
        "the-barrier-passes-what-is-wanted",
        "check",
        [(M, "next.node.passed = Some(adopted);", "next.node.passed = Some(adopted.max(s.node.wants.unwrap_or(0)));")],
        "S-CLUSTER-01 (a node acknowledges a change with the position it adopted), S-EVOLVE-03: the barrier row takes the "
        "position the node was told of, ahead of the one it adopted",
        SIZES,
    ),
    # A wrong rule: a read of the pointer that reads only what passed a reply check.
    Plant(
        "a-read-of-the-pointer-sees-only-checked-entries",
        "check",
        [(M, "let read = Self::head(&s.control.log, s.control.tail);",
          "let read = Self::head(&s.control.log[..s.control.checked as usize], None);")],
        "S-EVOLVE-03, S-CLUSTER-02: the node's read of the pointer reads the confirmed prefix only, so a deploy landed and not "
        "yet checked is behind the read, which then clears what the node wanted",
        SIZES,
    ),
    # A guard added: new starts wait out the drain (a gap).
    Plant(
        "new-starts-wait-for-the-drain",
        "check",
        [(M, START_GUARD, START_GUARD + """                if s.node.older.iter().any(|id| s.open.iter().any(|handler| handler.id == *id)) {
                    return None;
                }
""")],
        "S-EVOLVE-03 ('stops no new move', 'no gap'), S-VERIFY-02: the swap holds new starts until what was open when the row "
        "moved has ended",
        SIZES,
    ),
    # A guard added: a node that knows it is behind starts nothing (a gap).
    Plant(
        "starts-wait-while-the-node-is-behind",
        "check",
        [(M, START_GUARD, START_GUARD + """                if s.node.wants > s.node.adopted {
                    return None;
                }
""")],
        "S-EVOLVE-03, S-VERIFY-02 ('serves its old hash with no gap ... across the flip'): a node told of a deploy starts nothing "
        "until it has adopted it",
        SIZES,
    ),
    # A step moved: the deploy's signal given when its write lands, not in its handler.
    Plant(
        "the-signal-waits-for-the-deploy-to-land",
        "check",
        [
            (M, """                next.control.tail = Some(Entry::Deploy { bundle, parent });
                // Told in the handler, outside its transaction, so it stays if the write never commits.
                next.node.wants_row = Some(s.control.log.len() as u8 + 1);
""", """                next.control.tail = Some(Entry::Deploy { bundle, parent });
"""),
            (M, """                let entry = s.control.tail?;
                next.control.tail = None;
                next.control.log.push(entry);
""", """                let entry = s.control.tail?;
                next.control.tail = None;
                if matches!(entry, Entry::Deploy { .. }) {
                    next.node.wants_row = Some(s.control.log.len() as u8 + 1);
                }
                next.control.log.push(entry);
"""),
        ],
        "S-EVOLVE-03: the node is told of a deploy only when its write lands in this life, so a deploy that lands late, from a "
        "dead life, tells no one",
        SIZES,
    ),
    # A wrong rule: the deploy's conditional read against the confirmed prefix.
    Plant(
        "a-deploy-checks-its-parent-against-checked-entries",
        "check",
        [(M, "let (_, head) = Self::head(&s.control.log, s.control.tail);",
          "let (_, head) = Self::head(&s.control.log[..s.control.checked as usize], None);")],
        "S-EVOLVE-03: a deploy commits only if the pointer still names its parent; here the parent is compared with the head of "
        "what passed a reply check, so a landed, unchecked deploy is missed",
        SIZES,
    ),
    # A wrong rule: the reply check off by one.
    Plant(
        "the-reply-check-is-off-by-one",
        "check",
        [(M, "let checked = position <= s.control.checked;", "let checked = position <= s.control.checked + 1;")],
        "S-CLUSTER-01, S-VERIFY-02: a read's reply passes its check one entry early, so the row may name a position whose entry "
        "has not passed a check",
        SIZES,
    ),
    # A guard dropped and a read changed: an admission's end journaled twice, the deploy reading the last.
    Plant(
        "an-admission-ends-twice-and-the-deploy-reads-the-last",
        "check",
        [
            # At most two ends of one proposal, so the log stays bounded.
            (M, "if !Self::control_serves(s) || Self::end_of(s, proposal).is_some() {",
             "if !Self::control_serves(s) || s.control.log.iter().chain(s.control.tail.iter())"
             ".filter(|entry| matches!(entry, Entry::End { proposal: p, .. } if *p == proposal)).count() >= 2 {"),
            (M, END_OF, END_OF.replace("s.control.tail.iter()).find_map", "s.control.tail.iter()).rev().find_map")),
        ],
        "S-VERIFY-02 (a refused admission ends in a typed outcome), S-VERIFY-08 (final for that proposal), S-WORK-07 (one end): "
        "a retried end journals a second verdict for one proposal, and the deploy reads the latest, so a refused proposal "
        "ended again as admitted deploys",
        SIZES,
    ),
]

# Probes: the reading RESULTS-round-3.md proposes for the one plant above that no property caught, as a property added to a
# scratch copy. It must hold on the model as it stands and fail on the plant.
P = "src/props.rs"
FIRST_END = (P, """        Property::always("no_move_replies_before_its_write_has_landed", no_move_replies_before_its_write_has_landed),
""", """        Property::always("no_move_replies_before_its_write_has_landed", no_move_replies_before_its_write_has_landed),
        Property::always("a_deploy_follows_the_first_end_of_its_proposal", |_: &Board, s: &State| {
            s.control.log.iter().enumerate().all(|(i, entry)| match entry {
                Entry::Deploy { bundle, .. } => {
                    let before = &s.control.log[..i];
                    let proposal = before.iter().find_map(|one| match one {
                        Entry::Propose { proposal, bundle: b, .. } if b == bundle => Some(*proposal),
                        _ => None,
                    });
                    let first_end = before.iter().find_map(|one| match one {
                        Entry::End { proposal: p, admitted, .. } if Some(*p) == proposal => Some(*admitted),
                        _ => None,
                    });
                    first_end == Some(true)
                }
                _ => true,
            })
        }),
""")
_twice = next(p for p in PLANTS if p.name == "an-admission-ends-twice-and-the-deploy-reads-the-last")
PLANTS += [
    Plant("probe-control", "check", [FIRST_END],
          "probe: the proposed a_deploy_follows_the_first_end_of_its_proposal, on the model as it stands", SIZES),
    Plant("probe-an-admission-ends-twice-and-the-deploy-reads-the-last", "check", _twice.edits + [FIRST_END],
          "probe: the proposed property, on the plant it answers (two-asks left out: the plant there ran out of memory)", SIZES[:4]),
]
