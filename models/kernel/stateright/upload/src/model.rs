//! Bytes go first under an unnamed prefix with their upload time. A move names them by hash. The holder then moves them to
//! their name, as pending work behind a wake-up. A sweep lists only the unnamed prefix and removes what has outlasted the
//! dedup window, at most once a window. Each of those can stop at any point, and time goes on in between.

use small::{Rule, Small};
use stateright::{Model, Property};

/// An upload's bytes, by what they hash to.
pub type Hash = u8;

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct Unnamed {
    pub hash: Hash,
    pub uploaded: u8,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct Commit {
    pub record: u8,
    pub hash: Hash,
    pub key: u8,
}

/// A move on its way: its bytes are stored, and its commit has not happened.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct OnItsWay {
    pub record: u8,
    pub hash: Hash,
    pub key: u8,
    pub started: u8,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct State {
    pub now: u8,
    pub unnamed: Vec<Unnamed>,
    /// What the store holds under a hash's name.
    pub named: Vec<Hash>,
    pub log: Vec<Commit>,
    pub on_its_way: Vec<OnItsWay>,
    pub last_sweep: Option<u8>,
    pub uploads: u8,
    /// Ghost: each hash that ever stood under its name.
    pub ever_named: Vec<Hash>,
    /// Ghost: a commit named bytes the store did not have when it committed.
    pub named_nothing: bool,
    /// Ghost: two sweeps inside one window.
    pub swept_early: bool,
    /// Ghost: a read gave out bytes no commit named.
    pub gave_unnamed_bytes: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Upload { record: u8, hash: Hash, key: u8 },
    CommitTheMove(usize),
    DropTheMove(usize),
    MoveToItsName(Hash),
    Sweep,
    Tick,
    ReadByHash(Hash),
}

#[derive(Clone, Debug)]
pub struct Size {
    pub name: String,
    pub window: u8,
    pub deadline: u8,
    pub max_time: u8,
    pub uploads: u8,
    pub hashes: u8,
    pub records: u8,
}

#[derive(Clone, Debug)]
pub struct Upload {
    pub size: Size,
    pub without: Option<&'static str>,
}

pub const RULES: &[Rule] = &[
    Rule {
        name: "a_move_runs_inside_its_deadline",
        entry: "S-READ-08, S-TENANT-11",
        says: "the move that names bytes commits inside its request's deadline, which is far shorter than the window",
        breaks: &["a_commit_names_only_bytes_the_store_has"],
        size: "default",
    },
    Rule {
        name: "the_sweep_waits_out_the_window",
        entry: "S-READ-08",
        says: "the sweep removes only what has outlasted the dedup window",
        breaks: &["a_commit_names_only_bytes_the_store_has"],
        size: "default",
    },
    Rule {
        name: "the_sweep_lists_only_the_unnamed_prefix",
        entry: "S-READ-08",
        says: "bytes under their name are never swept",
        breaks: &["named_bytes_stay_readable"],
        size: "default",
    },
    Rule {
        name: "moved_only_after_the_naming_commit",
        entry: "S-READ-08",
        says: "bytes move to their name only after a commit names them",
        breaks: &["what_stands_under_a_name_has_a_commit"],
        size: "default",
    },
    Rule {
        name: "a_sweep_a_window",
        entry: "S-READ-08, B-07",
        says: "at most one sweep a window",
        breaks: &["at_most_one_sweep_a_window"],
        size: "default",
    },
    Rule {
        name: "served_only_when_a_commit_names_them",
        entry: "S-READ-08",
        says: "a read gives out only bytes a committed move names",
        breaks: &["bytes_no_commit_names_are_never_read"],
        size: "default",
    },
    Rule {
        name: "a_read_finds_bytes_where_they_stand",
        entry: "S-READ-08",
        says: "between its commit and its move a read finds the bytes under the unnamed prefix",
        breaks: &["a_committed_upload_can_be_read"],
        size: "default",
    },
    Rule {
        name: "different_bytes_under_one_key_conflict",
        entry: "S-READ-08, S-COMMIT-03",
        says: "a key whose digest covers the action and the bytes' hash and size commits one thing",
        breaks: &["one_key_names_one_thing"],
        size: "default",
    },
];

impl Upload {
    pub fn has(&self, rule: &str) -> bool {
        self.without != Some(rule)
    }

    pub fn store_has(s: &State, hash: Hash) -> bool {
        s.named.contains(&hash) || s.unnamed.iter().any(|one| one.hash == hash)
    }

    /// What a read of the record's bytes finds.
    pub fn read_finds(&self, s: &State, hash: Hash) -> bool {
        s.named.contains(&hash) || (self.has("a_read_finds_bytes_where_they_stand") && s.unnamed.iter().any(|one| one.hash == hash))
    }

    pub fn at_rest(&self, s: &State) -> bool {
        let mut steps = vec![];
        self.actions(s, &mut steps);
        steps.into_iter().filter(|step| !matches!(step, Step::Upload { .. } | Step::ReadByHash(_))).all(|step| self.next_state(s, step).is_none_or(|t| t == *s))
    }
}

impl Model for Upload {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State {
            now: 0,
            unnamed: vec![],
            named: vec![],
            log: vec![],
            on_its_way: vec![],
            last_sweep: None,
            uploads: 0,
            ever_named: vec![],
            named_nothing: false,
            swept_early: false,
            gave_unnamed_bytes: false,
        }]
    }

    fn actions(&self, s: &State, steps: &mut Vec<Step>) {
        if s.uploads < self.size.uploads {
            for record in 0..self.size.records {
                for hash in 0..self.size.hashes {
                    for key in 0..2 {
                        steps.push(Step::Upload { record, hash, key });
                    }
                }
            }
        }
        for i in 0..s.on_its_way.len() {
            steps.push(Step::CommitTheMove(i));
            steps.push(Step::DropTheMove(i));
        }
        for commit in &s.log {
            steps.push(Step::MoveToItsName(commit.hash));
        }
        if !self.has("moved_only_after_the_naming_commit") {
            for one in &s.unnamed {
                steps.push(Step::MoveToItsName(one.hash));
            }
        }
        steps.push(Step::Sweep);
        if s.now < self.size.max_time {
            steps.push(Step::Tick);
        }
        for hash in 0..self.size.hashes {
            steps.push(Step::ReadByHash(hash));
        }
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut next = s.clone();
        match step {
            // The kernel stores the bytes first, with their upload time, and then runs the move.
            Step::Upload { record, hash, key } => {
                next.unnamed.push(Unnamed { hash, uploaded: s.now });
                next.unnamed.sort_by_key(|one| (one.hash, one.uploaded));
                next.unnamed.dedup();
                next.on_its_way.push(OnItsWay { record, hash, key, started: s.now });
                next.on_its_way.sort_by_key(|one| (one.record, one.hash, one.key, one.started));
                next.uploads += 1;
            }
            Step::CommitTheMove(i) => {
                let one = next.on_its_way.remove(i);
                if self.has("a_move_runs_inside_its_deadline") && s.now > one.started + self.size.deadline {
                    return Some(next);
                }
                let earlier = s.log.iter().find(|commit| commit.key == one.key);
                if self.has("different_bytes_under_one_key_conflict") {
                    // A repeat of what it first did gets the first receipt, and anything else under its key a conflict.
                    if earlier.is_some() {
                        return Some(next);
                    }
                }
                next.named_nothing |= !Upload::store_has(s, one.hash);
                next.log.push(Commit { record: one.record, hash: one.hash, key: one.key });
            }
            Step::DropTheMove(i) => {
                next.on_its_way.remove(i);
            }
            // One object store move: the copy under the name, and the unnamed one gone, or neither.
            Step::MoveToItsName(hash) => {
                if !s.unnamed.iter().any(|one| one.hash == hash) {
                    return None;
                }
                next.unnamed.retain(|one| one.hash != hash);
                if !next.named.contains(&hash) {
                    next.named.push(hash);
                    next.named.sort();
                }
                if !next.ever_named.contains(&hash) {
                    next.ever_named.push(hash);
                    next.ever_named.sort();
                }
            }
            Step::Sweep => {
                let due = s.last_sweep.is_none_or(|last| s.now >= last + self.size.window);
                if !due && self.has("a_sweep_a_window") {
                    return None;
                }
                next.swept_early |= !due;
                let window = self.size.window;
                let waits = self.has("the_sweep_waits_out_the_window");
                next.unnamed.retain(|one| waits && s.now < one.uploaded + window);
                if !self.has("the_sweep_lists_only_the_unnamed_prefix") {
                    next.named.retain(|hash| s.log.iter().all(|commit| commit.hash != *hash));
                }
                if next.unnamed == s.unnamed && next.named == s.named {
                    return None;
                }
                next.last_sweep = Some(s.now);
            }
            Step::Tick => next.now += 1,
            // A read by hash, past whatever record names it: the door only serves what a commit names.
            Step::ReadByHash(hash) => {
                let named = s.log.iter().any(|commit| commit.hash == hash);
                let gave = self.read_finds(s, hash) && (named || !self.has("served_only_when_a_commit_names_them"));
                if !gave || named {
                    return None;
                }
                next.gave_unnamed_bytes = true;
            }
        }
        Some(next)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        crate::props::all()
    }
}

impl Small for Upload {
    fn title() -> &'static str {
        "upload-model"
    }

    fn rules() -> &'static [Rule] {
        RULES
    }

    fn at(size: &str, sets: &[(String, u32)], without: Option<&'static str>) -> Option<Self> {
        let base = Size { name: size.into(), window: 2, deadline: 1, max_time: 4, uploads: 2, hashes: 2, records: 1 };
        let mut chosen = match size {
            "default" => base,
            "two-records" => Size { records: 2, ..base },
            "three-uploads" => Size { uploads: 3, max_time: 3, ..base },
            _ => return None,
        };
        for (name, number) in sets {
            let number = u8::try_from(*number).ok()?;
            match name.as_str() {
                "WINDOW" => chosen.window = number,
                "DEADLINE" => chosen.deadline = number,
                "MAX_TIME" => chosen.max_time = number,
                "UPLOADS" => chosen.uploads = number,
                "HASHES" => chosen.hashes = number,
                "RECORDS" => chosen.records = number,
                _ => return None,
            }
            chosen.name = format!("{} + {name}={number}", chosen.name);
        }
        Some(Self { size: chosen, without })
    }

    fn describe(&self) -> String {
        let c = &self.size;
        format!(
            "one app's bytes, size {} (WINDOW {}, DEADLINE {}, MAX_TIME {}, UPLOADS {}, HASHES {}, RECORDS {}){}",
            c.name,
            c.window,
            c.deadline,
            c.max_time,
            c.uploads,
            c.hashes,
            c.records,
            self.without.map_or(String::new(), |rule| format!(", without {rule}")),
        )
    }
}
