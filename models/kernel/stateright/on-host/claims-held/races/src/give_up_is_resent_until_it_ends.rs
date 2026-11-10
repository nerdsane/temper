//! Finding 8, MSG_SEND (2.2, 4.3, L-9). A Close's GiveUp is a message the kernel makes, so it has no app
//! to resend it. The kernel's holder sends it again until its outcome is journaled.
//! Removed: the kernel sends it once, at its confirm (the other design's rule).

use crate::harness::at_rest;
use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    close_committed: bool,
    give_up_on_the_wire: bool,
    give_up_was_lost: bool,
    value_is_free: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    CloseCommits,
    GiveUpIsLost,
    Deliver,
    RegistryApplies,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::CloseCommits, Step::GiveUpIsLost, Step::Deliver, Step::RegistryApplies]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::CloseCommits if !s.close_committed => {
                t.close_committed = true;
                t.give_up_on_the_wire = true;
            }
            Step::GiveUpIsLost if s.give_up_on_the_wire && !s.give_up_was_lost => {
                t.give_up_on_the_wire = false;
                t.give_up_was_lost = true;
            }
            Step::Deliver if self.rule && s.close_committed && !s.give_up_on_the_wire && !s.value_is_free => t.give_up_on_the_wire = true,
            Step::RegistryApplies if s.give_up_on_the_wire && !s.value_is_free => t.value_is_free = true,
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("at_rest_a_given_up_value_is_free", |race: &Race, s: &State| !s.close_committed || s.value_is_free || !at_rest(race, s)),
            Property::sometimes("a_lost_give_up_still_frees_the_value", |_, s: &State| s.give_up_was_lost && s.value_is_free),
        ]
    }
}
