//! Section 4.7: a snapshot keeps the dedup index with the rest of the state, so a repeat after a
//! load from it still meets its key (SC-3). Removed: the snapshot holds the records' state only.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    commits: u8,
    index_has_the_key: bool,
    snapshot_has_the_key: Option<bool>,
    loaded_from_the_snapshot: bool,
    repeat_answered_from_the_snapshot: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Request,
    TakeSnapshot,
    LoadFromTheSnapshot,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::Request, Step::TakeSnapshot, Step::LoadFromTheSnapshot]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::Request if s.index_has_the_key => {
                if !s.loaded_from_the_snapshot || s.repeat_answered_from_the_snapshot {
                    return None;
                }
                t.repeat_answered_from_the_snapshot = true;
            }
            Step::Request if s.commits < 2 => {
                t.commits += 1;
                t.index_has_the_key = true;
            }
            Step::TakeSnapshot if s.commits > 0 && s.snapshot_has_the_key.is_none() => t.snapshot_has_the_key = Some(self.rule),
            Step::LoadFromTheSnapshot if s.snapshot_has_the_key.is_some() && !s.loaded_from_the_snapshot => {
                t.loaded_from_the_snapshot = true;
                t.index_has_the_key = s.snapshot_has_the_key == Some(true);
            }
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("one_commit_per_key", |_, s: &State| s.commits <= 1),
            Property::sometimes("a_repeat_is_answered_after_a_load_from_a_snapshot", |_, s: &State| s.repeat_answered_from_the_snapshot),
        ]
    }
}
