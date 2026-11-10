"""board: one node's pointer, row, drain, older life and answer (S-VERIFY-02, S-EVOLVE-03, S-EVOLVE-10, S-CLUSTER-02,
S-CLUSTER-01's one-node form)."""

M = "src/model.rs"

PLANTS = [
    Plant("control", "check --size=default", [], "no plant: the model as it stands"),
    Plant("control-restart", "check --size=restart", [], "no plant, the process dies in the middle"),
    Plant("control-two-from-one-base", "check --size=two-from-one-base", [], "no plant, two proposals from one base"),
    Plant("control-two-actors", "check --size=two-actors", [], "no plant, two actors (a size the model has and no check runs)"),
    Plant("control-two-asks", "check --size=two-asks --threads=4", [], "no plant, two deploys and two asks out"),
    Plant("control-bounds-lifted-restarts", "check --size=restart --set RESTARTS=2", [],
          "lift a bound: no plant, two restarts"),
    Plant("control-bounds-lifted-work", "check --size=default --set ACTORS=2 --set READS=2", [],
          "lift a bound: no plant, two actors and two reads beside the two moves"),
    Plant("a-move-takes-its-bundle-at-landing", "check --size=default",
          [(M, "Self::land(&mut next, handler.actor, handler.commit?);",
            "Self::land(&mut next, handler.actor, Commit { bundle: s.node.row.map_or(0, |row| row.1), ..handler.commit? });")],
          "reorder: a move records the position it read at its start and the bundle the row names when it lands "
          "(S-EVOLVE-10: computed under exactly one bundle, the one the pointer names at the position it records)"),
    Plant("drain-counts-only-moves", "check --size=default",
          [(M, "next.node.older = next.open.iter().map(|handler| handler.id).collect();",
            "next.node.older = next.open.iter().filter(|handler| handler.commit.is_some()).map(|handler| handler.id).collect();")],
          "rule narrowed: the drain waits for open moves and not open reads (S-CLUSTER-01 for reads, S-POLICY-04)"),
    Plant("drain-ends-once-a-write-has-landed", "check --size=default",
          [(M, "next.node.older.retain(|id| s.open.iter().any(|handler| handler.id == *id));",
            "next.node.older.retain(|id| s.open.iter().any(|handler| handler.id == *id && !handler.landed));")],
          "guard weakened: a handler leaves the drain once its write has landed, before its reply (S-CLUSTER-01's drain)"),
    Plant("a-deploys-signal-to-its-node-is-lost", "check --size=default",
          [(M, "next.node.wants_row = Some(s.control.log.len() as u8 + 1);", "// the deploy's signal to its node is lost")],
          "message dropped: the deploy handler's word to its node never reaches the board (S-EVOLVE-03: every node then adopts it)"),
    Plant("restart-loses-the-older-lifes-owner-records", "check --size=restart",
          [(M, "actor.named_by_an_older_life = actor.claimed || actor.named_by_an_older_life;",
            "actor.named_by_an_older_life = false;")],
          "message dropped: a restart forgets which actors the older life held (S-CLUSTER-01's default: answered only once each actor "
          "the old life still names has been claimed and its first snapshot stored)"),
    Plant("the-older-life-settles-at-a-claim-before-its-snapshot", "check --size=restart",
          [(M, "next.actors[actor as usize].claimed = true;",
            "next.actors[actor as usize].claimed = true;\n                next.actors[actor as usize].named_by_an_older_life = false;"),
           (M, "actor.claimed = true;", "actor.claimed = true;\n                            actor.named_by_an_older_life = false;")],
          "guard weakened: an older life's actor counts as settled once claimed, before its first snapshot is stored "
          "(S-CLUSTER-01's default, section 0's window)"),
    Plant("a-handler-starts-before-its-actors-first-snapshot", "check --size=restart",
          [(M, "if !s.actors[actor as usize].snapshot {", "if !s.actors[actor as usize].claimed {")],
          "guard weakened: a handler runs on a claimed actor before the life's first snapshot of it is stored (section 0, S-CLUSTER-02)"),
    Plant("a-restart-keeps-the-older-lifes-row", "check --size=restart",
          [(M, "life: s.node.life + 1,", "life: s.node.life + 1,\n                    row: s.node.row,\n                    adopted: s.node.adopted,")],
          "step taken out: a new life serves the row and adoption the older life left, with no read of the pointer "
          "(S-CLUSTER-02: its restart reads the pointer before serving; 'the next life's board is empty')"),
    Plant("writes-land-out-of-their-handlers-order", "check --size=default",
          [(M, "if handler.landed || earlier_waits {", "if handler.landed {")],
          "reorder: an actor's writes land in any order, not its handlers' (S-VERIFY-02: a position never goes back along an actor's log)"),
    Plant("answer-once-adopted-not-once-drained", "check --size=default",
          [(M, "s.node.passed.is_none_or(|passed| passed < position) {", "s.node.adopted.is_none_or(|adopted| adopted < position) {")],
          "guard weakened: a deploy is answered once its node has adopted it, before the drain passes (S-CLUSTER-01, S-EVOLVE-03)"),
    Plant("the-control-actor-serves-before-its-snapshot", "check --size=restart",
          [(M, "s.control.snapshot && s.control.tail.is_none()", "s.control.claimed && s.control.tail.is_none()")],
          "guard weakened: the control actor takes proposals, ends and deploys, and answers reads of the pointer, before its "
          "first snapshot is stored, so an older life's late entry can still land behind them (section 0, S-VERIFY-02)"),
    Plant("a-move-replies-before-its-write-lands", "check --size=restart",
          [(M, "if !handler.landed {", "if false && !handler.landed {")],
          "rule taken out: a move's reply leaves before its write has landed, and the handler leaves the drain with it "
          "(S-VERIFY-02 and S-CLUSTER-01's drain of moves already sent; S-LOG-02)"),
    Plant("the-node-takes-a-signal-while-an-ask-is-out", "check --size=default",
          [(M, "if self.size.asks_out == 1 && !s.node.asking.is_empty() {", "if false && self.size.asks_out == 1 && !s.node.asking.is_empty() {")],
          "guard weakened: with one ask out, the node's turn still takes a new signal (the simulator's driver, S-EVOLVE-03)"),
    Plant("the-node-takes-a-signal-while-an-ask-is-out-two-deploys", "check --size=two-deploys --threads=4",
          [(M, "if self.size.asks_out == 1 && !s.node.asking.is_empty() {", "if false && self.size.asks_out == 1 && !s.node.asking.is_empty() {")],
          "the same, at two deploys"),
    Plant("starts-wait-while-a-deploy-is-unanswered", "check --size=default",
          [(M, "Step::Start { actor, is_move } => {",
            "Step::Start { actor, is_move } => {\n                let deploys = s.control.log.iter().enumerate().filter(|(_, e)| matches!(e, Entry::Deploy { .. }));\n"
            "                if deploys.map(|(i, _)| i as u8 + 1).any(|p| !s.answered.contains(&p)) {\n                    return None;\n                }")],
          "step added: no handler starts while a deploy that landed is unanswered, a freeze "
          "(S-EVOLVE-03: 'stops no new move', 'reads and moves continue across the deploy with no gap'; S-VERIFY-02: 'no gap')"),
]

PLANTS += [
    Plant("drain-ends-at-the-reply-before-the-write-lands", "check --size=default",
          [(M, "if !handler.landed {\n                    return None;\n                }",
            "if !handler.landed {\n                    next.node.older.retain(|one| *one != id);\n                    return Some(next);\n                }")],
          "guard weakened: the drain takes a move's reply sent as its end, while its write is still on its way "
          "(S-CLUSTER-01: 'once none of its work under an older position can still land')"),
]

# Not a plant: the model with the restore's window kept across lives, so a late write of life L lands only while no later life's
# first snapshot of that actor is stored, as section 0's restore (the newest area with a snapshot) does. The model as it stands
# keeps that window in `snapshot`, which each restart clears, so at two restarts a first life's late write lands in the third
# life. This variant is the scratch copy's only change; it tells whether control-bounds-lifted-restarts is that or the protocol.
WINDOW_ACROSS_LIVES = [
    (M, "    pub named_by_an_older_life: bool,\n}",
     "    pub named_by_an_older_life: bool,\n    pub late_lives: Vec<u8>,\n    pub stored_by: Option<u8>,\n}"),
    (M, "    pub checked: u8,\n    pub claimed: bool,\n    pub snapshot: bool,\n}",
     "    pub checked: u8,\n    pub claimed: bool,\n    pub snapshot: bool,\n    pub late_life: u8,\n    pub stored_by: Option<u8>,\n}"),
    (M, "next.actors[actor as usize].named_by_an_older_life = false;",
     "next.actors[actor as usize].named_by_an_older_life = false;\n                next.actors[actor as usize].stored_by = Some(s.node.life);"),
    (M, "next.control.snapshot = true;", "next.control.snapshot = true;\n                next.control.stored_by = Some(s.node.life);"),
    (M, "next.actors[handler.actor as usize].late.push(commit);",
     "next.actors[handler.actor as usize].late.push(commit);\n                        next.actors[handler.actor as usize].late_lives.push(s.node.life);"),
    (M, "next.control.late = s.control.tail;",
     "if s.control.tail.is_some() {\n                    next.control.late = s.control.tail;\n                    next.control.late_life = s.node.life;\n                }"),
    (M, "next.actors[actor as usize].late.remove(0);",
     "next.actors[actor as usize].late.remove(0);\n                let life = next.actors[actor as usize].late_lives.remove(0);"),
    (M, 'if !held.snapshot || !self.has("a_restore_stops_at_the_first_snapshot") {',
     'if held.stored_by.is_none_or(|by| by <= life) || !self.has("a_restore_stops_at_the_first_snapshot") {'),
    (M, 'if !s.control.snapshot || !self.has("a_restore_stops_at_the_first_snapshot") {',
     'if s.control.stored_by.is_none_or(|by| by <= s.control.late_life) || !self.has("a_restore_stops_at_the_first_snapshot") {'),
]
PLANTS += [
    Plant("variant-window-across-lives-restart", "check --size=restart", WINDOW_ACROSS_LIVES,
          "not a plant: the restore's window kept across lives, at one restart"),
    Plant("variant-window-across-lives-two-restarts", "check --size=restart --set RESTARTS=2", WINDOW_ACROSS_LIVES,
          "not a plant: the same, at two restarts (the bound lifted)"),
    Plant("variant-window-across-lives-two-restarts-without-the-window", "check --size=restart --set RESTARTS=2 --without=a_restore_stops_at_the_first_snapshot",
          WINDOW_ACROSS_LIVES, "not a plant: the same with the author's restore rule out, so the variant still needs that rule"),
]
