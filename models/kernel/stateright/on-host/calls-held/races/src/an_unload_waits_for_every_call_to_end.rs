//! K-3 (calls-held), OPEN-2 for calls (4.2), S-DOOR-12: "Every outside effect a committed move asks
//! for reaches the egress adapter at least once". A holder that journaled a start holds its go-ahead in memory
//! until it sends. Unload then Load waits until every call in its view has ended, so that go-ahead is
//! not lost. Removed: the actor reloads with the call started, the go-ahead goes with its memory, and
//! the holder, finding a start it neither began nor sent, journals unknown, final at an at-most-once
//! destination, with nothing ever sent and no takeover between (X-4).

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    /// The holder's memory: the go-ahead of the journaled start.
    go_ahead: bool,
    started: bool,
    sent: bool,
    ended_unknown: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    BeginIsConfirmed,
    SendCall,
    Reload,
    EndCallUnknown,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::BeginIsConfirmed, Step::SendCall, Step::Reload, Step::EndCallUnknown]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        let call_has_ended = s.ended_unknown;
        match step {
            Step::BeginIsConfirmed if !s.started => (t.started, t.go_ahead) = (true, true),
            Step::SendCall if s.go_ahead => (t.go_ahead, t.sent) = (false, true),
            // the reload loses the node's memory; with the rule it waits for the call to end
            Step::Reload if s.started && s.go_ahead && (!self.rule || call_has_ended) => t.go_ahead = false,
            // 4.6's EndCall evidence for unknown: sent with no answer, or neither began nor sent here
            Step::EndCallUnknown if s.started && !s.ended_unknown && !s.go_ahead => t.ended_unknown = true,
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("an_unknown_end_with_no_takeover_follows_a_send", |_, s: &State| !s.ended_unknown || s.sent),
            Property::sometimes("a_sent_call_ends_unknown", |_, s: &State| s.ended_unknown && s.sent),
        ]
    }
}
