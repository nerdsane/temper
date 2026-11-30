//! F-M1, G-CP in Receive, M-5: a message from a commit under cp 1 waits at a receiver that has not
//! adopted change 1. Removed: the receiver decides it under cp 0, behind its sender.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

const MESSAGE_CP: u8 = 1;

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    adopted: u8,
    decision_cp: Option<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    ReceiverAdopts,
    Receive,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::ReceiverAdopts, Step::Receive]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::ReceiverAdopts if s.adopted == 0 => t.adopted = 1,
            Step::Receive if s.decision_cp.is_none() && (!self.rule || s.adopted >= MESSAGE_CP) => t.decision_cp = Some(s.adopted),
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("every_decision_is_at_or_after_its_senders_position", |_, s: &State| s.decision_cp.is_none_or(|cp| cp >= MESSAGE_CP)),
            Property::sometimes("a_message_from_cp_1_is_decided", |_, s: &State| s.decision_cp.is_some()),
        ]
    }
}
