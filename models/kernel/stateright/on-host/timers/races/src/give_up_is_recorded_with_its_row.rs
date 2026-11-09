//! The seam: "a give-up is recorded". The host stops delivering and records why in one commit, so a
//! live arming never loses its timer without a record. Removed: the host clears the row
//! first and records after, and a crash between the two leaves neither.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Hash, PartialEq)]
pub struct State {
    a_delivery_failed: bool,
    timer_set: bool,
    arming_live: bool,
    give_up_recorded: bool,
    host_crashed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    DeliveryFails,
    HostGivesUp,
    HostWritesTheRecord,
    HostCrashes,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State { a_delivery_failed: false, timer_set: true, arming_live: true, give_up_recorded: false, host_crashed: false }]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::DeliveryFails, Step::HostGivesUp, Step::HostWritesTheRecord, Step::HostCrashes]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::DeliveryFails if s.timer_set && !s.a_delivery_failed && !s.host_crashed => t.a_delivery_failed = true,
            Step::HostGivesUp if s.a_delivery_failed && s.timer_set && !s.host_crashed => {
                t.timer_set = false;
                if self.rule {
                    t.give_up_recorded = true;
                    t.arming_live = false;
                }
            }
            Step::HostWritesTheRecord if !self.rule && !s.timer_set && !s.give_up_recorded && !s.host_crashed => {
                t.give_up_recorded = true;
                t.arming_live = false;
            }
            Step::HostCrashes if !s.host_crashed => t.host_crashed = true,
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("a_live_arming_never_loses_its_timer_without_a_record", |_, s: &State| {
                !s.host_crashed || !s.arming_live || s.timer_set || s.give_up_recorded
            }),
            Property::sometimes("a_give_up_is_recorded_and_the_host_then_crashes", |_, s: &State| s.give_up_recorded && s.host_crashed),
        ]
    }
}
