//! G-ACK (4.1, 4.9): a reply leaves only once its write is in the store, not when the local
//! database has it. Removed: the reply leaves after the handler's local commit.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    written_locally: bool,
    stored: bool,
    answered: bool,
    crashed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    HandlerCommitsLocally,
    Upload,
    Reply,
    Crash,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::HandlerCommitsLocally, Step::Upload, Step::Reply, Step::Crash]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::HandlerCommitsLocally if !s.written_locally && !s.crashed => t.written_locally = true,
            Step::Upload if s.written_locally && !s.stored && !s.crashed => t.stored = true,
            Step::Reply if !s.answered && !s.crashed && (if self.rule { s.stored } else { s.written_locally }) => t.answered = true,
            Step::Crash if !s.crashed => t.crashed = true,
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("an_answered_commit_survives_a_crash", |_, s: &State| !(s.answered && s.crashed && !s.stored)),
            Property::sometimes("an_answered_commit_outlives_its_node", |_, s: &State| s.answered && s.crashed),
        ]
    }
}
