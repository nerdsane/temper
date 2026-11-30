//! Decision 29's fifth rule, D29-5 (S-MODULE-11's planted defect): code that calls out is deterministic
//! given its journal. A function reads its stored inputs and the replies handed back to it.
//! Removed: the function reads something else too, here how many times it has been started, the
//! way code reads a clock or a random number, so its second run differs from its first.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    starts: u8,
    journaled_request: Option<u8>,
    request_asked_on_replay: Option<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    FreshInstanceReachesItsCall,
}

impl Race {
    /// The request the function makes on its start number `start`.
    fn request(&self, start: u8) -> u8 {
        if self.rule { 1 } else { start }
    }
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.push(Step::FreshInstanceReachesItsCall);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        let Step::FreshInstanceReachesItsCall = step;
        if s.starts >= 2 { return None; }
        t.starts += 1;
        let request = self.request(t.starts);
        if s.journaled_request.is_none() { t.journaled_request = Some(request) } else { t.request_asked_on_replay = Some(request) }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("a_replay_asks_what_the_journal_holds", |_, s: &State| {
                s.request_asked_on_replay.is_none() || s.request_asked_on_replay == s.journaled_request
            }),
            Property::sometimes("a_function_is_replayed", |_, s: &State| s.request_asked_on_replay.is_some()),
        ]
    }
}
