//! FIRE_FAILS = JournaledToDeclaredPath (2.2, 4.2): a fire whose action is refused still commits,
//! with outcome `refused`, and consumes its arming. Removed: a refused fire commits nothing,
//! so the row stays due, every delivery does nothing, and the arming never ends.

use crate::harness::at_rest;
use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Hash, PartialEq)]
pub struct State {
    record_open: bool,
    due_time_reached: bool,
    arming_live: bool,
    refused_fire_journaled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    ClientCloses,
    Tick,
    HostDelivers,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State { record_open: true, due_time_reached: false, arming_live: true, refused_fire_journaled: false }]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::ClientCloses, Step::Tick, Step::HostDelivers]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::ClientCloses if s.record_open => t.record_open = false,
            Step::Tick if !s.due_time_reached => t.due_time_reached = true,
            Step::HostDelivers if s.due_time_reached && s.arming_live => {
                if s.record_open {
                    t.arming_live = false;
                } else if self.rule {
                    t.arming_live = false;
                    t.refused_fire_journaled = true;
                } else {
                    return None;
                }
            }
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("at_rest_no_arming_is_live", |m: &Race, s: &State| !s.arming_live || !at_rest(m, s)),
            Property::sometimes("a_refused_fire_is_journaled", |_, s: &State| s.refused_fire_journaled),
        ]
    }
}
