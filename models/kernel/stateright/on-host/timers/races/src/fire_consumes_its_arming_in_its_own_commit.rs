//! TIMER_FIRE's row (2.2), the seam's all-or-nothing: a `Fire` consumes its arming in its own
//! commit. Removed: a later commit consumes it, and the delivery that comes first fires again.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Hash, PartialEq)]
pub struct State {
    arming_live: bool,
    fires: u8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    HostDelivers,
    ConsumeTheArming,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State { arming_live: true, fires: 0 }]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::HostDelivers, Step::ConsumeTheArming]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::HostDelivers if s.arming_live && s.fires < 2 => {
                t.fires += 1;
                t.arming_live = !self.rule;
            }
            Step::ConsumeTheArming if !self.rule && s.fires > 0 && s.arming_live => t.arming_live = false,
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("each_arming_fires_at_most_once", |_, s: &State| s.fires <= 1),
            Property::sometimes("the_arming_fires", |_, s: &State| s.fires == 1 && !s.arming_live),
        ]
    }
}
