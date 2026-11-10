//! G-LIVE (4.2, SC-4): a fire needs its arming live in the fold, with no help from dedup. The host
//! delivers a timer at least once, so a second delivery can come after the first one's commit.
//! Removed: the handler fires whatever the delivery names.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Hash, PartialEq)]
pub struct State {
    arming_live: bool,
    fires: u8,
    a_repeat_found_nothing: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    HostDelivers,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State { arming_live: true, fires: 0, a_repeat_found_nothing: false }]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.push(Step::HostDelivers);
    }

    fn next_state(&self, s: &State, _: Step) -> Option<State> {
        let mut t = s.clone();
        if s.arming_live || (!self.rule && s.fires < 2) {
            t.fires += 1;
            t.arming_live = false;
        } else if !s.a_repeat_found_nothing {
            t.a_repeat_found_nothing = true;
        } else {
            return None;
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("each_arming_fires_at_most_once", |_, s: &State| s.fires <= 1),
            Property::sometimes("a_repeated_delivery_finds_nothing", |_, s: &State| s.a_repeat_found_nothing),
        ]
    }
}
