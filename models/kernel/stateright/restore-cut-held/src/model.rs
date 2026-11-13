//! Three actors of one app, whose commits rest on each other: a receiver's on a message its sender's log sent, a holder's on a claim a
//! registry actor granted, each on a position of the control actor's log. Copies go to a second place at a stated interval, one actor at
//! a time, so they aren't one moment. At any state the store can be lost, and a restore builds a new app from the copies. `restore` here
//! is what's under test, and `props.rs` asks of each state what a restore then would hold.
//!
//! restore-cut-held is `restore-cut` with what the second plant round (`../plant-round-2/RESULTS-2.md`, RX-1) found: what a copy
//! holds was measured only against the copy's own record of itself. Here `observe` keeps, for each actor, how long its log was
//! when its copy was last taken, from what each step changed in the copies, whatever branch it took.

use small::{Rule, Small};
use stateright::{Model, Property};

/// What one commit rests on: this position of this other actor's log, if anything.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct Rests {
    pub on_actor: u8,
    pub at_position: u8,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct Commit {
    pub rests: Option<Rests>,
    /// When it committed, so a loss can be measured against the copy.
    pub at: u8,
}

/// What a copy of an actor holds: how far its snapshot reached, and how far its log reached past that.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Default)]
pub struct Copy {
    pub snapshot_to: u8,
    pub log_to: u8,
    pub taken_at: u8,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct State {
    pub logs: Vec<Vec<Commit>>,
    pub copies: Vec<Copy>,
    pub now: u8,
    /// Ghost, set by `observe`: how long each actor's log was when its copy was last taken (RX-1).
    pub log_at_copy: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Commit { actor: u8, rests: Option<Rests> },
    TakeCopy(u8),
    Tick,
}

#[derive(Clone, Debug)]
pub struct Size {
    pub name: String,
    pub actors: u8,
    pub commits: u8,
    pub interval: u8,
    pub max_time: u8,
}

#[derive(Clone, Debug)]
pub struct RestoreCut {
    pub size: Size,
    pub without: Option<&'static str>,
}

pub const RULES: &[Rule] = &[
    Rule {
        name: "the_copy_holds_the_log_past_its_snapshot",
        entry: "S-LOG-12",
        says: "a copy holds an actor's log after its snapshot, so a restore reaches every move the copy reached",
        breaks: &["a_restore_keeps_all_that_the_move_back_allows"],
        size: "default",
    },
    Rule {
        name: "a_restore_moves_each_actor_back_as_far_as_it_must",
        entry: "S-LOG-12",
        says: "no actor keeps a move resting on what another actor's restored log never sent, granted or reached",
        breaks: &["no_restored_move_rests_on_what_was_not_restored"],
        size: "default",
    },
    Rule {
        name: "a_restore_moves_each_actor_back_no_further",
        entry: "S-LOG-12",
        says: "no actor moves back further than the move-back needs",
        breaks: &["a_restore_keeps_all_that_the_move_back_allows"],
        size: "default",
    },
    Rule {
        name: "copies_go_out_at_the_stated_interval",
        entry: "S-LOG-12",
        says: "a loss of the store loses at most the moves since the last copy and what a move-back takes",
        breaks: &["a_loss_loses_only_the_moves_of_the_last_interval"],
        size: "default",
    },
    // RX-1: what a copy holds, against the log it copied.
    Rule {
        name: "a_copy_holds_its_actors_whole_log",
        entry: "S-LOG-12",
        says: "a point-in-time copy holds all its actor had committed when it was taken, so a loss loses at most the moves since",
        breaks: &["each_copy_holds_its_actors_log_as_it_stood_when_taken"],
        size: "default",
    },
];

impl RestoreCut {
    pub fn has(&self, rule: &str) -> bool {
        self.without != Some(rule)
    }

    /// How far each copy reaches, by this restore's reading of it.
    pub fn reaches(&self, s: &State) -> Vec<u8> {
        s.copies.iter().map(|copy| if self.has("the_copy_holds_the_log_past_its_snapshot") { copy.log_to } else { copy.snapshot_to }).collect()
    }

    /// Each actor's cut: where it stops in a restore from these copies. Moves back until nothing kept rests on what wasn't kept.
    pub fn restore(&self, s: &State) -> Vec<u8> {
        let mut cut = self.reaches(s);
        if !self.has("a_restore_moves_each_actor_back_as_far_as_it_must") {
            return cut;
        }
        loop {
            let mut moved = false;
            for actor in 0..cut.len() {
                for position in 0..cut[actor] as usize {
                    if let Some(rests) = s.logs[actor][position].rests {
                        if rests.at_position >= cut[rests.on_actor as usize] {
                            cut[actor] = position as u8;
                            moved = true;
                            break;
                        }
                    }
                }
            }
            if !moved {
                break;
            }
        }
        if !self.has("a_restore_moves_each_actor_back_no_further") {
            // One position more than it had to, on every actor that had to move at all.
            for actor in 0..cut.len() {
                if cut[actor] < self.reaches(s)[actor] {
                    cut[actor] = cut[actor].saturating_sub(1);
                }
            }
        }
        cut
    }
}

impl Model for RestoreCut {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        let actors = self.size.actors as usize;
        vec![State {
            logs: vec![vec![]; actors],
            copies: vec![Copy::default(); actors],
            now: 0,
            log_at_copy: vec![0; actors],
        }]
    }

    fn actions(&self, s: &State, steps: &mut Vec<Step>) {
        let total: usize = s.logs.iter().map(Vec::len).sum();
        if total < self.size.commits as usize {
            for actor in 0..self.size.actors {
                steps.push(Step::Commit { actor, rests: None });
                for other in 0..self.size.actors {
                    if other != actor {
                        for position in 0..s.logs[other as usize].len() as u8 {
                            steps.push(Step::Commit { actor, rests: Some(Rests { on_actor: other, at_position: position }) });
                        }
                    }
                }
            }
        }
        for actor in 0..self.size.actors {
            steps.push(Step::TakeCopy(actor));
        }
        steps.push(Step::Tick);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut next = self.step(s, step)?;
        Self::observe(s, &mut next);
        Some(next)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        crate::props::all()
    }
}

impl RestoreCut {
    /// The ghost, from what a step changed: a copy that changed in any way was taken, of the log as it then stood.
    fn observe(s: &State, next: &mut State) {
        for actor in 0..next.copies.len() {
            if next.copies[actor] != s.copies[actor] {
                next.log_at_copy[actor] = s.logs[actor].len() as u8;
            }
        }
    }

    fn step(&self, s: &State, step: Step) -> Option<State> {
        let mut next = s.clone();
        match step {
            Step::Commit { actor, rests } => {
                next.logs[actor as usize].push(Commit { rests, at: s.now });
            }
            // A snapshot and the log after it, of one actor, at this time. A later copy of an actor reaches at least as far.
            Step::TakeCopy(actor) => {
                let copy = &mut next.copies[actor as usize];
                let length = s.logs[actor as usize].len() as u8;
                if copy.log_to == length && copy.taken_at == s.now {
                    return None;
                }
                copy.log_to = length;
                copy.snapshot_to = length.min(copy.snapshot_to + 1).max(copy.snapshot_to);
                copy.taken_at = s.now;
                if !self.has("a_copy_holds_its_actors_whole_log") {
                    copy.log_to = length.saturating_sub(1).max(s.copies[actor as usize].log_to);
                }
            }
            Step::Tick => {
                if s.now >= self.size.max_time {
                    return None;
                }
                // The store of copies runs on a schedule: time doesn't pass a stated interval with a copy not taken.
                if self.has("copies_go_out_at_the_stated_interval") {
                    let overdue = s.copies.iter().any(|copy| s.now + 1 - copy.taken_at > self.size.interval);
                    if overdue {
                        return None;
                    }
                }
                next.now += 1;
            }
        }
        Some(next)
    }
}

impl Small for RestoreCut {
    fn title() -> &'static str {
        "restore-cut-held-model"
    }

    fn rules() -> &'static [Rule] {
        RULES
    }

    fn at(size: &str, sets: &[(String, u32)], without: Option<&'static str>) -> Option<Self> {
        let base = Size { name: size.into(), actors: 3, commits: 4, interval: 1, max_time: 2 };
        let mut chosen = match size {
            "default" => base,
            "small" => Size { actors: 2, commits: 2, ..base },
            _ => return None,
        };
        for (name, number) in sets {
            let number = u8::try_from(*number).ok()?;
            match name.as_str() {
                "ACTORS" => chosen.actors = number,
                "COMMITS" => chosen.commits = number,
                "INTERVAL" => chosen.interval = number,
                "MAX_TIME" => chosen.max_time = number,
                _ => return None,
            }
            chosen.name = format!("{} + {name}={number}", chosen.name);
        }
        Some(Self { size: chosen, without })
    }

    fn describe(&self) -> String {
        let c = &self.size;
        format!(
            "one app, size {} (ACTORS {}, COMMITS {}, INTERVAL {}, MAX_TIME {}){}",
            c.name,
            c.actors,
            c.commits,
            c.interval,
            c.max_time,
            self.without.map_or(String::new(), |rule| format!(", without {rule}")),
        )
    }
}
