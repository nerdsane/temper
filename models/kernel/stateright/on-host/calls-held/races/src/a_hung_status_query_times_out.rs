//! K-4 (calls-held), QueryTimeout (4.6), S-DOOR-12: "a query that fails, leaves the outcome unknown
//! and the resend goes ahead with the same key", L-5. A call whose attempt ended unknown waits for
//! its status query before it resends (G-QUERY). A destination's status query can stop answering
//! for good; QueryTimeout, which "the clock decides only when", ends the wait, and the resend goes.
//! Removed: no QueryTimeout, and the call waits for an answer that never comes.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    asked: bool,
    hung: bool,
    query_ended: bool,
    resent: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Query,
    StatusQueryHangs,
    AnswerStatus,
    QueryTimeout,
    Resend,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::Query, Step::StatusQueryHangs, Step::AnswerStatus, Step::QueryTimeout, Step::Resend]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        let waiting = s.asked && !s.query_ended;
        match step {
            Step::Query if !s.asked => t.asked = true,
            Step::StatusQueryHangs if waiting && !s.hung => t.hung = true,
            Step::AnswerStatus if waiting && !s.hung => t.query_ended = true,
            Step::QueryTimeout if waiting && self.rule => t.query_ended = true,
            Step::Resend if s.query_ended && !s.resent => t.resent = true, // G-QUERY
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("at_rest_the_call_has_gone_on", |model: &Race, s: &State| !at_rest(model, s) || s.resent),
            Property::sometimes("a_hung_query_times_out_and_the_resend_goes", |_, s: &State| s.hung && s.resent),
        ]
    }
}

/// No step can change the state (5.3's quiescence).
fn at_rest(model: &Race, state: &State) -> bool {
    let mut steps = vec![];
    model.actions(state, &mut steps);
    steps.into_iter().all(|step| model.next_state(state, step).is_none())
}
