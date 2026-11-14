"""barrier-on-host-asks: barrier-on-host's pick plus three steps, each aimed at here: (a) the node list in its own step and a
node joining mid-change, (b) a handler that runs between its start and its return, (c) a node-local task's replies
through the owner check (S-CLUSTER-01, S-POLICY-04, S-EVOLVE-03, S-CLUSTER-05)."""

M = "src/model.rs"
T4 = "check --size={} --threads=4"

# The orphan of a fenced or crashed activation: in the model its write goes on the wire at once, so "on the wire" stands
# for "still running after a fence". This split keeps it with its node, unsent, until a step of its own sends it.
ORPHAN_SPLIT = [
    (M, "pub holds: Vec<Option<Hold>>,", "pub holds: Vec<Option<Hold>>,\n    pub orphaned: Vec<Upload>,"),
    (M, """                holds: (0..self.size.actors)
                    .map(|actor| (starts_on(actor) == node).then(|| Hold::new(1, Stage::Serving)))
                    .collect(),""", """                holds: (0..self.size.actors)
                    .map(|actor| (starts_on(actor) == node).then(|| Hold::new(1, Stage::Serving)))
                    .collect(),
                orphaned: vec![],"""),
    (M, "            Self::send(next, node, actor, hold.epoch, Written::Record(record));",
     "            next.nodes[node].orphaned.push(Upload { actor: actor as u8, epoch: hold.epoch, node: node as u8, what: Written::Record(record) });"),
    (M, "    Crash { node: usize },\n}", "    Crash { node: usize },\n    OrphanSends { node: usize },\n}"),
    (M, "Step::Crash { node } => self.crash(state, node),",
     "Step::Crash { node } => self.crash(state, node),\n            Step::OrphanSends { node } => self.orphan_sends(state, node),"),
    (M, "out.push(Step::Crash { node });", "out.push(Step::Crash { node });\n            out.push(Step::OrphanSends { node });"),
    (M, "    fn apply(&self, state: &State, step: Step) -> Option<State> {", """    /// The orphaned handler returns and its write goes on its way.
    fn orphan_sends(&self, state: &State, node: usize) -> Option<State> {
        if state.nodes[node].orphaned.is_empty() {
            return None;
        }
        let mut next = state.clone();
        let upload = next.nodes[node].orphaned.remove(0);
        next.wire.push(upload);
        next.wire.sort();
        Some(next)
    }

    fn apply(&self, state: &State, step: Step) -> Option<State> {"""),
]
ACK_READS_ORPHANS = [
    (M, "        let on_the_wire = state.wire.iter().any(|upload| {",
     "        let orphan_running = this.orphaned.iter().any(|upload| matches!(upload.what, Written::Record(record) if record.rules < this.adopted));\n"
     "        let on_the_wire = orphan_running || state.wire.iter().any(|upload| {"),
]

PLANTS = [
    # Controls, at each size a plant uses, and bounds lifted.
    Plant("control-race", "check --size=race", [], "no plant: 2 lives, c and b, a change, a move, a read, a task reply, a steal, a hand-off, no crash"),
    Plant("control-one", "check --size=one", [], "no plant: the single-node form, one life and its restart, which no run of the author's used"),
    Plant("control-base", T4.format("base"), [], "no plant: base, with a crash"),
    Plant("control-race-join-nomove-notask", "check --size=race-join-nomove-notask", [], "no plant: a node may join"),
    Plant("control-race-slow-nomove", "check --size=race-slow-nomove", [], "no plant: the reply in its own step"),
    Plant("control-default", T4.format("default"), [], "no plant: the size the checks run"),
    Plant("control-two-joins", T4.format("race-join-join-nomove-notask"), [], "lift a bound: two lives may join"),
    Plant("control-join-two-changes", T4.format("race-join-two-nomove-notask"), [], "lift a bound: a join and two changes"),
    Plant("control-two-changes-a-move", T4.format("race-two-nohandoff-notask-noread"), [], "lift a bound: two changes and a move, no hand-off"),
    Plant("control-orphan-split", "check --size=race", ORPHAN_SPLIT + ACK_READS_ORPHANS,
          "not a plant: a fenced handler's write kept with its node until it sends, and the ack waits for it, as runtime ask 2 says"),

    # (a) The list and a join.
    Plant("the-list-is-kept-across-changes", T4.format("race-join-two-nomove-notask"), [(M, "            hold.listed = None;\n", "")],
          "rule out: the holder keeps the list it read for one change and answers the next by it (S-CLUSTER-01, step 5: listed after that change's swap)"),
    Plant("the-answer-waits-only-for-listed-lives-still-up", T4.format("base"),
          [(M, ".all(|(index, node)| mask & (1 << index) == 0 || node.acked >= change)",
            ".all(|(index, node)| mask & (1 << index) == 0 || !node.up || node.acked >= change)")],
          "guard weakened: the list keeps a crashed life, but the answer stops waiting for it (C-11's variant, at the answer, not the list)"),
    Plant("a-restart-overwrites-the-older-lifes-record", "check --size=one",
          [(M, """        let mut next = state.clone();
        let this = &mut next.nodes[node];
        this.started = true;""", """        let mut next = state.clone();
        for other in next.nodes.iter_mut() {
            if other.started && !other.up {
                other.recorded = false;
            }
        }
        let this = &mut next.nodes[node];
        this.started = true;""")],
          "message dropped: a restart overwrites its node's record, hiding the older life (DESIGN runtime ask 3, 'A restart today overwrites its record')"),
    Plant("an-adopt-never-reaches-a-joiner", "check --size=race-join-nomove-notask",
          [(M, "        if !state.nodes[node].up || state.nodes[node].adopted >= readable {",
            "        if !state.nodes[node].up || node >= self.size.nodes - self.size.spares || state.nodes[node].adopted >= readable {")],
          "message dropped: the holder's adopt never reaches a life that joined (S-CLUSTER-01, step 3: sends again until that node has acked)"),

    # (b) A handler that runs between its start and its return.
    Plant("the-ack-skips-a-running-read", "check --size=race",
          [(M, "let running = holds().any(|hold| hold.running.is_some_and(|r| old(r.rules)));",
            "let running = holds().any(|hold| hold.running.is_some_and(|r| old(r.rules) && r.doing != Doing::Read));")],
          "guard weakened: the drain waits for a running move or change, not a running read (S-CLUSTER-01, S-POLICY-04's reads)"),
    Plant("drain-reads-only-one-change-back", T4.format("race-two-nohandoff-notask-noread"),
          [(M, "let old = |rules: u8| rules < change;", "let old = |rules: u8| rules < change && rules + 1 >= change;")],
          "guard weakened: the drain counts only work whose rules are within one id of the change; ids count every record, so it acts at one change already (sections/barrier-on-host-asks.md, BA-2)"),
    Plant("a-fenced-handler-stops-being-tracked-before-it-sends", "check --size=race", ORPHAN_SPLIT,
          "step split: a handler still running when its activation is fenced sends later, and the ack doesn't wait for it (runtime ask 2, 'A handler still running after a fence counts as not ended')"),

    # (c) A node-local task's replies.
    Plant("the-ack-skips-a-waiting-task-reply", "check --size=race",
          [(M, "                || hold.task.is_some_and(|r| old(r.rules))\n", "")],
          "guard weakened: the drain waits for a handler's reply and a write, not a task's reply (S-CLUSTER-01 step 4, 'a task's included')"),
    Plant("a-task-decided-before-the-claims-pointer-read", "check --size=race",
          [(M, """        let hold =
            Self::serving(state, node, actor).filter(|hold| hold.task.is_none() && hold.passed_task.is_none())?;""",
            """        let hold =
            Self::hold(state, node, actor).filter(|hold| hold.task.is_none() && hold.passed_task.is_none())?;""")],
          "reorder: a task reply is decided on a claimed actor before the claim reads the pointer (G-ADOPT for tasks, S-EVOLVE-03)"),
    Plant("a-batch-with-no-write-skips-the-owner-check", "check --size=race",
          [(M, "if !names_this_holder && self.has(A_REPLY_CHECKS_THE_OWNER) {",
            "if !names_this_holder && written.is_some() && self.has(A_REPLY_CHECKS_THE_OWNER) {")],
          "guard weakened: a check batch of reads and task replies, with no write, skips the owner read, a lease-based shortcut (DESIGN: 'None skips it on the strength of a lease')"),
    Plant("a-task-reply-joins-a-passed-check", "check --size=race-slow-nomove",
          [(M, "let joins = self.joins_a_passed_check(hold);", "let joins = hold.passed_open();")],
          "guard weakened: G-FREEZE for a task's reply only: a page ready after a check passed joins it (section 0)"),
    Plant("a-fence-flushes-a-waiting-task-reply", "check --size=race",
          [(M, """        if let Some(hold) = next.nodes[node].holds[actor].take() {
            Self::orphan(next, node, actor, &hold);""", """        if let Some(hold) = next.nodes[node].holds[actor].take() {
            next.stale_read_answered |= hold.task.is_some_and(|task| task.stale);
            next.old_rules_reply_passed |= hold.task.is_some_and(|task| task.rules < next.answered);
            Self::orphan(next, node, actor, &hold);""")],
          "message not dropped: a stream page waiting for its check leaves anyway when its activation is fenced, after the actor moved"),
]
