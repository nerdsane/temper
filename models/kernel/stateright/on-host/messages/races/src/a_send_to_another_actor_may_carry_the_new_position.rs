//! F-M1, 3.1 and 3.2's `allowed`: change 1 removes only b's intent to itself, so a Send to another
//! actor can still commit under the new position. That is what gives G-CP a message to check.
//! Removed: every Send needs v < 1, so no message ever carries cp 1 and G-CP has nothing to do.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    change_committed: bool,
    holder_adopted: bool,
    send_refused: bool,
    send_committed_under_cp_1: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    ChangeCommits,
    HolderAdopts,
    ClientAsksForASendToAnotherActor,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::ChangeCommits, Step::HolderAdopts, Step::ClientAsksForASendToAnotherActor]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::ChangeCommits if !s.change_committed => t.change_committed = true,
            Step::HolderAdopts if s.change_committed && !s.holder_adopted => t.holder_adopted = true,
            Step::ClientAsksForASendToAnotherActor if s.holder_adopted && !s.send_refused && !s.send_committed_under_cp_1 => {
                if self.rule {
                    t.send_committed_under_cp_1 = true;
                } else {
                    t.send_refused = true;
                }
            }
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("a_change_refuses_only_bs_intent_to_itself", |_, s: &State| !s.send_refused),
            Property::sometimes("a_message_carries_cp_1", |_, s: &State| s.send_committed_under_cp_1),
        ]
    }
}
