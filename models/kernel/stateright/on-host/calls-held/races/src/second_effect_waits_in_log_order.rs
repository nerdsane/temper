//! Finding F3, X-3 (S-WORK-07's "a second effect waiting as a durable intent in log order"). With
//! two Call moves committed on one record, the first in the log starts first. Protocol 4.6 has
//! only G-ONE, one in flight, so this rule is SPEC's and not yet in the protocol's steps.
//! Removed: as 4.6 is written, Begin takes any idle call.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq)]
pub enum Call {
    Waiting,
    InFlight,
    Ended,
}

#[derive(Clone, Debug, Hash, PartialEq)]
pub struct State {
    calls: [Call; 2],
    later_call_started_first: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Begin(usize),
    End(usize),
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State { calls: [Call::Waiting; 2], later_call_started_first: false }]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::Begin(0), Step::Begin(1), Step::End(0), Step::End(1)]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        let one_in_flight = s.calls.contains(&Call::InFlight); // G-ONE
        match step {
            Step::Begin(call) if s.calls[call] == Call::Waiting && !one_in_flight => {
                let earlier_waits = s.calls[..call].contains(&Call::Waiting);
                if self.rule && earlier_waits { return None; }
                t.calls[call] = Call::InFlight;
                t.later_call_started_first |= earlier_waits;
            }
            Step::End(call) if s.calls[call] == Call::InFlight => t.calls[call] = Call::Ended,
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("effects_of_a_record_start_in_log_order", |_, s: &State| !s.later_call_started_first),
            Property::sometimes("both_effects_end", |_, s: &State| s.calls == [Call::Ended; 2]),
        ]
    }
}
