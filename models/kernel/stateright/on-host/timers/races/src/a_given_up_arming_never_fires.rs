//! The seam's give-up with G-LIVE: the recorded give-up ends the arming in the same commit, so a
//! delivery the host had already picked up finds it gone (SC-4). Removed: the record leaves
//! the arming live, and the late delivery fires an arming the log says was given up.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Hash, PartialEq)]
pub struct State {
    arming_live: bool,
    a_delivery_failed: bool,
    gave_up: bool,
    fired_after_the_give_up: bool,
    late_delivery_found_nothing: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    DeliveryFails,
    HostGivesUp,
    LateDelivery,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State { arming_live: true, a_delivery_failed: false, gave_up: false, fired_after_the_give_up: false, late_delivery_found_nothing: false }]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::DeliveryFails, Step::HostGivesUp, Step::LateDelivery]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::DeliveryFails if !s.a_delivery_failed && !s.gave_up => t.a_delivery_failed = true,
            Step::HostGivesUp if s.a_delivery_failed && !s.gave_up => {
                t.gave_up = true;
                t.arming_live = !self.rule;
            }
            Step::LateDelivery if s.gave_up && s.arming_live => {
                t.arming_live = false;
                t.fired_after_the_give_up = true;
            }
            Step::LateDelivery if s.gave_up && !s.late_delivery_found_nothing && !s.fired_after_the_give_up => t.late_delivery_found_nothing = true,
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("a_given_up_arming_never_fires", |_, s: &State| !s.fired_after_the_give_up),
            Property::sometimes("a_late_delivery_finds_the_arming_given_up", |_, s: &State| s.late_delivery_found_nothing),
        ]
    }
}
