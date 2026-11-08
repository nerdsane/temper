//! G-SNAPCOVER across areas (4.7 under FENCE's second value): an earlier epoch's area may be
//! deleted only behind a later owner's stored `Snap`. Winning the epoch is not enough, since that
//! owner can fail before its `Snap`. Removed: the area is deleted once the epoch has moved on.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

/// Epoch 1's area holds an answered commit.
#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    epoch_moved_on: bool,
    new_owner_loaded: bool,
    new_snap_stored: bool,
    old_area_deleted: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    NewOwnerWinsTheEpoch,
    NewOwnerLoads,
    NewOwnerStoresSnap,
    DeleteTheOldArea,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::NewOwnerWinsTheEpoch, Step::NewOwnerLoads, Step::NewOwnerStoresSnap, Step::DeleteTheOldArea]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::NewOwnerWinsTheEpoch if !s.epoch_moved_on => t.epoch_moved_on = true,
            Step::NewOwnerLoads if s.epoch_moved_on && !s.new_owner_loaded && !s.old_area_deleted => t.new_owner_loaded = true,
            Step::NewOwnerStoresSnap if s.new_owner_loaded && !s.new_snap_stored => t.new_snap_stored = true,
            Step::DeleteTheOldArea if !s.old_area_deleted && (if self.rule { s.new_snap_stored } else { s.epoch_moved_on }) => t.old_area_deleted = true,
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("an_answered_commit_is_in_every_later_restore", |_, s: &State| !s.old_area_deleted || s.new_snap_stored),
            Property::sometimes("the_old_area_goes_behind_a_stored_snap", |_, s: &State| s.old_area_deleted),
        ]
    }
}
