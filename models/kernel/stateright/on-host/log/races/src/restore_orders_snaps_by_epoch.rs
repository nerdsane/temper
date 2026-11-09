//! restore(a), 4.9: of the areas that start with a `Snap`, a restore takes the highest epoch's,
//! whatever order they reached the store in. With no fence at the store a replaced owner's
//! `Snap` can land after its successor's. Removed: the `Snap` that landed last wins.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    epoch_3_snap_stored: bool,
    epoch_3_answered_a_commit: bool,
    late_epoch_2_snap_stored: bool,
    epoch_2_landed_last: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Epoch3StoresSnap,
    Epoch3Commits,
    LateEpoch2SnapLands,
}

impl Race {
    fn restore_is_epoch_3(&self, s: &State) -> bool {
        s.epoch_3_snap_stored && (self.rule || !s.epoch_2_landed_last)
    }
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::Epoch3StoresSnap, Step::Epoch3Commits, Step::LateEpoch2SnapLands]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::Epoch3StoresSnap if !s.epoch_3_snap_stored => t.epoch_3_snap_stored = true,
            Step::Epoch3Commits if s.epoch_3_snap_stored && !s.epoch_3_answered_a_commit => t.epoch_3_answered_a_commit = true,
            Step::LateEpoch2SnapLands if !s.late_epoch_2_snap_stored => {
                t.late_epoch_2_snap_stored = true;
                t.epoch_2_landed_last = s.epoch_3_snap_stored;
            }
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("an_answered_commit_is_in_every_later_restore", |m: &Race, s: &State| !s.epoch_3_answered_a_commit || m.restore_is_epoch_3(s)),
            Property::sometimes("a_late_snap_lands_after_an_answer", |_, s: &State| s.epoch_3_answered_a_commit && s.epoch_2_landed_last),
        ]
    }
}
