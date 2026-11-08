//! G-DEDUP (3.2, S-4): the new holder's dedup index comes from what it restored, so a repeat of
//! a key committed under an earlier epoch meets it. Removed: the index holds only this
//! holder's own commits, as an index kept in memory would.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    commits: u8,
    index_has_the_key: bool,
    taken_over: bool,
    repeat_got_its_first_receipt: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Request,
    Takeover,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::Request, Step::Takeover]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::Request if s.index_has_the_key && !s.repeat_got_its_first_receipt => t.repeat_got_its_first_receipt = s.taken_over,
            Step::Request if !s.index_has_the_key && s.commits < 2 => {
                t.commits += 1;
                t.index_has_the_key = true;
            }
            Step::Takeover if !s.taken_over => {
                t.taken_over = true;
                t.index_has_the_key = self.rule && s.commits > 0;
            }
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("one_commit_per_key", |_, s: &State| s.commits <= 1),
            Property::sometimes("a_repeat_after_a_takeover_gets_its_first_receipt", |_, s: &State| s.repeat_got_its_first_receipt),
        ]
    }
}
