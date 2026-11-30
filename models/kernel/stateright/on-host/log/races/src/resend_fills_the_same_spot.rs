//! G-POS (4.1, 4.9), and G-SETTLE's resend: every copy of a write names one spot, and the store
//! takes it only at its next spot, so a resend fills that spot at most once.
//! Removed: the store takes every copy that arrives.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    sent: bool,
    commits_stored: u8,
    a_copy_was_refused: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    SendWrite,
    StoreReceivesACopy,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::SendWrite, Step::StoreReceivesACopy]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::SendWrite if !s.sent => t.sent = true,
            Step::StoreReceivesACopy if s.sent && s.commits_stored < 2 && !s.a_copy_was_refused => {
                if self.rule && s.commits_stored == 1 {
                    t.a_copy_was_refused = true;
                } else {
                    t.commits_stored += 1;
                }
            }
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("one_commit_per_key", |_, s: &State| s.commits_stored <= 1),
            Property::sometimes("a_second_copy_arrives_and_is_refused", |_, s: &State| s.a_copy_was_refused),
        ]
    }
}
