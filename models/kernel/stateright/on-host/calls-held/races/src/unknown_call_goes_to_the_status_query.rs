//! Decision 29's second rule, D29-2c, E-6 (S-MODULE-11). An egress call with a start and no end, found
//! by a replay, is journaled unknown and put to the status query before any resend, with the
//! same key. A status query's done settles it, and the function gets unknown.
//! Removed: the replay resends at once, so a destination that performed it performs it again.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq)]
pub enum Call {
    Started,
    EndedUnknown,
    SettledDone,
}

#[derive(Clone, Debug, Hash, PartialEq)]
pub struct State {
    call: Call,
    performed: u8,
    first_request_on_the_wire: bool,
    crashed: bool,
    function_got_unknown: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    DestinationPerformsAndTheReplyIsLost,
    Crash,
    JournalUnknown,
    QueryAnswersDone,
    ResendBeforeAnyQuery,
    FunctionGetsItsReply,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State { call: Call::Started, performed: 0, first_request_on_the_wire: true, crashed: false, function_got_unknown: false }]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::DestinationPerformsAndTheReplyIsLost, Step::Crash, Step::JournalUnknown, Step::QueryAnswersDone, Step::ResendBeforeAnyQuery, Step::FunctionGetsItsReply]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::DestinationPerformsAndTheReplyIsLost if s.first_request_on_the_wire => {
                t.first_request_on_the_wire = false;
                t.performed += 1;
            }
            Step::Crash if !s.crashed => t.crashed = true,
            Step::JournalUnknown if s.crashed && s.call == Call::Started => t.call = Call::EndedUnknown,
            Step::QueryAnswersDone if s.call == Call::EndedUnknown && s.performed >= 1 => t.call = Call::SettledDone,
            Step::ResendBeforeAnyQuery if !self.rule && s.call == Call::EndedUnknown && s.performed == 1 => t.performed = 2,
            Step::FunctionGetsItsReply if s.call == Call::SettledDone && !s.function_got_unknown => t.function_got_unknown = true,
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("a_call_the_query_would_report_done_is_not_performed_again", |_, s: &State| s.performed <= 1),
            Property::sometimes("a_status_done_reaches_the_function_as_unknown", |_, s: &State| s.function_got_unknown),
        ]
    }
}
