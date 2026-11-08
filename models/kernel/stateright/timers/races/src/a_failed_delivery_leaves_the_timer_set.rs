//! The seam: a timer is delivered at least once while set. A delivery whose handler fails applies
//! nothing, so the row stays set and the host delivers it again. Removed: the host clears
//! the row when it delivers, as a timer delivered at most once would, and the arming waits for good.

use crate::harness::at_rest;
use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Hash, PartialEq)]
pub struct State {
    due_time_reached: bool,
    timer_set: bool,
    arming_live: bool,
    a_delivery_failed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Tick,
    DeliveryFails,
    HostDelivers,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State { due_time_reached: false, timer_set: true, arming_live: true, a_delivery_failed: false }]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::Tick, Step::DeliveryFails, Step::HostDelivers]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::Tick if !s.due_time_reached => t.due_time_reached = true,
            Step::DeliveryFails if s.due_time_reached && s.timer_set && !s.a_delivery_failed => {
                t.a_delivery_failed = true;
                t.timer_set = self.rule;
            }
            Step::HostDelivers if s.due_time_reached && s.timer_set && s.arming_live => {
                t.arming_live = false;
                t.timer_set = false;
            }
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("at_rest_no_arming_is_live", |m: &Race, s: &State| !s.arming_live || !at_rest(m, s)),
            Property::sometimes("a_failed_delivery_is_delivered_again", |_, s: &State| s.a_delivery_failed && !s.arming_live),
        ]
    }
}
