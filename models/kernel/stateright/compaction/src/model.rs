//! One actor's log. A snapshot covers a prefix of it and, when it's durable, holds the dedup index. A columnar copy, one sealed object for
//! a period, holds a prefix too, written off the answer path. Compaction removes the entries behind both. Time passes, so entries outlast
//! the window that history reads and dedup share. A holder can crash at any point and a later one reads what's durable. S-LOG-10's route is
//! a proof, which `checks/77-proof-on-host-keeps-compaction` runs: this model's job is the order among the steps that proof takes as given,
//! and the columnar copy and the window, which that proof has no word for.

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
    /// How far a durable snapshot covers.
    pub snapshot_to: u8,
    /// The dedup index a durable snapshot holds: the keys it covers.
    pub snapshot_keys: Vec<(u8, u8)>,
    /// A snapshot being written, off the answer path.
    pub snapshot_writing: Option<u8>,
    /// How far the columnar copy holds.
    pub columnar_to: u8,
    pub columnar_writing: Option<u8>,
    /// A wake-up set for when the oldest entry passes the window.
    pub wake_at: Option<u8>,
    pub crashes: u8,
    /// Ghost: a repeat within the window was taken as new.
    pub second_commit_in_the_window: bool,
    /// Ghost: a history read within the window found nothing, and from where it would have read.
    pub history_read_nothing: bool,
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
    CompactOnALoad,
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
];

impl Compaction {
    pub fn has(&self, rule: &str) -> bool {
        self.without != Some(rule)
    }

    /// The key's first receipt, if the actor can still find it: in the log past its latest snapshot, which is what a start reads, or
    /// the index that snapshot holds.
    pub fn answers_repeat(&self, s: &State, key: u8) -> Option<u8> {
        let from = s.snapshot_to.max(s.compacted_to) as usize;
        let in_tail = s.truth.iter().enumerate().skip(from).find(|(_, entry)| entry.key == key).map(|(i, _)| i as u8);
        let in_index = s.snapshot_keys.iter().find(|(k, _)| *k == key).map(|(_, position)| *position);
        let found = if self.has("a_snapshot_keeps_the_dedup_index") { in_tail.or(in_index) } else { in_tail };
        let window = if self.has("one_window_for_dedup_and_history") { self.size.window } else { self.size.window.saturating_sub(1) };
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
            snapshot_keys: vec![],
            snapshot_writing: None,
            columnar_to: 0,
            columnar_writing: None,
            wake_at: None,
            crashes: 0,
            second_commit_in_the_window: false,
            history_read_nothing: false,
        }]
    }

    fn actions(&self, s: &State, steps: &mut Vec<Step>) {
        if s.truth.len() < self.size.moves as usize {
            steps.push(Step::Commit(s.truth.len() as u8));
        }
        for key in 0..s.truth.len() as u8 {
            steps.push(Step::Repeat(key));
            steps.push(Step::ReadHistory(key));
        }
        steps.extend([Step::Tick, Step::BeginSnapshot, Step::FinishSnapshot, Step::BeginColumnar, Step::FinishColumnar, Step::CompactOnAWakeUp, Step::CompactOnALoad, Step::Crash]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut next = s.clone();
        match step {
            Step::Commit(key) => {
                next.truth.push(Entry { key, at: s.now });
                if s.wake_at.is_none() {
                    next.wake_at = self.wake_for(&next, s.compacted_to);
                }
            }
            // A repeat inside the window that the actor no longer finds would commit again.
            Step::Repeat(key) => {
                let at = s.truth[key as usize].at;
                let inside = s.now < at + self.size.window;
                if !inside || self.answers_repeat(s, key).is_some() || s.second_commit_in_the_window {
                    return None;
                }
                next.second_commit_in_the_window = true;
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
                if !self.has("what_is_durable_is_what_a_crash_leaves") {
                    next.snapshot_to = s.truth.len() as u8;
                }
            }
            Step::FinishSnapshot => {
                let to = s.snapshot_writing?;
                next.snapshot_writing = None;
                next.snapshot_to = to;
                next.snapshot_keys = (0..to).map(|i| (s.truth[i as usize].key, i)).collect();
            }
            Step::BeginColumnar => {
                if s.columnar_writing.is_some() || s.truth.len() as u8 == s.columnar_to {
                    return None;
                }
                next.columnar_writing = Some(s.truth.len() as u8);
            }
            Step::FinishColumnar => {
                let to = s.columnar_writing?;
                next.columnar_writing = None;
                next.columnar_to = to;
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
            // A load, which a request can bring at any time, does the same with no wake-up behind it.
            Step::CompactOnALoad => {
                let to = self.can_compact_to(s);
                if to == s.compacted_to {
                    return None;
                }
                next.compacted_to = to;
                next.wake_at = self.wake_for(&next, to);
            }
            Step::Crash => {
                if s.crashes >= self.size.crashes {
                    return None;
                }
                next.crashes += 1;
                next.snapshot_writing = None;
                next.columnar_writing = None;
                if !self.has("what_is_durable_is_what_a_crash_leaves") {
                    next.snapshot_to = s.snapshot_keys.len() as u8;
                }
            }
            // A history read through the read door: inside the window it reads the log, and nothing else it can reach holds the move.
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

    fn properties(&self) -> Vec<Property<Self>> {
        crate::props::all()
    }
}

impl Small for Compaction {
    fn title() -> &'static str {
        "compaction-model"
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
