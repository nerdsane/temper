//! The host's first promise: one handler at a time per actor. A handler reads, decides and writes
//! as one, so a key's check (G-DEDUP) sees every commit before it.
//! Removed: two handlers for one key interleave their read and their write.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Copy, Debug, Default, Hash, PartialEq)]
pub enum Handler {
    #[default]
    NotStarted,
    FoundTheKeyAbsent,
    FoundTheKeyPresent,
    Done,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    handlers: [Handler; 2],
    commits: u8,
    repeat_answered: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    HandlerReads(usize),
    HandlerFinishes(usize),
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::HandlerReads(0), Step::HandlerReads(1), Step::HandlerFinishes(0), Step::HandlerFinishes(1)]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::HandlerReads(h) if s.handlers[h] == Handler::NotStarted => {
                let another_is_running = matches!(s.handlers[1 - h], Handler::FoundTheKeyAbsent | Handler::FoundTheKeyPresent);
                if self.rule && another_is_running {
                    return None;
                }
                t.handlers[h] = if s.commits > 0 { Handler::FoundTheKeyPresent } else { Handler::FoundTheKeyAbsent };
            }
            Step::HandlerFinishes(h) => {
                match s.handlers[h] {
                    Handler::FoundTheKeyAbsent => t.commits += 1,
                    Handler::FoundTheKeyPresent => t.repeat_answered = true,
                    _ => return None,
                }
                t.handlers[h] = Handler::Done;
            }
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("one_commit_per_key", |_, s: &State| s.commits <= 1),
            Property::sometimes("the_second_handler_finds_the_key", |_, s: &State| s.repeat_answered),
        ]
    }
}
