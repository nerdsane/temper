//! S-MODULE-11's digest, D29-5. A replayed request whose digest differs from the journaled one ends
//! the run failed with nothing sent. A function may differ, say after a bad build, and the
//! journal is what catches it.
//! Removed: the kernel does not compare, and sends the differing request under the journaled key.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq)]
pub enum Request {
    TheOneJournaled,
    ADifferentOne,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    run_failed: bool,
    sent: Option<Request>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    ReplayAsks(Request),
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::ReplayAsks(Request::TheOneJournaled), Step::ReplayAsks(Request::ADifferentOne)]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let Step::ReplayAsks(request) = step;
        if s.run_failed || s.sent.is_some() { return None; }
        let mut t = s.clone();
        if self.rule && request != Request::TheOneJournaled { t.run_failed = true } else { t.sent = Some(request) }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("no_request_differs_from_its_journal", |_, s: &State| s.sent != Some(Request::ADifferentOne)),
            Property::sometimes("a_replay_sends_the_journaled_request", |_, s: &State| s.sent == Some(Request::TheOneJournaled)),
            Property::sometimes("a_differing_request_ends_the_run_failed", |_, s: &State| s.run_failed),
        ]
    }
}
