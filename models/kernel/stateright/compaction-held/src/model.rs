//! One actor's log. A snapshot covers a prefix of it and, when it's durable, holds the dedup index. A columnar copy, one sealed object for
//! a period, holds a prefix too, written off the answer path. Compaction removes the entries behind both. Time passes, so entries outlast
//! the window that history reads and dedup share. A holder can crash at any point and a later one reads what's durable. S-LOG-10's route is
//! a proof, which `checks/77-proof-on-host-keeps-compaction` runs: this model's job is the order among the steps that proof takes as given,
//! and the columnar copy and the window, which that proof has no word for.
//!
//! `compaction` is this model before the second plant round. What is new here: what the bucket holds of the snapshot and the copy is kept
//! apart from what the holder believes, so the properties read what a crash leaves (C-1); a repeat past the window is decided as new, and
//! read (C-2); and a load is a step of its own that compacts what it may (C-3).

use small::{Rule, Small};
use stateright::{Model, Property};

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct Entry {
    pub key: u8,
    pub at: u8,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct State {
    pub now: u8,
    /// Every commit ever confirmed, in order: what's true, which only `props.rs` reads.
    pub truth: Vec<Entry>,
    /// The position of the first entry still in the log.
    pub compacted_to: u8,
    /// How far the holder takes a durable snapshot to cover.
    pub snapshot_to: u8,
    /// How far the snapshot the bucket holds covers: what a crash leaves.
    pub snapshot_stored_to: u8,
    /// The dedup index a durable snapshot holds: the keys it covers.
    pub snapshot_keys: Vec<(u8, u8)>,
    /// A snapshot being written, off the answer path.
    pub snapshot_writing: Option<u8>,
    /// How far the holder takes the columnar copy to hold.
    pub columnar_to: u8,
    /// How far the sealed copy the bucket holds goes: what a crash leaves.
    pub columnar_sealed_to: u8,
    pub columnar_writing: Option<u8>,
    /// A wake-up set for when the oldest entry passes the window.
    pub wake_at: Option<u8>,
    pub crashes: u8,
    /// Ghost: a repeat within the window was taken as new.
    pub second_commit_in_the_window: bool,
    /// Ghost: a history read within the window found nothing, and from where it would have read.
    pub history_read_nothing: bool,
    /// Ghost: a repeat past the window was answered with its first receipt.
    pub answered_past_the_window: bool,
    /// Ghost: a repeat past the window was decided as new, and committed again.
    pub taken_as_new: bool,
    /// Ghost: a load left in the log an entry S-LOG-10 lets go.
    pub a_load_left_what_may_go: bool,
    /// Ghost: a load took an entry out of the log.
    pub a_load_compacted: bool,
    /// Ghost (CR3-1): the log's length when the snapshot being written began, which is what it folds, kept apart from what the
    /// write will name.
    pub snapshot_folding: Option<u8>,
    /// Ghost (CR3-1): how far the stored snapshot's fold went.
    pub snapshot_holds_to: u8,
    /// Ghost (CR3-1): the log's length when the copy being written began, which is what it copies.
    pub columnar_copying: Option<u8>,
    /// Ghost (CR3-1): how far the sealed copy's contents go.
    pub columnar_holds_to: u8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Commit(u8),
    Repeat(u8),
    Tick,
    BeginSnapshot,
    FinishSnapshot,
    BeginColumnar,
    FinishColumnar,
    CompactOnAWakeUp,
    Load,
    Crash,
    ReadHistory(u8),
}

#[derive(Clone, Debug)]
pub struct Size {
    pub name: String,
    pub moves: u8,
    pub window: u8,
    pub max_time: u8,
    pub crashes: u8,
}

#[derive(Clone, Debug)]
pub struct Compaction {
    pub size: Size,
    pub without: Option<&'static str>,
}

pub const RULES: &[Rule] = &[
    Rule {
        name: "compact_behind_a_durable_snapshot",
        entry: "S-LOG-10",
        says: "an entry goes only once a durable snapshot covers its position",
        breaks: &["every_confirmed_move_reads_from_the_log_or_a_snapshot"],
        size: "default",
    },
    Rule {
        name: "compact_behind_the_columnar_copy",
        entry: "S-LOG-10",
        says: "an entry goes only once the columnar copy holds it",
        breaks: &["the_columnar_copy_holds_what_left_the_log"],
        size: "default",
    },
    Rule {
        name: "an_entry_stays_for_its_window",
        entry: "S-LOG-10, S-READ-05",
        says: "an entry stays in the log for the window, since a history read reads only the log, and the columnar copy is the operator's",
        breaks: &["a_move_in_the_window_reads_from_the_log"],
        size: "default",
    },
    Rule {
        name: "a_snapshot_keeps_the_dedup_index",
        entry: "S-LOG-10, S-COMMIT-03",
        says: "a snapshot holds the keys of what it covers, since a start reads only the log past its latest snapshot",
        breaks: &["a_repeat_in_the_window_gets_its_first_receipt"],
        size: "default",
    },
    Rule {
        name: "one_window_for_dedup_and_history",
        entry: "S-LOG-10, S-COMMIT-03",
        says: "dedup keeps a key as long as history reads keep its move",
        breaks: &["a_repeat_in_the_window_gets_its_first_receipt"],
        size: "default",
    },
    Rule {
        name: "what_is_durable_is_what_a_crash_leaves",
        entry: "S-LOG-10",
        says: "a snapshot counts only once it is stored, so a crash mid-write leaves what stood before",
        breaks: &["every_confirmed_move_reads_from_the_log_or_a_snapshot"],
        size: "default",
    },
    Rule {
        name: "a_wake_up_behind_the_oldest_entry",
        entry: "S-LOG-10, S-WORK-01",
        says: "an actor whose oldest entry will pass the window has a wake-up for it, so an idle one still compacts",
        breaks: &["at_rest_nothing_outlasts_the_window_in_the_log"],
        size: "default",
    },
    Rule {
        name: "what_is_sealed_is_what_a_crash_leaves",
        entry: "S-LOG-10",
        says: "the columnar copy counts only once it is sealed, so a copy on its way holds nothing yet, and a crash mid-write leaves what stood before",
        breaks: &["the_columnar_copy_holds_what_left_the_log"],
        size: "default",
    },
    Rule {
        name: "past_the_window_a_repeat_is_new",
        entry: "S-COMMIT-03, S-LOG-10",
        says: "dedup answers a repeat from its first receipt only inside the window, and past it decides the write as new",
        breaks: &["a_repeat_past_the_window_is_treated_as_new"],
        size: "default",
    },
    Rule {
        name: "a_load_compacts",
        entry: "S-LOG-10",
        says: "compaction runs when an actor next loads, and takes what both guards and the window let go",
        breaks: &["a_load_compacts_what_may_go"],
        size: "default",
    },
];

impl Compaction {
    pub fn has(&self, rule: &str) -> bool {
        self.without != Some(rule)
    }

    /// The key's latest receipt, if the actor can still find it: in the log past its latest snapshot, which is what a start reads, or
    /// the index that snapshot holds.
    pub fn answers_repeat(&self, s: &State, key: u8) -> Option<u8> {
        let from = s.snapshot_to.max(s.compacted_to) as usize;
        let in_tail = s.truth.iter().enumerate().skip(from).filter(|(_, entry)| entry.key == key).map(|(i, _)| i as u8).last();
        let in_index = s.snapshot_keys.iter().filter(|(k, _)| *k == key).map(|(_, position)| *position).last();
        let found = if self.has("a_snapshot_keeps_the_dedup_index") { in_tail.or(in_index) } else { in_tail };
        let window = if self.has("one_window_for_dedup_and_history") { self.size.window } else { self.size.window.saturating_sub(1) };
        if !self.has("past_the_window_a_repeat_is_new") {
            return found;
        }
        found.filter(|position| s.now < s.truth[*position as usize].at + window)
    }

    /// How far compaction can go now: past what its rules let it keep.
    fn can_compact_to(&self, s: &State) -> u8 {
        let mut to = s.compacted_to;
        while (to as usize) < s.truth.len()
            && (!self.has("compact_behind_a_durable_snapshot") || to < s.snapshot_to)
            && (!self.has("compact_behind_the_columnar_copy") || to < s.columnar_to)
            && (!self.has("an_entry_stays_for_its_window") || s.now >= s.truth[to as usize].at + self.size.window)
        {
            to += 1;
        }
        to
    }

    /// How far S-LOG-10 lets the log go, read from what the bucket holds and never from what the holder believes: behind the stored
    /// snapshot and the sealed copy, and past the window (decision 157's reading). No step reads this; the properties and the ghost a
    /// load leaves do.
    pub fn may_go_to(&self, s: &State) -> u8 {
        let mut to = s.compacted_to;
        while (to as usize) < s.truth.len()
            && to < s.snapshot_stored_to
            && to < s.columnar_sealed_to
            && s.now >= s.truth[to as usize].at + self.size.window
        {
            to += 1;
        }
        to
    }

    /// When the oldest entry past this position passes the window.
    fn wake_for(&self, s: &State, from: u8) -> Option<u8> {
        if !self.has("a_wake_up_behind_the_oldest_entry") {
            return None;
        }
        s.truth.get(from as usize).map(|entry| entry.at + self.size.window)
    }

    pub fn at_rest(&self, s: &State) -> bool {
        let mut steps = vec![];
        self.actions(s, &mut steps);
        steps
            .into_iter()
            .filter(|step| matches!(step, Step::CompactOnAWakeUp | Step::BeginSnapshot | Step::FinishSnapshot | Step::BeginColumnar | Step::FinishColumnar | Step::Tick))
            .all(|step| self.next_state(s, step).is_none_or(|t| t == *s))
    }

    /// One step, as the holder and the bucket take it. `next_state` adds what only the properties read.
    fn step(&self, s: &State, step: Step) -> Option<State> {
        let mut next = s.clone();
        match step {
            Step::Commit(key) => {
                next.truth.push(Entry { key, at: s.now });
                if s.wake_at.is_none() {
                    next.wake_at = self.wake_for(&next, s.compacted_to);
                }
            }
            // A repeat, by its key's latest receipt. Inside the window one the actor no longer finds would commit again. Past it, it is
            // decided as new and commits again, and an answer from its first receipt is what a property reads.
            Step::Repeat(key) => {
                let last = s.truth.iter().rposition(|entry| entry.key == key)?;
                let inside = s.now < s.truth[last].at + self.size.window;
                let answered = self.answers_repeat(s, key).is_some();
                match (inside, answered) {
                    (true, true) => return None,
                    (true, false) => {
                        if s.second_commit_in_the_window {
                            return None;
                        }
                        next.second_commit_in_the_window = true;
                    }
                    (false, true) => {
                        if s.answered_past_the_window {
                            return None;
                        }
                        next.answered_past_the_window = true;
                    }
                    (false, false) => {
                        let mut again = self.step(s, Step::Commit(key))?;
                        again.taken_as_new = true;
                        return Some(again);
                    }
                }
            }
            Step::Tick => {
                if s.now >= self.size.max_time {
                    return None;
                }
                next.now += 1;
            }
            Step::BeginSnapshot => {
                if s.snapshot_writing.is_some() || s.truth.len() as u8 == s.snapshot_to {
                    return None;
                }
                next.snapshot_writing = Some(s.truth.len() as u8);
                next.snapshot_folding = Some(s.truth.len() as u8);
                if !self.has("what_is_durable_is_what_a_crash_leaves") {
                    next.snapshot_to = s.truth.len() as u8;
                }
            }
            Step::FinishSnapshot => {
                let to = s.snapshot_writing?;
                next.snapshot_writing = None;
                next.snapshot_to = to;
                next.snapshot_stored_to = to;
                next.snapshot_holds_to = s.snapshot_folding.unwrap_or(s.snapshot_holds_to);
                next.snapshot_folding = None;
                next.snapshot_keys = (0..to).map(|i| (s.truth[i as usize].key, i)).collect();
            }
            Step::BeginColumnar => {
                if s.columnar_writing.is_some() || s.truth.len() as u8 == s.columnar_to {
                    return None;
                }
                next.columnar_writing = Some(s.truth.len() as u8);
                next.columnar_copying = Some(s.truth.len() as u8);
                if !self.has("what_is_sealed_is_what_a_crash_leaves") {
                    next.columnar_to = s.truth.len() as u8;
                }
            }
            Step::FinishColumnar => {
                let to = s.columnar_writing?;
                next.columnar_writing = None;
                next.columnar_to = to;
                next.columnar_sealed_to = to;
                next.columnar_holds_to = s.columnar_copying.unwrap_or(s.columnar_holds_to);
                next.columnar_copying = None;
            }
            // What a wake-up does: it comes once the oldest entry has passed the window, compacts what it can, and sets the next.
            Step::CompactOnAWakeUp => {
                let at = s.wake_at?;
                if s.now < at {
                    return None;
                }
                // It stays set until there's something it can take: the snapshot and the copy it waits on are off the answer path.
                let to = self.can_compact_to(s);
                if to == s.compacted_to {
                    return None;
                }
                next.compacted_to = to;
                next.wake_at = self.wake_for(&next, to);
            }
            // A load, which a request can bring at any time, with no wake-up behind it: it compacts what it can. It is a step even when that
            // is nothing, so what it left is read.
            Step::Load => {
                let to = self.can_compact_to(s);
                if !self.has("a_load_compacts") || to == s.compacted_to {
                    return Some(next);
                }
                next.compacted_to = to;
                next.wake_at = self.wake_for(&next, to);
                next.a_load_compacted = true;
            }
            Step::Crash => {
                if s.crashes >= self.size.crashes {
                    return None;
                }
                next.crashes += 1;
                next.snapshot_writing = None;
                next.columnar_writing = None;
                next.snapshot_folding = None;
                next.columnar_copying = None;
                if !self.has("what_is_durable_is_what_a_crash_leaves") {
                    next.snapshot_to = s.snapshot_stored_to;
                }
                if !self.has("what_is_sealed_is_what_a_crash_leaves") {
                    next.columnar_to = s.columnar_sealed_to;
                }
            }
            // A history read through the read authorizer: inside the window it reads the log, and nothing else it can reach holds the move.
            Step::ReadHistory(key) => {
                let inside = s.now < s.truth[key as usize].at + self.size.window;
                if !inside || key >= s.compacted_to || s.history_read_nothing {
                    return None;
                }
                next.history_read_nothing = true;
            }
        }
        Some(next)
    }
}

impl Model for Compaction {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State {
            now: 0,
            truth: vec![],
            compacted_to: 0,
            snapshot_to: 0,
            snapshot_stored_to: 0,
            snapshot_keys: vec![],
            snapshot_writing: None,
            columnar_to: 0,
            columnar_sealed_to: 0,
            columnar_writing: None,
            wake_at: None,
            crashes: 0,
            second_commit_in_the_window: false,
            history_read_nothing: false,
            answered_past_the_window: false,
            taken_as_new: false,
            a_load_left_what_may_go: false,
            a_load_compacted: false,
            snapshot_folding: None,
            snapshot_holds_to: 0,
            columnar_copying: None,
            columnar_holds_to: 0,
        }]
    }

    fn actions(&self, s: &State, steps: &mut Vec<Step>) {
        // A new key, until the size's moves are used. A key committed again past its window is no new move.
        let keys = s.truth.iter().map(|entry| entry.key + 1).max().unwrap_or(0);
        if keys < self.size.moves {
            steps.push(Step::Commit(keys));
        }
        for key in 0..keys {
            steps.push(Step::Repeat(key));
        }
        for position in 0..s.truth.len() as u8 {
            steps.push(Step::ReadHistory(position));
        }
        steps.extend([Step::Tick, Step::BeginSnapshot, Step::FinishSnapshot, Step::BeginColumnar, Step::FinishColumnar, Step::CompactOnAWakeUp, Step::Load, Step::Crash]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut next = self.step(s, step)?;
        if step == Step::Load {
            next.a_load_left_what_may_go |= self.may_go_to(&next) > next.compacted_to;
        }
        Some(next)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        crate::props::all()
    }
}

impl Small for Compaction {
    fn title() -> &'static str {
        "compaction-held-model"
    }

    fn rules() -> &'static [Rule] {
        RULES
    }

    fn at(size: &str, sets: &[(String, u32)], without: Option<&'static str>) -> Option<Self> {
        let base = Size { name: size.into(), moves: 2, window: 2, max_time: 3, crashes: 1 };
        let mut chosen = match size {
            "default" => base,
            "three-moves" => Size { moves: 3, ..base },
            _ => return None,
        };
        for (name, number) in sets {
            let number = u8::try_from(*number).ok()?;
            match name.as_str() {
                "MOVES" => chosen.moves = number,
                "WINDOW" => chosen.window = number,
                "MAX_TIME" => chosen.max_time = number,
                "CRASHES" => chosen.crashes = number,
                _ => return None,
            }
            chosen.name = format!("{} + {name}={number}", chosen.name);
        }
        Some(Self { size: chosen, without })
    }

    fn describe(&self) -> String {
        let c = &self.size;
        format!(
            "one actor, size {} (MOVES {}, WINDOW {}, MAX_TIME {}, CRASHES {}){}",
            c.name,
            c.moves,
            c.window,
            c.max_time,
            c.crashes,
            self.without.map_or(String::new(), |rule| format!(", without {rule}")),
        )
    }
}
