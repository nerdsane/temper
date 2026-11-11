//! 3.2's `next`, OPEN-5: every commit stores the actor's next due time after it and sets the row to
//! it, a fire's commit too. Removed: a fire's commit clears the row, as a timer that is only
//! set by an arm would, and the second arming waits for good.

use crate::harness::at_rest;
use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

const DUE: [i8; 2] = [1, 2];

#[derive(Clone, Debug, Hash, PartialEq)]
pub struct State {
    clock: i8,
    live: [bool; 2],
    timer: Option<i8>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Tick,
    HostDeliversAndFires(usize),
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State { clock: 0, live: [true, true], timer: Some(1) }]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::Tick, Step::HostDeliversAndFires(0), Step::HostDeliversAndFires(1)]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::Tick if s.clock < 2 => t.clock += 1,
            Step::HostDeliversAndFires(j) if s.live[j] && s.clock >= DUE[j] && s.timer.is_some_and(|row| s.clock >= row) => {
                t.live[j] = false;
                let next = (0..2).filter(|&i| t.live[i]).map(|i| DUE[i]).min();
                t.timer = if self.rule { next } else { None };
            }
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("at_rest_no_arming_is_live", |m: &Race, s: &State| s.live == [false, false] || !at_rest(m, s)),
            Property::sometimes("both_armings_fire", |_, s: &State| s.live == [false, false]),
        ]
    }
}
