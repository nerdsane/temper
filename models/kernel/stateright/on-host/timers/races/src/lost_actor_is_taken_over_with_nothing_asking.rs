//! TAKEOVER = WhenOwnerLost (2.2), A-2, the seam's last fact: a lost node's actors with pending
//! work are taken over with nothing else asking. Removed: a takeover waits for a request, as
//! WhenNextNeeded does, and a timer on an idle actor waits for one that never comes.

use crate::harness::at_rest;
use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Hash, PartialEq)]
pub struct State {
    owner_lost: bool,
    new_holder: bool,
    due_time_reached: bool,
    fired: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    OwnerIsLost,
    TakeOver,
    Tick,
    HostDelivers,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State { owner_lost: false, new_holder: false, due_time_reached: false, fired: false }]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::OwnerIsLost, Step::TakeOver, Step::Tick, Step::HostDelivers]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::OwnerIsLost if !s.owner_lost && !s.fired => t.owner_lost = true,
            Step::TakeOver if self.rule && s.owner_lost && !s.new_holder => t.new_holder = true,
            Step::Tick if !s.due_time_reached => t.due_time_reached = true,
            Step::HostDelivers if s.due_time_reached && !s.fired && (!s.owner_lost || s.new_holder) => t.fired = true,
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("at_rest_no_arming_is_live", |m: &Race, s: &State| s.fired || !at_rest(m, s)),
            Property::sometimes("a_lost_nodes_timer_fires", |_, s: &State| s.fired && s.new_holder),
        ]
    }
}
