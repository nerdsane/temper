//! R-23's reading, Query's guard, E-4 (S-WORK-07, S-DOOR-12, S-IR-04). A destination may declare
//! both a status query and at most once. At most once wins: the query is not asked, the unknown
//! is final, and nothing is resent.
//! Removed: the query is asked there, and a query that does not say done lets a resend go ahead.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    requests: u8,
    ended_unknown_for_good: bool,
    waiting_for_the_query: bool,
    query_said_not_done: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    SendTheAttempt,
    EndCallUnknown,
    QueryAnswersNotDone,
    Resend,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::SendTheAttempt, Step::EndCallUnknown, Step::QueryAnswersNotDone, Step::Resend]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::SendTheAttempt if s.requests == 0 => t.requests = 1,
            Step::EndCallUnknown if s.requests == 1 && !s.ended_unknown_for_good && !s.waiting_for_the_query => {
                if self.rule { t.ended_unknown_for_good = true } else { t.waiting_for_the_query = true }
            }
            Step::QueryAnswersNotDone if s.waiting_for_the_query && !s.query_said_not_done => t.query_said_not_done = true,
            Step::Resend if s.query_said_not_done && s.requests == 1 => t.requests = 2,
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("an_at_most_once_destination_gets_at_most_one_request", |_, s: &State| s.requests <= 1),
            Property::sometimes("the_unknown_is_final", |_, s: &State| s.ended_unknown_for_good),
        ]
    }
}
