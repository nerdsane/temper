//! G-RECHECK (4.9), the fence at the reply: a reply leaves only if the node reads the epoch
//! record after its write is stored and finds its own epoch. A store that accepts every epoch
//! makes this the whole fence: the read comes after the write and before any takeover, so the
//! next owner's load, which comes after the takeover, finds the write.
//! Removed: the node reads the epoch record before it stores the write.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    owner_checked_before_the_store: bool,
    write_stored: bool,
    answered: bool,
    epoch_moved_on: bool,
    new_owner_loaded: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    CheckOwnerBeforeTheStore,
    StoreWrite,
    Reply,
    NewOwnerWinsTheEpoch,
    NewOwnerLoads,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::CheckOwnerBeforeTheStore, Step::StoreWrite, Step::Reply, Step::NewOwnerWinsTheEpoch, Step::NewOwnerLoads]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::CheckOwnerBeforeTheStore if !self.rule && !s.epoch_moved_on && !s.write_stored => t.owner_checked_before_the_store = true,
            Step::StoreWrite if !s.write_stored => t.write_stored = true,
            Step::Reply if !s.answered && s.write_stored && (if self.rule { !s.epoch_moved_on } else { s.owner_checked_before_the_store }) => t.answered = true,
            Step::NewOwnerWinsTheEpoch if !s.epoch_moved_on => t.epoch_moved_on = true,
            Step::NewOwnerLoads if s.epoch_moved_on && s.new_owner_loaded.is_none() => t.new_owner_loaded = Some(s.write_stored),
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("an_answered_commit_is_in_the_next_owners_load", |_, s: &State| !(s.answered && s.new_owner_loaded == Some(false))),
            Property::sometimes("an_answered_commit_is_in_the_next_owners_load_after_a_takeover", |_, s: &State| s.answered && s.new_owner_loaded == Some(true)),
            Property::sometimes("a_stored_write_finds_its_holder_replaced", |_, s: &State| s.write_stored && s.epoch_moved_on && !s.answered),
        ]
    }
}
