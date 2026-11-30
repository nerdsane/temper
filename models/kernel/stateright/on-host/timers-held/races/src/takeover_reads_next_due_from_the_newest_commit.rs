//! OPEN-5, Recover: a node that takes over reads its next due time from the newest commit. The old
//! node's timer row died with it. Removed: the new holder reads `next` from an older commit,
//! as an index caught up only to the last snapshot would, and a due arming there has no row.

use crate::harness::at_rest;
use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

/// The restored list, oldest first: Arm(due 1) with next 1, Fire of it with no next, Arm(due 2)
/// with next 2.
const NEXT_IN_EACH_COMMIT: [Option<i8>; 3] = [Some(1), None, Some(2)];

#[derive(Clone, Debug, Hash, PartialEq)]
pub struct State {
    clock: i8,
    took_over: bool,
    timer: Option<i8>,
    fired: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Tick,
    NewHolderTakesOver,
    HostDelivers,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State { clock: 0, took_over: false, timer: None, fired: false }]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::Tick, Step::NewHolderTakesOver, Step::HostDelivers]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::Tick if s.clock < 2 => t.clock += 1,
            Step::NewHolderTakesOver if !s.took_over => {
                t.took_over = true;
                t.timer = NEXT_IN_EACH_COMMIT[if self.rule { 2 } else { 1 }];
            }
            Step::HostDelivers if !s.fired && s.timer.is_some_and(|row| s.clock >= row) => {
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
            Property::sometimes("the_new_holder_fires_at_the_next_due_time", |_, s: &State| s.fired && s.clock == 2),
        ]
    }
}
