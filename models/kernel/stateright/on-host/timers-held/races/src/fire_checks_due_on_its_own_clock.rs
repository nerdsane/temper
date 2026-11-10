//! G-DUE (4.2, S-5(a)): the handler compares the arming's due time in the fold with its own clock.
//! A delivery says only that some earlier row came due. A replace can move the arming later
//! while a delivery of the old row is on its way. Removed: the handler trusts the delivery.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

const OLD_DUE: i8 = 1;
const NEW_DUE: i8 = 2;

#[derive(Clone, Debug, Hash, PartialEq)]
pub struct State {
    clock: i8,
    due: i8,
    /// The stored time of the fire, if it committed, and the due time it was checked against.
    fire_at: Option<i8>,
    old_row_delivered_and_refused: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Tick,
    ClientReplaces,
    HostDeliversTheOldRow,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State { clock: 0, due: OLD_DUE, fire_at: None, old_row_delivered_and_refused: false }]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::Tick, Step::ClientReplaces, Step::HostDeliversTheOldRow]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::Tick if s.clock < NEW_DUE => t.clock += 1,
            Step::ClientReplaces if s.due == OLD_DUE && s.fire_at.is_none() => t.due = NEW_DUE,
            Step::HostDeliversTheOldRow if s.clock >= OLD_DUE && s.fire_at.is_none() => {
                if !self.rule || s.clock >= s.due {
                    t.fire_at = Some(s.clock);
                } else if !s.old_row_delivered_and_refused {
                    t.old_row_delivered_and_refused = true;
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
            Property::always("a_fire_is_never_early_against_stored_time", |_, s: &State| s.fire_at.is_none_or(|at| at >= s.due)),
            Property::sometimes("a_delivery_of_the_old_row_is_refused_and_the_fire_waits", |_, s: &State| {
                s.old_row_delivered_and_refused && s.fire_at.is_some()
            }),
        ]
    }
}
