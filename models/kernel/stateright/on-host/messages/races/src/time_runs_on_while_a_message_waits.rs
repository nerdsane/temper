//! F-M2, 2.1's bound on Tick: time runs to MAX_TIME + max(LEASE, MSG_BOUND) + 4 * SKEW, and further
//! while a pending message has now < m.at + MSG_BOUND + 3 * SKEW. A message can commit after
//! MAX_TIME (recoverTail restages a found Send with its own clock), and EndUnknown must still come.
//! Removed: time stops at the first bound, and that message stays pending for good. L-4 as
//! quiescence. Here MAX_TIME is 0, MSG_BOUND 1, LEASE 1 and SKEW 0.

use crate::harness::at_rest;
use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

const FIRST_BOUND: i8 = 1;
const MSG_BOUND: i8 = 1;

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    now: i8,
    committed_at: Option<i8>,
    ended: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Tick,
    NewHolderRestagesAFoundSend,
    EndUnknown,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::Tick, Step::NewHolderRestagesAFoundSend, Step::EndUnknown]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        let a_message_waits = s.committed_at.is_some_and(|at| !s.ended && s.now < at + MSG_BOUND);
        match step {
            Step::Tick if s.now < FIRST_BOUND || (self.rule && a_message_waits) => t.now += 1,
            Step::NewHolderRestagesAFoundSend if s.committed_at.is_none() => t.committed_at = Some(s.now),
            Step::EndUnknown if !s.ended && s.committed_at.is_some_and(|at| s.now >= at + MSG_BOUND) => t.ended = true,
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("at_rest_every_committed_message_has_ended", |race: &Race, s: &State| !at_rest(race, s) || s.committed_at.is_none() || s.ended),
            Property::sometimes("a_message_committed_at_the_last_first_bound_time_ends", |_, s: &State| s.ended && s.committed_at == Some(FIRST_BOUND)),
        ]
    }
}
