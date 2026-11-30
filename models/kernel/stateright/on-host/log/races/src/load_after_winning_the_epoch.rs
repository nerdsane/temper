//! Acquire, then Recover (4.1), G-LOAD: a new owner reads the store only after it has won the
//! epoch. Then any write its load missed came too late for its holder's recheck to pass.
//! Removed: the new owner reads first and takes the epoch after.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    new_owner_loaded: Option<bool>,
    epoch_moved_on: bool,
    write_stored: bool,
    answered: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    NewOwnerLoads,
    NewOwnerWinsTheEpoch,
    StoreWrite,
    ReplyAfterRecheck,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::NewOwnerLoads, Step::NewOwnerWinsTheEpoch, Step::StoreWrite, Step::ReplyAfterRecheck]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::NewOwnerLoads if s.new_owner_loaded.is_none() && (s.epoch_moved_on || !self.rule) => t.new_owner_loaded = Some(s.write_stored),
            Step::NewOwnerWinsTheEpoch if !s.epoch_moved_on => t.epoch_moved_on = true,
            Step::StoreWrite if !s.write_stored => t.write_stored = true,
            Step::ReplyAfterRecheck if s.write_stored && !s.answered && !s.epoch_moved_on => t.answered = true,
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("an_answered_commit_is_in_the_next_owners_load", |_, s: &State| {
                !(s.answered && s.epoch_moved_on && s.new_owner_loaded == Some(false))
            }),
            Property::sometimes("a_takeover_loads_an_answered_commit", |_, s: &State| s.answered && s.new_owner_loaded == Some(true)),
        ]
    }
}
