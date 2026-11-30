//! G-LIVE (4.2, SC-4) against Cancel: a delivery the host picked up before the cancel can arrive
//! after it, and finds its arming gone. Removed: the handler fires what the delivery names.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Hash, PartialEq)]
pub struct State {
    arming_live: bool,
    cancelled: bool,
    fired: bool,
    fired_after_the_cancel: bool,
    late_delivery_found_nothing: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    ClientCancels,
    HostDelivers,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State { arming_live: true, cancelled: false, fired: false, fired_after_the_cancel: false, late_delivery_found_nothing: false }]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::ClientCancels, Step::HostDelivers]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::ClientCancels if s.arming_live => {
                t.arming_live = false;
                t.cancelled = true;
            }
            Step::HostDelivers if s.arming_live || (!self.rule && s.cancelled && !s.fired) => {
                t.fired = true;
                t.arming_live = false;
                t.fired_after_the_cancel = s.cancelled;
            }
            Step::HostDelivers if s.cancelled && !s.late_delivery_found_nothing => t.late_delivery_found_nothing = true,
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("a_cancelled_arming_never_fires", |_, s: &State| !s.fired_after_the_cancel),
            Property::sometimes("a_late_delivery_finds_its_arming_cancelled", |_, s: &State| s.late_delivery_found_nothing),
        ]
    }
}
