//! Three actors of one app, whose commits rest on each other: a receiver's on a message its sender's log sent, a holder's on a claim a
//! registry actor granted, each on a position of the control actor's log. Copies go to a second place at a stated interval, one actor at
//! a time, so they aren't one moment. At any state the store can be lost, and a restore builds a new app from the copies. `restore` here
//! is what's under test, and `props.rs` asks of each state what a restore then would hold.
//!
//! restore-cut-held is `../restore-cut` with what the second plant round (`../plant-round-2/RESULTS-2.md`, RX-1) found: what a copy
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
    /// Whether it holds a value sealed under the user's key.
    pub sealed: bool,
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
    /// The user's key is destroyed: what's sealed under it reads as nothing.
    pub key_destroyed: bool,
    /// Ghost: a restore rewound what serves.
    pub live_rewound: bool,
    /// Ghost, set by `observe`: how long each actor's log was when its copy was last taken (RX-1).
    pub log_at_copy: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Commit { actor: u8, rests: Option<Rests>, sealed: bool },
    TakeCopy(u8),
    Tick,
    Erase,
    RestoreInPlace,
}

#[derive(Clone, Debug)]
pub struct Size {
    pub name: String,
    pub actors: u8,
    pub commits: u8,
    pub interval: u8,
    pub max_time: u8,
    pub erasure: bool,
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
        breaks: &["a_loss_costs_at_most_one_interval_of_moves"],
        size: "default",
    },
    Rule {
        name: "a_restore_destroys_each_listed_key_first",
        entry: "S-LOG-12, S-LOG-08",
        says: "a restore destroys every key on the destroyed-key list before it serves",
        breaks: &["no_restore_brings_back_an_erased_value"],
        size: "erasure",
    },
    Rule {
        name: "a_restore_builds_a_new_app",
        entry: "S-LOG-12, B-01",
        says: "a restore never rewinds or rewrites the live log",
        breaks: &["the_live_log_only_grows"],
        size: "small",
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

    /// What of a restore's reads can come back of a sealed value.
    pub fn reads_a_sealed_value_back(&self, s: &State) -> bool {
        s.key_destroyed && !self.has("a_restore_destroys_each_listed_key_first") && {
            let cut = self.restore(s);
            (0..cut.len()).any(|actor| s.logs[actor][..cut[actor] as usize].iter().any(|commit| commit.sealed))
        }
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
            key_destroyed: false,
            live_rewound: false,
            log_at_copy: vec![0; actors],
        }]
    }

    fn actions(&self, s: &State, steps: &mut Vec<Step>) {
        let total: usize = s.logs.iter().map(Vec::len).sum();
        if total < self.size.commits as usize {
            for actor in 0..self.size.actors {
                steps.push(Step::Commit { actor, rests: None, sealed: false });
                if self.size.erasure {
                    steps.push(Step::Commit { actor, rests: None, sealed: true });
                }
                for other in 0..self.size.actors {
                    if other != actor {
                        for position in 0..s.logs[other as usize].len() as u8 {
                            steps.push(Step::Commit { actor, rests: Some(Rests { on_actor: other, at_position: position }), sealed: false });
                        }
                    }
                }
            }
        }
        for actor in 0..self.size.actors {
            steps.push(Step::TakeCopy(actor));
        }
        steps.push(Step::Tick);
        if self.size.erasure {
            steps.push(Step::Erase);
        }
        if !self.has("a_restore_builds_a_new_app") {
            steps.push(Step::RestoreInPlace);
        }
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
            Step::Commit { actor, rests, sealed } => {
                next.logs[actor as usize].push(Commit { rests, at: s.now, sealed });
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
            Step::Erase => {
                if s.key_destroyed {
                    return None;
                }
                next.key_destroyed = true;
            }
            Step::RestoreInPlace => {
                let cut = self.restore(s);
                let mut any = false;
                for actor in 0..cut.len() {
                    if (cut[actor] as usize) < s.logs[actor].len() {
                        next.logs[actor].truncate(cut[actor] as usize);
                        any = true;
                    }
                }
                if !any {
                    return None;
                }
                next.live_rewound = true;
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
        let base = Size { name: size.into(), actors: 3, commits: 4, interval: 1, max_time: 2, erasure: false };
        let mut chosen = match size {
            "default" => base,
            "small" => Size { actors: 2, commits: 2, ..base },
            "erasure" => Size { actors: 2, commits: 3, erasure: true, ..base },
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
            "one app, size {} (ACTORS {}, COMMITS {}, INTERVAL {}, MAX_TIME {}, ERASURE {}){}",
            c.name,
            c.actors,
            c.commits,
            c.interval,
            c.max_time,
            c.erasure,
            self.without.map_or(String::new(), |rule| format!(", without {rule}")),
        )
    }
}
