//! Finding F2, R-23, E-6, D29-2c (3.2's End, 4.6). At a destination with a status query that is not
//! at most once, an unknown End on the last attempt leaves the call waiting for that attempt's
//! query. Done journals Settle; anything else lets Begin journal Unsettled, which ends it unknown.
//! Removed: End folds the last attempt's unknown to a final unknown, as the text said before R-23.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq)]
pub enum Call {
    LastAttemptStarted,
    WaitsForItsQuery,
    Answered,
    Unknown,
}

#[derive(Clone, Debug, Hash, PartialEq)]
pub struct State {
    call: Call,
    query_asked: bool,
    query_ended: bool,
    destination_performed_it: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    DestinationPerforms,
    EndCallUnknown,
    Query,
    GotStatusDone,
    QueryTimesOut,
    BeginJournalsUnsettled,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State { call: Call::LastAttemptStarted, query_asked: false, query_ended: false, destination_performed_it: false }]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::DestinationPerforms, Step::EndCallUnknown, Step::Query, Step::GotStatusDone, Step::QueryTimesOut, Step::BeginJournalsUnsettled]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::DestinationPerforms if !s.destination_performed_it => t.destination_performed_it = true,
            Step::EndCallUnknown if s.call == Call::LastAttemptStarted => t.call = if self.rule { Call::WaitsForItsQuery } else { Call::Unknown },
            Step::Query if s.call == Call::WaitsForItsQuery && !s.query_asked => t.query_asked = true,
            Step::GotStatusDone if s.call == Call::WaitsForItsQuery && s.query_asked && s.destination_performed_it => t.call = Call::Answered,
            Step::QueryTimesOut if s.call == Call::WaitsForItsQuery && s.query_asked && !s.query_ended => t.query_ended = true,
            Step::BeginJournalsUnsettled if s.call == Call::WaitsForItsQuery && s.query_ended => t.call = Call::Unknown,
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("an_unknown_outcome_is_put_to_the_query_before_it_ends_the_call", |_, s: &State| s.call != Call::Unknown || s.query_asked),
            Property::sometimes("a_last_unknown_ends_answered", |_, s: &State| s.call == Call::Answered),
            Property::sometimes("a_last_unknown_ends_unknown", |_, s: &State| s.call == Call::Unknown),
        ]
    }
}
