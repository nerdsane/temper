//! restore(a), 4.9: a restore reads the highest epoch's area that starts with a `Snap`, not
//! simply the highest epoch's area. A new owner that failed before it stored its `Snap` must
//! leave no mark. Removed: a restore reads the area of the epoch just before the reader's own.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

/// Epoch 1's area starts with a `Snap` and holds an answered commit. For each area: `None` when
/// no `Snap` was stored, and whether the `Snap` that was stored holds the commit.
#[derive(Clone, Debug, Hash, PartialEq)]
pub struct State {
    epoch: usize,
    area_holds_the_commit: [Option<bool>; 4],
    loaded: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    NextOwnerWinsTheEpoch,
    OwnerLoads,
    OwnerStoresSnap,
}

impl Race {
    fn restore(&self, s: &State) -> bool {
        if self.rule {
            (0..s.epoch).rev().find_map(|e| s.area_holds_the_commit[e]).unwrap_or(false)
        } else {
            s.area_holds_the_commit[s.epoch - 1].unwrap_or(false)
        }
    }
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State { epoch: 1, area_holds_the_commit: [None, Some(true), None, None], loaded: None }]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::NextOwnerWinsTheEpoch, Step::OwnerLoads, Step::OwnerStoresSnap]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::NextOwnerWinsTheEpoch if s.epoch < 3 => {
                t.epoch += 1;
                t.loaded = None;
            }
            Step::OwnerLoads if s.epoch > 1 && s.loaded.is_none() => t.loaded = Some(self.restore(s)),
            Step::OwnerStoresSnap if s.loaded.is_some() && s.area_holds_the_commit[s.epoch].is_none() => t.area_holds_the_commit[s.epoch] = s.loaded,
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("an_answered_commit_is_in_every_load", |_, s: &State| s.loaded != Some(false)),
            Property::sometimes("a_load_after_a_successor_with_no_snap_finds_the_commit", |_, s: &State| {
                s.epoch == 3 && s.area_holds_the_commit[2].is_none() && s.loaded == Some(true)
            }),
        ]
    }
}
