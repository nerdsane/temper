//! F-M7's row of MSG_SEND, G-ORDER, M-2: the kernel holds the next message to a receiver behind the
//! earlier one's outcome, so a lost copy and its resend cannot reorder them.
//! Removed: the other design, each message sent once at its commit's confirm. The wire reorders
//! them. Nothing keeps order, which is what the row leaves out.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

/// Two messages from b to one receiver, committed in order.
#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    sent: [bool; 2],
    decided_in_order: Vec<usize>,
    outcome: [bool; 2],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Send(usize),
    Receive(usize),
    JournalOutcome(usize),
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        for message in 0..2 {
            out.extend([Step::Send(message), Step::Receive(message), Step::JournalOutcome(message)]);
        }
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::Send(m) if !s.sent[m] && (!self.rule || m == 0 || s.outcome[0]) => t.sent[m] = true,
            Step::Receive(m) if s.sent[m] && !s.decided_in_order.contains(&m) => t.decided_in_order.push(m),
            Step::JournalOutcome(m) if s.decided_in_order.contains(&m) && !s.outcome[m] => t.outcome[m] = true,
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("messages_are_decided_in_sender_log_order", |_, s: &State| s.decided_in_order.first() != Some(&1)),
            Property::sometimes("both_messages_are_decided", |_, s: &State| s.decided_in_order.len() == 2),
        ]
    }
}
