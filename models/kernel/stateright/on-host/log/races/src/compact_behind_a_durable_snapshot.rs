//! G-SNAPCOVER (4.7, SC-6): compaction moves only behind a durable snapshot, so every load gives
//! the state of the whole log. Removed: compaction moves past the snapshot.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

const LOG_LENGTH: u8 = 2;

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    snapshot_at: u8,
    compacted_to: u8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Snapshot(u8),
    Compact(u8),
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        for position in 1..=LOG_LENGTH {
            out.extend([Step::Snapshot(position), Step::Compact(position)]);
        }
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::Snapshot(j) if j > s.snapshot_at => t.snapshot_at = j,
            Step::Compact(j) if j > s.compacted_to && (j <= s.snapshot_at || !self.rule) => t.compacted_to = j,
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("every_load_gives_the_whole_log", |_, s: &State| s.compacted_to <= s.snapshot_at),
            Property::sometimes("a_load_after_a_compaction", |_, s: &State| s.compacted_to > 0),
        ]
    }
}
