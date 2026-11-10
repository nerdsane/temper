//! F-M8, R-14, G-MDEDUP, M-1: two holders of the sender can each send a copy of one confirmed commit
//! (the seam: a copy that passed the check may still leave), and that is safe only because the
//! receiver answers a repeat from its index. Removed: the second copy is decided again.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    replaced_holders_copy_on_wire: bool,
    new_holders_copy_on_wire: bool,
    decisions: u8,
    answered_from_the_index: bool,
    copies_received: u8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    ReplacedHolderSends,
    NewHolderSends,
    ReceiveACopy,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::ReplacedHolderSends, Step::NewHolderSends, Step::ReceiveACopy]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        let copies_sent = s.replaced_holders_copy_on_wire as u8 + s.new_holders_copy_on_wire as u8;
        match step {
            Step::ReplacedHolderSends if !s.replaced_holders_copy_on_wire => t.replaced_holders_copy_on_wire = true,
            Step::NewHolderSends if !s.new_holders_copy_on_wire => t.new_holders_copy_on_wire = true,
            Step::ReceiveACopy if s.copies_received < copies_sent => {
                t.copies_received += 1;
                if s.decisions >= 1 && self.rule {
                    t.answered_from_the_index = true;
                } else {
                    t.decisions += 1;
                }
            }
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("each_message_is_decided_at_most_once", |_, s: &State| s.decisions <= 1),
            Property::sometimes("the_second_copy_is_answered_from_the_index", |_, s: &State| s.answered_from_the_index),
        ]
    }
}
