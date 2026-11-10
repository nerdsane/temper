//! R-7, G-BEGIN, E-4, D29-2b (4.6). Only the node that journaled a start sends that attempt, once.
//! A new holder that finds a start with no end journals it unknown, so an at-most-once
//! destination gets at most one request, whichever of them goes first.
//! Removed: a new holder sends the attempt it found started.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    old_holder_began: bool,
    old_holder_sent: bool,
    new_holder_sent: bool,
    takeover: bool,
    ended_unknown: bool,
    requests: u8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    OldHolderJournalsBegin,
    OldHolderSends,
    Takeover,
    NewHolderSendsWhatItFound,
    NewHolderJournalsUnknown,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::OldHolderJournalsBegin, Step::OldHolderSends, Step::Takeover, Step::NewHolderSendsWhatItFound, Step::NewHolderJournalsUnknown]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::OldHolderJournalsBegin if !s.takeover && !s.old_holder_began => t.old_holder_began = true,
            Step::OldHolderSends if s.old_holder_began && !s.old_holder_sent => {
                t.old_holder_sent = true;
                t.requests += 1;
            }
            Step::Takeover if s.old_holder_began && !s.takeover => t.takeover = true,
            Step::NewHolderSendsWhatItFound if !self.rule && s.takeover && !s.new_holder_sent && !s.ended_unknown => {
                t.new_holder_sent = true;
                t.requests += 1;
            }
            Step::NewHolderJournalsUnknown if s.takeover && !s.ended_unknown => t.ended_unknown = true,
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("an_at_most_once_destination_gets_at_most_one_request", |_, s: &State| s.requests <= 1),
            Property::sometimes("the_replaced_holder_sends_after_the_call_ended_unknown", |_, s: &State| s.ended_unknown && s.old_holder_sent),
        ]
    }
}
