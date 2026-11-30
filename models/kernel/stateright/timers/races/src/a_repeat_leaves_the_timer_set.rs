//! The seam's at-least-once: a repeat of an earlier row can arrive after a replace moved the arming.
//! The handler finds nothing due and leaves the current row alone. Removed: every delivery
//! clears the row, the repeat clears the new one, and the new arming waits for good.

use crate::harness::at_rest;
use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Hash, PartialEq)]
pub struct State {
    clock: i8,
    arming_due: i8,
    timer: Option<i8>,
    fired: bool,
    a_repeat_found_nothing: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Tick,
    ClientReplaces,
    HostRepeatsTheOldRow,
    HostDeliversTheRow,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State { clock: 0, arming_due: 1, timer: Some(1), fired: false, a_repeat_found_nothing: false }]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::Tick, Step::ClientReplaces, Step::HostRepeatsTheOldRow, Step::HostDeliversTheRow]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::Tick if s.clock < 2 => t.clock += 1,
            Step::ClientReplaces if s.arming_due == 1 && !s.fired => {
                t.arming_due = 2;
                t.timer = Some(2);
            }
            Step::HostRepeatsTheOldRow if s.clock >= 1 && s.arming_due == 2 && s.clock < s.arming_due && !s.fired && !s.a_repeat_found_nothing => {
                t.a_repeat_found_nothing = true;
                if !self.rule {
                    t.timer = None;
                }
            }
            Step::HostDeliversTheRow if !s.fired && s.timer.is_some_and(|row| s.clock >= row) && s.clock >= s.arming_due => {
                t.fired = true;
                t.timer = None;
            }
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("at_rest_no_arming_is_live", |m: &Race, s: &State| s.fired || !at_rest(m, s)),
            Property::sometimes("a_repeat_finds_nothing_and_the_arming_still_fires", |_, s: &State| s.a_repeat_found_nothing && s.fired),
        ]
    }
}
