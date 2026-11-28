//! A deploy on one node: the control actor commits it, the node reads the pointer by an ordinary request, and once that
//! reply has passed its check the row its handlers read moves. Handlers already running may have decided under the older
//! position, so the answer waits for them and for what an older life of the process may still land. Moves carry on all the
//! while. `Pointers` in `temper_host::pointers`, on `work/deploy-board`, is what this follows, step for step.
//!
//! What is written to the bucket lands later or never. A process that dies leaves what it wrote on the wire, and that lands
//! in a restore only while no later life's first snapshot of that actor is stored (section 0's window: a restore starts from
//! the newest area that holds a snapshot). Each late write carries the life that wrote it, and each actor the newest life
//! whose first snapshot of it is stored, so the window holds across any number of lives (plant-round-2's B-1).
//!
//! This is `board` with plant-round-2's findings B-1 and B-2 in, as C-11's default puts anything new beside the old.

use small::{Rule, Small};
use stateright::{Model, Property};

/// A bundle by number. Bundle 0 is what the app serves before anything is deployed.
pub type Bundle = u8;
/// A position of the control log, numbered from 1, with 0 for before anything.
pub type Position = u8;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Entry {
    Propose { proposal: u8, bundle: Bundle, parent: Bundle, life: u8 },
    End { proposal: u8, admitted: bool, life: u8 },
    Deploy { bundle: Bundle, parent: Bundle },
}

/// A move's commit: the position it recorded and the bundle it ran under.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct Commit {
    pub position: Position,
    pub bundle: Bundle,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq, Default)]
pub struct Control {
    /// The entries that landed, in order. A restore holds all of them, so a position's meaning never changes.
    pub log: Vec<Entry>,
    /// A handler's write on its way to the bucket.
    pub tail: Option<Entry>,
    /// Older lives' writes still on the wire, each with the life that wrote it. A restart with nothing on its way keeps them.
    pub late: Vec<(Entry, u8)>,
    /// How many of `log` have passed a reply check.
    pub checked: u8,
    pub claimed: bool,
    /// This life's first snapshot of the control actor is stored.
    pub snapshot: bool,
    /// The newest life whose first snapshot of the control actor is stored.
    pub stored_by: Option<u8>,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq, Default)]
pub struct Actor {
    pub log: Vec<Commit>,
    /// Older lives' writes still on the wire, each with the life that wrote it, in the order they were written.
    pub late: Vec<(Commit, u8)>,
    pub claimed: bool,
    /// This life's first snapshot of this actor is stored.
    pub snapshot: bool,
    /// The newest life whose first snapshot of this actor is stored: a restore starts from that life's area (section 0).
    pub stored_by: Option<u8>,
    /// An older life's owner record still names this actor.
    pub named_by_an_older_life: bool,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct Handler {
    pub id: u8,
    pub actor: u8,
    /// A move's commit, or none for a read.
    pub commit: Option<Commit>,
    pub landed: bool,
    pub under: Position,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct Asking {
    pub read: (Position, Bundle),
    /// Something was heard to be wanted after this read ran, so its reply can say nothing of that.
    pub from_before_a_hearing: bool,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq, Default)]
pub struct Node {
    pub life: u8,
    /// The row handlers read.
    pub row: Option<(Position, Bundle)>,
    pub wants: Option<Position>,
    /// The row a control handler left, which the node's turn takes.
    pub wants_row: Option<Position>,
    pub heard_while_asking: bool,
    /// Each read of the pointer that has run and whose reply has not been heard.
    pub asking: Vec<Asking>,
    pub adopted: Option<Position>,
    /// A swap that has read what is open and not moved the row yet.
    pub moving: Option<(Position, Bundle)>,
    /// What was open when the row moved.
    pub older: Vec<u8>,
    pub older_life_settled: bool,
    pub counts_asked: bool,
    /// What the barrier row says.
    pub passed: Option<Position>,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct State {
    pub control: Control,
    pub actors: Vec<Actor>,
    pub node: Node,
    pub open: Vec<Handler>,
    pub next_handler: u8,
    pub answered: Vec<Position>,
    pub moves: u8,
    pub reads: u8,
    pub restarts: u8,
    /// Ghost: a commit landed under a position older than a deploy already answered.
    pub landed_old_after_an_answer: bool,
    /// Ghost: a read's reply left under a position older than a deploy already answered.
    pub read_old_after_an_answer: bool,
    /// Ghost: a handler decided under a position whose control entry had not passed a reply check.
    pub decided_under_unchecked: bool,
    /// Ghost: the node was told of a conflict, since the pointer no longer named the parent.
    pub told_conflict: bool,
    /// Ghost: a proposal ended unknown, its holder gone.
    pub ended_unknown: bool,
    /// Ghost: a move's reply left before its write had landed.
    pub replied_before_its_write: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Propose(u8),
    EndAdmission(u8, bool),
    Deploy(u8),
    ControlLands,
    ControlChecks,
    ControlLateLands,
    ClaimControl,
    ControlSnapshot,
    TakeSignals,
    AskPointer,
    HearPointer(u8),
    MoveTheRow,
    Claim(u8),
    Snapshot(u8),
    Start { actor: u8, is_move: bool },
    Lands(u8),
    Reply(u8),
    LateLands(u8),
    GiveTheAnswer,
    AskAnswer(Position),
    OlderLifeSettles,
    Answer(Position),
    Restart,
}

#[derive(Clone, Debug)]
pub struct Size {
    pub name: String,
    /// Each proposal's bundle's parent, in order.
    pub proposals: Vec<Bundle>,
    pub actors: u8,
    pub moves: u8,
    pub reads: u8,
    pub restarts: u8,
    /// How many reads of the pointer may be out at once. `temper-serve` waits for each, so one. The simulator's driver asks
    /// again while a late one is out, so two.
    pub asks_out: u8,
}

#[derive(Clone, Debug)]
pub struct Board {
    pub size: Size,
    pub without: Option<&'static str>,
}

pub const RULES: &[Rule] = &[
    Rule {
        name: "only_an_admitted_bundle_deploys",
        entry: "S-VERIFY-02, S-EVOLVE-03",
        says: "a deploy names a proposal whose admission ended by admitting it",
        breaks: &["the_pointer_moves_only_to_an_admitted_bundle"],
        size: "default",
    },
    Rule {
        name: "a_deploy_commits_only_from_its_parent",
        entry: "S-EVOLVE-03",
        says: "a deploy commits only while the pointer still names what its bundle was admitted against",
        breaks: &["the_pointer_moves_only_from_its_parent"],
        size: "two-from-one-base",
    },
    Rule {
        name: "a_start_with_no_end_ends_unknown",
        entry: "S-VERIFY-01, S-WORK-07",
        says: "an admission's end from before a restart is refused, and the proposal never deploys",
        breaks: &["an_admission_ends_under_the_holder_that_began_it"],
        size: "restart",
    },
    Rule {
        name: "the_row_moves_only_after_the_reply_check",
        entry: "S-CLUSTER-01, S-VERIFY-02",
        says: "a node adopts only what a read's reply showed, and that reply passed its check",
        breaks: &["no_handler_decides_under_what_could_drop_out"],
        size: "default",
    },
    Rule {
        name: "a_start_waits_for_the_nodes_first_read",
        entry: "S-CLUSTER-02, S-EVOLVE-03",
        says: "no handler runs before this life of the node has read the pointer",
        breaks: &["a_position_never_goes_back_along_an_actors_log"],
        size: "restart",
    },
    Rule {
        name: "a_later_reply_never_moves_the_row_back",
        entry: "S-VERIFY-02",
        says: "a reply older than what is adopted changes nothing",
        breaks: &["a_position_never_goes_back_along_an_actors_log", "a_read_after_the_answer_is_under_the_new_rules"],
        size: "two-asks",
    },
    Rule {
        name: "open_work_is_read_after_the_row_moves",
        entry: "S-CLUSTER-01, its default line",
        says: "what the drain waits for is read once the row has moved, so a handler that read the old row is in it",
        breaks: &["no_move_lands_under_old_rules_after_the_answer"],
        size: "default",
    },
    Rule {
        name: "the_answer_waits_for_the_drain",
        entry: "S-CLUSTER-01, S-EVOLVE-03",
        says: "a deploy is answered once what was open when the row moved has ended",
        breaks: &["no_move_lands_under_old_rules_after_the_answer"],
        size: "default",
    },
    Rule {
        name: "the_answer_waits_for_the_older_life",
        entry: "S-CLUSTER-01, its default line",
        says: "a deploy is answered once each actor an older life names has its first snapshot stored",
        breaks: &["no_move_lands_under_old_rules_after_the_answer"],
        size: "restart",
    },
    Rule {
        name: "an_answer_reads_the_barrier_row",
        entry: "S-CLUSTER-01",
        says: "a deploy is answered only once this node's barrier has passed it",
        breaks: &["no_move_lands_under_old_rules_after_the_answer"],
        size: "default",
    },
    Rule {
        name: "a_position_heard_while_asking_stays_wanted",
        entry: "S-EVOLVE-03",
        says: "a reply may be from before what was heard while it was out, so that stays wanted",
        breaks: &["the_row_catches_up_with_no_one_asking"],
        size: "two-asks",
    },
    Rule {
        name: "each_ask_remembers_what_it_is_from_before",
        entry: "S-EVOLVE-03",
        says: "with two asks out, the second reply from before a hearing clears nothing either",
        breaks: &["the_row_catches_up_with_no_one_asking"],
        size: "two-asks",
    },
    Rule {
        name: "a_restore_stops_at_the_first_snapshot",
        entry: "section 0",
        says: "what an older life wrote is in no restore once a later life's first snapshot of that actor is stored",
        breaks: &["no_move_lands_under_old_rules_after_the_answer"],
        size: "restart",
    },
    Rule {
        name: "a_reply_waits_for_its_write",
        entry: "S-LOG-02, S-VERIFY-02",
        says: "a move's reply leaves only once its write has landed",
        breaks: &["no_move_replies_before_its_write_has_landed"],
        size: "default",
    },
];

impl Board {
    pub fn has(&self, rule: &str) -> bool {
        self.without != Some(rule)
    }

    /// What the pointer names at the end of what the control log holds, tail included, and the position that named it.
    pub fn head(log: &[Entry], tail: Option<Entry>) -> (Position, Bundle) {
        let mut head = (0, 0);
        for (i, entry) in log.iter().chain(tail.iter()).enumerate() {
            if let Entry::Deploy { bundle, .. } = entry {
                head = (i as u8 + 1, *bundle);
            }
        }
        head
    }

    fn control_serves(s: &State) -> bool {
        s.control.snapshot && s.control.tail.is_none()
    }

    fn proposal(s: &State, proposal: u8) -> Option<(Bundle, Bundle, u8)> {
        s.control.log.iter().chain(s.control.tail.iter()).find_map(|entry| match entry {
            Entry::Propose { proposal: p, bundle, parent, life } if *p == proposal => Some((*bundle, *parent, *life)),
            _ => None,
        })
    }

    fn end_of(s: &State, proposal: u8) -> Option<bool> {
        s.control.log.iter().chain(s.control.tail.iter()).find_map(|entry| match entry {
            Entry::End { proposal: p, admitted, .. } if *p == proposal => Some(*admitted),
            _ => None,
        })
    }

    /// Lands a commit in an actor's log, noting if it is under rules an answered deploy replaced.
    fn land(s: &mut State, actor: u8, commit: Commit) {
        if s.answered.iter().any(|deploy| commit.position < *deploy) {
            s.landed_old_after_an_answer = true;
        }
        s.actors[actor as usize].log.push(commit);
    }

    pub fn deployed_positions(s: &State) -> Vec<Position> {
        s.control
            .log
            .iter()
            .enumerate()
            .filter(|(i, entry)| matches!(entry, Entry::Deploy { .. }) && (*i as u8) < s.control.checked)
            .map(|(i, _)| i as u8 + 1)
            .collect()
    }

    pub fn at_rest(&self, s: &State) -> bool {
        let mut steps = vec![];
        self.actions(s, &mut steps);
        steps.into_iter().all(|step| self.next_state(s, step).is_none_or(|t| t == *s))
    }

    /// Whether nothing is left to do but ask for an answer, take a fault, or start more work: what a node does on its own has run.
    pub fn nothing_left_on_its_own(&self, s: &State) -> bool {
        let mut steps = vec![];
        self.actions(s, &mut steps);
        steps
            .into_iter()
            .filter(|step| {
                matches!(
                    step,
                    Step::ControlLands | Step::ControlChecks | Step::ControlLateLands | Step::ClaimControl | Step::ControlSnapshot
                        | Step::TakeSignals | Step::AskPointer | Step::HearPointer(_) | Step::MoveTheRow | Step::Lands(_) | Step::Reply(_)
                        | Step::LateLands(_) | Step::GiveTheAnswer
                )
            })
            .all(|step| self.next_state(s, step).is_none_or(|t| t == *s))
    }

    /// A deploy has landed and has not been answered.
    pub fn a_deploy_waits(s: &State) -> bool {
        s.control.log.iter().enumerate().any(|(i, entry)| matches!(entry, Entry::Deploy { .. }) && !s.answered.contains(&(i as u8 + 1)))
    }

    /// Whether a handler, a move or a read with its budget left, starts on this actor in the next step.
    pub fn a_handler_can_start(&self, s: &State, actor: u8) -> bool {
        [true, false].into_iter().any(|is_move| {
            self.next_state(s, Step::Start { actor, is_move }).is_some_and(|next| next.open.len() > s.open.len())
        })
    }

    fn step_to_adopted(&self, next: &mut State, position: Position, bundle: Bundle) {
        let swapped = next.node.adopted.is_some();
        next.node.adopted = Some(position);
        if self.has("open_work_is_read_after_the_row_moves") {
            next.node.row = Some((position, bundle));
        } else {
            next.node.moving = Some((position, bundle));
        }
        if swapped {
            next.node.older = next.open.iter().map(|handler| handler.id).collect();
        }
    }
}

impl Model for Board {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State {
            control: Control::default(),
            actors: vec![Actor::default(); self.size.actors as usize],
            node: Node { older_life_settled: true, ..Node::default() },
            open: vec![],
            next_handler: 0,
            answered: vec![],
            moves: 0,
            reads: 0,
            restarts: 0,
            landed_old_after_an_answer: false,
            read_old_after_an_answer: false,
            decided_under_unchecked: false,
            told_conflict: false,
            ended_unknown: false,
            replied_before_its_write: false,
        }]
    }

    fn actions(&self, s: &State, steps: &mut Vec<Step>) {
        for proposal in 0..self.size.proposals.len() as u8 {
            steps.push(Step::Propose(proposal));
            steps.push(Step::EndAdmission(proposal, true));
            steps.push(Step::EndAdmission(proposal, false));
            steps.push(Step::Deploy(proposal));
        }
        steps.extend([Step::ControlLands, Step::ControlChecks, Step::ControlLateLands, Step::ClaimControl, Step::ControlSnapshot]);
        steps.extend([Step::TakeSignals, Step::AskPointer, Step::MoveTheRow, Step::GiveTheAnswer, Step::OlderLifeSettles, Step::Restart]);
        for i in 0..s.node.asking.len() {
            steps.push(Step::HearPointer(i as u8));
        }
        for actor in 0..self.size.actors {
            steps.extend([Step::Claim(actor), Step::Snapshot(actor), Step::LateLands(actor)]);
            steps.push(Step::Start { actor, is_move: true });
            steps.push(Step::Start { actor, is_move: false });
        }
        for handler in &s.open {
            steps.push(Step::Lands(handler.id));
            steps.push(Step::Reply(handler.id));
        }
        for position in Self::deployed_positions(s) {
            steps.push(Step::AskAnswer(position));
            steps.push(Step::Answer(position));
        }
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut next = s.clone();
        match step {
            Step::Propose(proposal) => {
                if !Self::control_serves(s) || Self::proposal(s, proposal).is_some() {
                    return None;
                }
                let parent = self.size.proposals[proposal as usize];
                next.control.tail = Some(Entry::Propose { proposal, bundle: proposal + 1, parent, life: s.node.life });
            }
            Step::EndAdmission(proposal, admitted) => {
                let (_, _, life) = Self::proposal(s, proposal)?;
                if !Self::control_serves(s) || Self::end_of(s, proposal).is_some() {
                    return None;
                }
                // A start with no end, whose holder is gone, has already ended unknown: this end is refused.
                if life != s.node.life && self.has("a_start_with_no_end_ends_unknown") {
                    if s.ended_unknown {
                        return None;
                    }
                    next.ended_unknown = true;
                    return Some(next);
                }
                next.control.tail = Some(Entry::End { proposal, admitted, life: s.node.life });
            }
            Step::Deploy(proposal) => {
                let (bundle, parent, _) = Self::proposal(s, proposal)?;
                if !Self::control_serves(s) {
                    return None;
                }
                if Self::end_of(s, proposal) != Some(true) && self.has("only_an_admitted_bundle_deploys") {
                    return None;
                }
                if s.control.log.iter().any(|entry| matches!(entry, Entry::Deploy { bundle: b, .. } if *b == bundle)) {
                    return None;
                }
                let (_, head) = Self::head(&s.control.log, s.control.tail);
                if head != parent && self.has("a_deploy_commits_only_from_its_parent") {
                    if s.told_conflict {
                        return None;
                    }
                    next.told_conflict = true;
                    return Some(next);
                }
                next.control.tail = Some(Entry::Deploy { bundle, parent });
                // Told in the handler, outside its transaction, so it stays if the write never commits.
                next.node.wants_row = Some(s.control.log.len() as u8 + 1);
            }
            Step::ControlLands => {
                let entry = s.control.tail?;
                next.control.tail = None;
                next.control.log.push(entry);
            }
            Step::ControlChecks => {
                if !s.control.snapshot || s.control.checked as usize >= s.control.log.len() {
                    return None;
                }
                next.control.checked += 1;
            }
            Step::ControlLateLands => {
                let (entry, life) = *s.control.late.first()?;
                next.control.late.remove(0);
                if s.control.stored_by.is_none_or(|by| by <= life) || !self.has("a_restore_stops_at_the_first_snapshot") {
                    next.control.log.push(entry);
                }
            }
            Step::ClaimControl => {
                if s.control.claimed {
                    return None;
                }
                next.control.claimed = true;
            }
            Step::ControlSnapshot => {
                if !s.control.claimed || s.control.snapshot {
                    return None;
                }
                next.control.snapshot = true;
                next.control.stored_by = Some(s.node.life);
            }
            Step::TakeSignals => {
                let position = s.node.wants_row?;
                // A driver that waits for each ask takes no turn while one is out.
                if self.size.asks_out == 1 && !s.node.asking.is_empty() {
                    return None;
                }
                next.node.wants_row = None;
                next.node.wants = s.node.wants.max(Some(position));
                next.node.heard_while_asking = !s.node.asking.is_empty();
                for asking in &mut next.node.asking {
                    asking.from_before_a_hearing = true;
                }
            }
            // A read of the pointer: it runs now, on what the control actor holds, tail included, and its reply waits for that.
            Step::AskPointer => {
                let behind = s.node.wants > s.node.adopted || (s.node.wants.is_some() && s.node.adopted.is_none());
                if !behind || !Self::control_serves(s) || s.node.asking.len() >= self.size.asks_out as usize {
                    return None;
                }
                let read = Self::head(&s.control.log, s.control.tail);
                next.node.asking.push(Asking { read, from_before_a_hearing: false });
            }
            Step::HearPointer(i) => {
                let asking = s.node.asking[i as usize];
                let (position, bundle) = asking.read;
                // The reply leaves only once everything it read is durable and its check passes.
                let checked = position <= s.control.checked;
                if !checked && self.has("the_row_moves_only_after_the_reply_check") {
                    return None;
                }
                next.node.asking.remove(i as usize);
                let forward = s.node.adopted.is_none_or(|adopted| adopted < position);
                if forward || !self.has("a_later_reply_never_moves_the_row_back") {
                    self.step_to_adopted(&mut next, position, bundle);
                }
                // A position still ahead of a read begun after it was heard was never committed, so nothing is owed.
                let from_before = if !self.has("a_position_heard_while_asking_stays_wanted") {
                    false
                } else if self.has("each_ask_remembers_what_it_is_from_before") {
                    asking.from_before_a_hearing
                } else {
                    s.node.heard_while_asking
                };
                if !from_before && next.node.wants > next.node.adopted {
                    next.node.wants = None;
                }
                next.node.heard_while_asking = false;
            }
            Step::MoveTheRow => {
                let moving = s.node.moving?;
                next.node.moving = None;
                next.node.row = Some(moving);
            }
            Step::Claim(actor) => {
                if s.actors[actor as usize].claimed {
                    return None;
                }
                next.actors[actor as usize].claimed = true;
            }
            Step::Snapshot(actor) => {
                let held = &s.actors[actor as usize];
                if !held.claimed || held.snapshot {
                    return None;
                }
                next.actors[actor as usize].snapshot = true;
                next.actors[actor as usize].stored_by = Some(s.node.life);
                next.actors[actor as usize].named_by_an_older_life = false;
            }
            Step::Start { actor, is_move } => {
                if !s.actors[actor as usize].snapshot {
                    return None;
                }
                let row = match s.node.row {
                    Some(row) => row,
                    None if self.has("a_start_waits_for_the_nodes_first_read") => {
                        // Its hook waits, and has told the node so, beside whatever that row held: a row keyed by its
                        // position (`told_key`), which a turn reads with any higher one and takes the highest.
                        if s.node.wants.is_some() || s.node.wants_row.is_some() {
                            return None;
                        }
                        next.node.wants_row = Some(0);
                        return Some(next);
                    }
                    None => (0, 0),
                };
                if is_move {
                    if s.moves >= self.size.moves {
                        return None;
                    }
                    next.moves += 1;
                } else {
                    if s.reads >= self.size.reads {
                        return None;
                    }
                    next.reads += 1;
                }
                next.decided_under_unchecked |= row.0 > s.control.checked;
                let commit = is_move.then_some(Commit { position: row.0, bundle: row.1 });
                next.open.push(Handler { id: s.next_handler, actor, commit, landed: !is_move, under: row.0 });
                next.next_handler += 1;
            }
            Step::Lands(id) => {
                let i = s.open.iter().position(|handler| handler.id == id)?;
                let handler = s.open[i];
                // A log is in its handlers' order: an earlier write of the actor lands first.
                let earlier_waits = s.open[..i].iter().any(|one| one.actor == handler.actor && !one.landed);
                if handler.landed || earlier_waits {
                    return None;
                }
                next.open[i].landed = true;
                Self::land(&mut next, handler.actor, handler.commit?);
            }
            Step::Reply(id) => {
                let i = s.open.iter().position(|handler| handler.id == id)?;
                let handler = s.open[i];
                next.replied_before_its_write |= !handler.landed;
                if !handler.landed && self.has("a_reply_waits_for_its_write") {
                    return None;
                }
                if s.answered.iter().any(|deploy| handler.under < *deploy) {
                    next.read_old_after_an_answer = true;
                }
                next.open.remove(i);
            }
            Step::LateLands(actor) => {
                let held = &s.actors[actor as usize];
                let (commit, life) = *held.late.first()?;
                next.actors[actor as usize].late.remove(0);
                if held.stored_by.is_none_or(|by| by <= life) || !self.has("a_restore_stops_at_the_first_snapshot") {
                    Self::land(&mut next, actor, commit);
                }
            }
            Step::GiveTheAnswer => {
                next.node.older.retain(|id| s.open.iter().any(|handler| handler.id == *id));
                let adopted = s.node.adopted?;
                let drained = next.node.older.is_empty() || !self.has("the_answer_waits_for_the_drain");
                let settled = s.node.older_life_settled || !self.has("the_answer_waits_for_the_older_life");
                if drained && settled && s.node.moving.is_none() && s.node.passed.is_none_or(|passed| passed < adopted) {
                    next.node.passed = Some(adopted);
                }
                if next == *s {
                    return None;
                }
            }
            Step::AskAnswer(position) => {
                if s.node.counts_asked && s.node.wants.is_some_and(|wants| wants >= position) {
                    return None;
                }
                if s.answered.contains(&position) || !s.control.snapshot || s.node.passed.is_some_and(|passed| passed >= position) {
                    return None;
                }
                next.node.counts_asked = true;
                // Any request of the control actor tells its node what it has to catch up with, which is the head.
                let (head, _) = Self::head(&s.control.log, s.control.tail);
                if s.node.adopted.is_none_or(|adopted| adopted < head) {
                    next.node.wants_row = Some(head);
                }
                if next == *s {
                    return None;
                }
            }
            // Each actor an older life names is claimed by asking, and the answer waits until its first snapshot is stored.
            Step::OlderLifeSettles => {
                if !s.node.counts_asked || s.node.older_life_settled {
                    return None;
                }
                if s.actors.iter().any(|actor| actor.named_by_an_older_life) {
                    for actor in &mut next.actors {
                        if actor.named_by_an_older_life {
                            actor.claimed = true;
                        }
                    }
                    if next == *s {
                        return None;
                    }
                    return Some(next);
                }
                next.node.older_life_settled = true;
            }
            Step::Answer(position) => {
                if s.answered.contains(&position) || !s.control.snapshot {
                    return None;
                }
                if self.has("an_answer_reads_the_barrier_row") && s.node.passed.is_none_or(|passed| passed < position) {
                    return None;
                }
                next.answered.push(position);
                next.answered.sort();
            }
            // The process dies, with all it holds. What it wrote stays on the wire, with what older lives wrote, and whatever it
            // held names it still.
            Step::Restart => {
                if s.restarts >= self.size.restarts {
                    return None;
                }
                next.restarts += 1;
                for handler in &s.open {
                    if let (Some(commit), false) = (handler.commit, handler.landed) {
                        next.actors[handler.actor as usize].late.push((commit, s.node.life));
                    }
                }
                next.open.clear();
                for actor in &mut next.actors {
                    // Only an actor with a stored snapshot ran a handler (`STARTS_ON_ITS_FIRST_SNAPSHOT`), and only its files
                    // are listed (`facts::newest_under`).
                    actor.named_by_an_older_life = (actor.claimed || actor.named_by_an_older_life) && actor.stored_by.is_some();
                    actor.claimed = false;
                    actor.snapshot = false;
                }
                if let Some(entry) = s.control.tail {
                    next.control.late.push((entry, s.node.life));
                }
                next.control.tail = None;
                next.control.claimed = false;
                next.control.snapshot = false;
                next.node = Node {
                    life: s.node.life + 1,
                    older_life_settled: !next.actors.iter().any(|actor| actor.named_by_an_older_life),
                    ..Node::default()
                };
            }
        }
        Some(next)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        crate::props::all()
    }
}

impl Small for Board {
    fn title() -> &'static str {
        "board-held-model"
    }

    fn rules() -> &'static [Rule] {
        RULES
    }

    fn at(size: &str, sets: &[(String, u32)], without: Option<&'static str>) -> Option<Self> {
        let base = Size { name: size.into(), proposals: vec![0], actors: 1, moves: 2, reads: 1, restarts: 0, asks_out: 1 };
        let mut chosen = match size {
            "default" => base,
            "two-from-one-base" => Size { proposals: vec![0, 0], moves: 0, reads: 0, ..base },
            "two-deploys" => Size { proposals: vec![0, 1], moves: 2, reads: 0, ..base },
            "restart" => Size { restarts: 1, moves: 2, reads: 0, ..base },
            "two-actors" => Size { actors: 2, moves: 2, reads: 0, ..base },
            "two-asks" => Size { proposals: vec![0, 1], moves: 2, reads: 0, asks_out: 2, ..base },
            _ => return None,
        };
        for (name, number) in sets {
            let number = u8::try_from(*number).ok()?;
            match name.as_str() {
                "ACTORS" => chosen.actors = number,
                "MOVES" => chosen.moves = number,
                "READS" => chosen.reads = number,
                "RESTARTS" => chosen.restarts = number,
                "ASKS_OUT" => chosen.asks_out = number,
                _ => return None,
            }
            chosen.name = format!("{} + {name}={number}", chosen.name);
        }
        Some(Self { size: chosen, without })
    }

    fn describe(&self) -> String {
        let c = &self.size;
        format!(
            "one node, size {} (PROPOSALS {:?}, ACTORS {}, MOVES {}, READS {}, RESTARTS {}, ASKS_OUT {}){}",
            c.name,
            c.proposals,
            c.actors,
            c.moves,
            c.reads,
            c.restarts,
            c.asks_out,
            self.without.map_or(String::new(), |rule| format!(", without {rule}")),
        )
    }
}
