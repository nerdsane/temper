//! G-WAKE (4.2), OPEN-2: an idle actor unloads with its node still its holder, and the host keeps
//! its timer row, so an unloaded actor's timer still fires (S-WORK-03). Removed: unloading drops
//! the row, as firing only loaded actors' timers would.

use crate::harness::at_rest;
use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Hash, PartialEq)]
pub struct State {
    loaded: bool,
    due_time_reached: bool,
    timer_set: bool,
    fired: bool,
    fired_after_an_unload: bool,
    was_unloaded: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Unload,
    Tick,
    LoadWhenDue,
    HostDelivers,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State { loaded: true, due_time_reached: false, timer_set: true, fired: false, fired_after_an_unload: false, was_unloaded: false }]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::Unload, Step::Tick, Step::LoadWhenDue, Step::HostDelivers]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::Unload if s.loaded && !s.fired && !s.was_unloaded => {
                t.loaded = false;
                t.was_unloaded = true;
                t.timer_set = self.rule;
            }
            Step::Tick if !s.due_time_reached => t.due_time_reached = true,
            Step::LoadWhenDue if !s.loaded && s.timer_set && s.due_time_reached => t.loaded = true,
            Step::HostDelivers if s.loaded && s.timer_set && s.due_time_reached && !s.fired => {
                t.fired = true;
                t.fired_after_an_unload = s.was_unloaded;
            }
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("at_rest_no_arming_is_live", |m: &Race, s: &State| s.fired || !at_rest(m, s)),
            Property::sometimes("an_unloaded_actors_timer_fires", |_, s: &State| s.fired_after_an_unload),
        ]
    }
}
