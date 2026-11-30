//! F-M5, R-8, way (a), L-4: each message's bound runs from its own commit, and G-ORDER holds the next
//! message behind an earlier one's outcome. So a message can pass its bound without ever being
//! sent, and EndUnknown must end it all the same.
//! Removed: EndUnknown only for a message that was sent. The held one stays pending for good.

use crate::harness::at_rest;
use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

const MSG_BOUND: u8 = 1;

/// Two messages from b to one receiver, committed at time 0. A copy may be sent only before the bound.
#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    now: u8,
    sent: [bool; 2],
    ended: [bool; 2],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Tick,
    Deliver(usize),
    EndUnknown(usize),
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.push(Step::Tick);
        for message in 0..2 {
            out.extend([Step::Deliver(message), Step::EndUnknown(message)]);
        }
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::Tick if s.now < MSG_BOUND => t.now += 1,
            // G-ORDER: the next message waits for the earlier one's outcome
            Step::Deliver(m) if !s.sent[m] && s.now < MSG_BOUND && (m == 0 || s.ended[0]) => t.sent[m] = true,
            Step::EndUnknown(m) if !s.ended[m] && s.now >= MSG_BOUND && (self.rule || s.sent[m]) => t.ended[m] = true,
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("at_rest_every_message_has_ended", |race: &Race, s: &State| !at_rest(race, s) || (s.ended[0] && s.ended[1])),
            Property::sometimes("a_message_ends_unknown_unsent_behind_one_that_was_sent", |_, s: &State| s.sent[0] && !s.sent[1] && s.ended[1]),
        ]
    }
}
