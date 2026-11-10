//! Bytes go first under an unnamed prefix with their upload time. A move names them by hash. The holder then moves them to
//! their name, as pending work behind a wake-up. A sweep lists only the unnamed prefix and removes what has outlasted the
//! dedup window, at most once a window. Each of those can stop at any point, and time goes on in between.
//!
//! `../upload` is this model before the second plant round. What is new here: an actor can fail and recover and the app can be
//! held, so its moves to names wait; the sweep is one of three, chosen by the size (the one built, which asks each object's
//! actor; Sesh's pause, decision 157 item 21 (a); and a pause that also waits out a hold and a window past each recovery); each
//! upload keeps, as a ghost, the hash of the bytes it stored (U-1); a loss of committed bytes says which step lost them (U-2);
//! and a key is its actor's, as S-COMMIT-03 says (U-3).

use small::{Rule, Small};
use stateright::{Model, Property};

/// An upload's bytes, by what they hash to.
pub type Hash = u8;

/// Bytes under the unnamed prefix: what they hash to, when they went up, and the actor whose upload they are.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct Unnamed {
    pub hash: Hash,
    pub uploaded: u8,
    pub record: u8,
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
    /// Ghost: what the bytes this upload stored hash to, which only the properties read.
    pub stored: Hash,
    pub key: u8,
    pub started: u8,
}

/// Which sweep: the one built, Sesh's pause, or the pause with what it needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sweep {
    /// Built: past the window it asks each object's actor, and keeps what a committed move names or what an actor that doesn't
    /// answer holds.
    Asks,
    /// Decision 157 item 21 (a): it pauses for the app while any of its actors has failed, and reads nothing.
    Pause,
    /// Not SPEC's: it pauses while any actor has failed or the app is held, and for a window after either ends.
    PauseAndAWindow,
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
    /// Each record's actor, failed or not (S-TENANT-05).
    pub failed: Vec<bool>,
    pub failures: u8,
    /// The app is held by an owner or the platform (S-EVOLVE-15's default): moves are refused, outside work waits.
    pub held: bool,
    pub holds: u8,
    /// When the last failure or hold ended, which only the pause with a window reads.
    pub resumed_at: Option<u8>,
    /// Ghost: each hash that ever stood under its name.
    pub ever_named: Vec<Hash>,
    /// Ghost: a commit named bytes the store did not have when it committed.
    pub named_nothing: bool,
    /// Ghost: a commit named a hash other than that of the bytes its upload stored.
    pub named_other_bytes: bool,
    /// Ghost: two sweeps inside one window.
    pub swept_early: bool,
    /// Ghost: a read gave out bytes no commit named.
    pub gave_unnamed_bytes: bool,
    /// Ghost: a sweep took the last copy of bytes a commit names.
    pub swept_committed: bool,
    /// Ghost: a step other than a sweep took the last copy of bytes a commit names.
    pub lost_otherwise: bool,
    /// Ghost: a move inside its deadline, whose actor holds no commit under its key, did not commit.
    pub refused_for_another_actors_key: bool,
    /// Ghost (UR3-1): when the last sweep that ran ran, set here in `next_state`, apart from `last_sweep`, which the sweep's own
    /// step keeps and its guard reads.
    pub swept_at: Option<u8>,
    /// Ghost (UR3-1): a sweep ran less than a window after the one before it.
    pub two_sweeps_in_a_window: bool,
    /// Ghost (plant round 4): a sweep that ran left an object past its window whose actor answers and that no commit of that
    /// actor names, read off the log here and not off the sweep's own rule.
    pub a_sweep_left_what_its_actor_lets_go: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Upload { record: u8, hash: Hash, key: u8 },
    CommitTheMove(usize),
    DropTheMove(usize),
    MoveToItsName { record: u8, hash: Hash },
    Sweep,
    Tick,
    ReadByHash(Hash),
    Fail(u8),
    Recover(u8),
    Hold,
    Release,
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
    pub failures: u8,
    pub holds: u8,
    pub sweep: Sweep,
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
        says: "a key whose digest covers the action and the bytes' hash and size commits one thing on its actor",
        breaks: &["one_key_names_one_thing"],
        size: "default",
    },
    Rule {
        name: "the_sweep_keeps_what_a_committed_move_names",
        entry: "S-READ-08 (as built)",
        says: "past the window the sweep asks the object's actor, and keeps the bytes while a committed move waits to name them",
        breaks: &["a_committed_uploads_bytes_are_never_swept"],
        size: "default",
    },
    Rule {
        name: "the_sweep_keeps_what_an_unanswering_actor_holds",
        entry: "S-READ-08 (as built), S-TENANT-05",
        says: "an object whose actor doesn't answer, as a failed one doesn't, is kept",
        breaks: &["a_committed_uploads_bytes_are_never_swept"],
        size: "default",
    },
    Rule {
        name: "the_sweep_pauses_while_an_actor_has_failed",
        entry: "S-READ-08 (decision 157 item 21 (a)), S-TENANT-05",
        says: "the sweep pauses for the app while any of its actors has failed",
        breaks: &["a_committed_uploads_bytes_are_never_swept"],
        size: "pause-and-a-window",
    },
    Rule {
        name: "the_sweep_pauses_while_the_app_is_held",
        entry: "S-EVOLVE-15's default (not SPEC's for the sweep)",
        says: "the sweep pauses while the app is held, since its moves to names wait for the release",
        breaks: &["a_committed_uploads_bytes_are_never_swept"],
        size: "pause-and-a-window",
    },
    Rule {
        name: "the_sweep_waits_a_window_past_a_recovery",
        entry: "not SPEC's",
        says: "the pause lasts a window past the last recovery or release, so a recovered actor's moves to names run first",
        breaks: &["a_committed_uploads_bytes_are_never_swept"],
        size: "pause-and-a-window",
    },
    Rule {
        name: "an_up_actor_moves_its_bytes_inside_the_window",
        entry: "S-READ-08, S-WORK-01",
        says: "an actor that runs moves committed bytes to their name before their window ends, or, back after it, before time goes on",
        breaks: &["a_committed_uploads_bytes_are_never_swept"],
        size: "pause-and-a-window",
    },
];

impl Upload {
    pub fn has(&self, rule: &str) -> bool {
        self.without != Some(rule)
    }

    /// Whether the bytes a record's move names are still there for it: under their name, or under the unnamed prefix as its own
    /// upload left them.
    pub fn has_bytes(s: &State, record: u8, hash: Hash) -> bool {
        s.named.contains(&hash) || s.unnamed.iter().any(|one| one.hash == hash && one.record == record)
    }

    /// A committed move waits to move these bytes to their name: their actor's log names them.
    pub fn waits_on(s: &State, one: &Unnamed) -> bool {
        s.log.iter().any(|commit| commit.record == one.record && commit.hash == one.hash)
    }

    /// Whether this record's actor runs its pending work now: it hasn't failed and its app isn't held.
    pub fn runs(s: &State, record: u8) -> bool {
        !s.failed[record as usize] && !s.held
    }

    /// What a read of the record's bytes finds.
    pub fn read_finds(&self, s: &State, hash: Hash) -> bool {
        s.named.contains(&hash) || (self.has("a_read_finds_bytes_where_they_stand") && s.unnamed.iter().any(|one| one.hash == hash))
    }

    /// Whether the sweep pauses now.
    pub fn pauses(&self, s: &State) -> bool {
        let failed = s.failed.iter().any(|one| *one);
        match self.size.sweep {
            Sweep::Asks => false,
            Sweep::Pause => failed && self.has("the_sweep_pauses_while_an_actor_has_failed"),
            Sweep::PauseAndAWindow => {
                (failed && self.has("the_sweep_pauses_while_an_actor_has_failed"))
                    || (s.held && self.has("the_sweep_pauses_while_the_app_is_held"))
                    || (self.has("the_sweep_waits_a_window_past_a_recovery") && s.resumed_at.is_some_and(|at| s.now < at + self.size.window))
            }
        }
    }

    /// Whether a sweep that lists these old bytes keeps them.
    fn keeps(&self, s: &State, one: &Unnamed) -> bool {
        // A failed actor doesn't answer, so what it would say is never read.
        let answers = !s.failed[one.record as usize];
        self.size.sweep == Sweep::Asks
            && ((!answers && self.has("the_sweep_keeps_what_an_unanswering_actor_holds"))
                || (answers && self.has("the_sweep_keeps_what_a_committed_move_names") && Upload::waits_on(s, one)))
    }

    pub fn at_rest(&self, s: &State) -> bool {
        let mut steps = vec![];
        self.actions(s, &mut steps);
        steps
            .into_iter()
            .filter(|step| !matches!(step, Step::Upload { .. } | Step::ReadByHash(_) | Step::Fail(_) | Step::Hold))
            .all(|step| self.next_state(s, step).is_none_or(|t| t == *s))
    }

    /// One step, as the kernel, the holder and the store take it. `next_state` adds what only the properties read.
    fn step(&self, s: &State, step: Step) -> Option<State> {
        let mut next = s.clone();
        match step {
            // The kernel stores the bytes first, with their upload time, and then runs the move. A failed actor or a held app
            // takes no move, so its upload doesn't start.
            Step::Upload { record, hash, key } => {
                if !Upload::runs(s, record) {
                    return None;
                }
                next.unnamed.push(Unnamed { hash, uploaded: s.now, record });
                next.unnamed.sort_by_key(|one| (one.hash, one.uploaded, one.record));
                next.unnamed.dedup();
                next.on_its_way.push(OnItsWay { record, hash, stored: hash, key, started: s.now });
                next.on_its_way.sort_by_key(|one| (one.record, one.hash, one.key, one.started));
                next.uploads += 1;
            }
            Step::CommitTheMove(i) => {
                if !Upload::runs(s, s.on_its_way[i].record) {
                    return None;
                }
                let one = next.on_its_way.remove(i);
                if self.has("a_move_runs_inside_its_deadline") && s.now > one.started + self.size.deadline {
                    return Some(next);
                }
                let earlier = s.log.iter().find(|commit| commit.key == one.key && commit.record == one.record);
                if self.has("different_bytes_under_one_key_conflict") {
                    // A repeat of what it first did gets the first receipt, and anything else under its key a conflict.
                    if earlier.is_some() {
                        return Some(next);
                    }
                }
                next.named_nothing |= !Upload::has_bytes(s, one.record, one.hash);
                next.log.push(Commit { record: one.record, hash: one.hash, key: one.key });
            }
            Step::DropTheMove(i) => {
                next.on_its_way.remove(i);
            }
            // One object store move: the copy under the name, and the actor's unnamed one gone, or neither. It is the actor's pending
            // work, so it runs only while that actor runs.
            Step::MoveToItsName { record, hash } => {
                if !Upload::runs(s, record) || !s.unnamed.iter().any(|one| one.hash == hash && one.record == record) {
                    return None;
                }
                next.unnamed.retain(|one| one.hash != hash || one.record != record);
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
                if self.pauses(s) {
                    return None;
                }
                next.swept_early |= !due;
                let window = self.size.window;
                let waits = self.has("the_sweep_waits_out_the_window");
                next.unnamed.retain(|one| (waits && s.now < one.uploaded + window) || self.keeps(s, one));
                if !self.has("the_sweep_lists_only_the_unnamed_prefix") {
                    next.named.retain(|hash| s.log.iter().all(|commit| commit.hash != *hash));
                }
                if next.unnamed == s.unnamed && next.named == s.named {
                    return None;
                }
                next.last_sweep = Some(s.now);
            }
            // Time goes on, but not past the end of a window an actor that runs still owes a move to a name.
            Step::Tick => {
                let owed = s.unnamed.iter().any(|one| {
                    Upload::runs(s, one.record) && Upload::waits_on(s, one) && s.now + 1 >= one.uploaded + self.size.window
                });
                if owed && self.has("an_up_actor_moves_its_bytes_inside_the_window") {
                    return None;
                }
                next.now += 1;
            }
            // A read by hash, past whatever record names it: the door only serves what a commit names.
            Step::ReadByHash(hash) => {
                let named = s.log.iter().any(|commit| commit.hash == hash);
                let gave = self.read_finds(s, hash) && (named || !self.has("served_only_when_a_commit_names_them"));
                if !gave || named {
                    return None;
                }
                next.gave_unnamed_bytes = true;
            }
            Step::Fail(record) => {
                if s.failed[record as usize] || s.failures >= self.size.failures {
                    return None;
                }
                next.failed[record as usize] = true;
                next.failures += 1;
            }
            Step::Recover(record) => {
                if !s.failed[record as usize] {
                    return None;
                }
                next.failed[record as usize] = false;
                if self.size.sweep == Sweep::PauseAndAWindow {
                    next.resumed_at = Some(s.now);
                }
            }
            Step::Hold => {
                if s.held || s.holds >= self.size.holds {
                    return None;
                }
                next.held = true;
                next.holds += 1;
            }
            Step::Release => {
                if !s.held {
                    return None;
                }
                next.held = false;
                if self.size.sweep == Sweep::PauseAndAWindow {
                    next.resumed_at = Some(s.now);
                }
            }
        }
        Some(next)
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
            failed: vec![false; self.size.records as usize],
            failures: 0,
            held: false,
            holds: 0,
            resumed_at: None,
            ever_named: vec![],
            named_nothing: false,
            named_other_bytes: false,
            swept_early: false,
            gave_unnamed_bytes: false,
            swept_committed: false,
            lost_otherwise: false,
            refused_for_another_actors_key: false,
            swept_at: None,
            two_sweeps_in_a_window: false,
            a_sweep_left_what_its_actor_lets_go: false,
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
            steps.push(Step::MoveToItsName { record: commit.record, hash: commit.hash });
        }
        if !self.has("moved_only_after_the_naming_commit") {
            for one in &s.unnamed {
                steps.push(Step::MoveToItsName { record: one.record, hash: one.hash });
            }
        }
        steps.push(Step::Sweep);
        if s.now < self.size.max_time {
            steps.push(Step::Tick);
        }
        for hash in 0..self.size.hashes {
            steps.push(Step::ReadByHash(hash));
        }
        for record in 0..self.size.records {
            steps.push(Step::Fail(record));
            steps.push(Step::Recover(record));
        }
        steps.extend([Step::Hold, Step::Release]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut next = self.step(s, step)?;
        // When each sweep ran, read off the clock here and not off the sweep's bookkeeping (UR3-1).
        if step == Step::Sweep {
            next.two_sweeps_in_a_window |= s.swept_at.is_some_and(|at| s.now < at + self.size.window);
            next.swept_at = Some(s.now);
            // Each old object's actor is asked on its own (S-READ-08), and a failed actor delays no other (S-TENANT-05): what an
            // answering actor's log names nothing of, past its window, doesn't outlast a sweep that ran.
            let named_by_its_actor = |one: &Unnamed| s.log.iter().any(|commit| commit.record == one.record && commit.hash == one.hash);
            next.a_sweep_left_what_its_actor_lets_go |= next.unnamed.iter().any(|one| {
                s.now >= one.uploaded + self.size.window && !s.failed[one.record as usize] && !named_by_its_actor(one)
            });
        }
        // Which step took the last copy of bytes a commit names, if one did.
        for commit in &s.log {
            if Upload::has_bytes(s, commit.record, commit.hash) && !Upload::has_bytes(&next, commit.record, commit.hash) {
                if step == Step::Sweep {
                    next.swept_committed = true;
                } else {
                    next.lost_otherwise = true;
                }
            }
        }
        if let Step::CommitTheMove(i) = step {
            let one = &s.on_its_way[i];
            if next.log.len() > s.log.len() {
                next.named_other_bytes |= next.log.last().is_some_and(|commit| commit.hash != one.stored);
            } else {
                // S-COMMIT-03: a key is scoped to its actor, so only that actor's own commit under it may answer this move.
                let in_time = s.now <= one.started + self.size.deadline;
                let its_own = s.log.iter().any(|commit| commit.key == one.key && commit.record == one.record);
                next.refused_for_another_actors_key |= in_time && !its_own;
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
        "upload-held-model"
    }

    fn rules() -> &'static [Rule] {
        RULES
    }

    fn at(size: &str, sets: &[(String, u32)], without: Option<&'static str>) -> Option<Self> {
        let base = Size {
            name: size.into(),
            window: 2,
            deadline: 1,
            max_time: 4,
            uploads: 2,
            hashes: 2,
            records: 1,
            failures: 1,
            holds: 1,
            sweep: Sweep::Asks,
        };
        let mut chosen = match size {
            "default" => base,
            "two-records" => Size { records: 2, ..base },
            "three-uploads" => Size { uploads: 3, max_time: 3, ..base },
            "pause" => Size { sweep: Sweep::Pause, ..base },
            "pause-and-a-window" => Size { sweep: Sweep::PauseAndAWindow, ..base },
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
                "FAILURES" => chosen.failures = number,
                "HOLDS" => chosen.holds = number,
                _ => return None,
            }
            chosen.name = format!("{} + {name}={number}", chosen.name);
        }
        Some(Self { size: chosen, without })
    }

    fn describe(&self) -> String {
        let c = &self.size;
        format!(
            "one app's bytes, size {} (WINDOW {}, DEADLINE {}, MAX_TIME {}, UPLOADS {}, HASHES {}, RECORDS {}, FAILURES {}, HOLDS {}, sweep {:?}){}",
            c.name,
            c.window,
            c.deadline,
            c.max_time,
            c.uploads,
            c.hashes,
            c.records,
            c.failures,
            c.holds,
            c.sweep,
            self.without.map_or(String::new(), |rule| format!(", without {rule}")),
        )
    }
}
