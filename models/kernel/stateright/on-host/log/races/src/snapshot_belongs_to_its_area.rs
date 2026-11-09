//! Section 4.7 under FENCE's second value. 3.3 keeps one `snapPos` and `snapState` per actor and
//! 4.7 lets any holder raise them. With no fence at the store a replaced holder still can, and
//! its view can be longer than its successor's. So a cached snapshot belongs to its own area,
//! and a restore reads only the snapshot of the area it takes. Removed: one slot per actor.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

/// The replaced holder's area holds two late writes that no one answered. The new owner's area
/// holds its `Snap` and one answered commit.
#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    /// The one slot: its position, and whether its state holds the answered commit.
    slot: Option<(u8, bool)>,
    new_owners_snapshot: bool,
    replaced_holder_tried_a_snapshot: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    NewOwnerTakesASnapshot,
    ReplacedHolderTakesASnapshot,
}

impl Race {
    fn load_holds_the_answered_commit(&self, s: &State) -> bool {
        self.rule || s.slot.is_none_or(|(_, holds)| holds)
    }
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::NewOwnerTakesASnapshot, Step::ReplacedHolderTakesASnapshot]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        let slot_is_below = |j: u8| s.slot.is_none_or(|(at, _)| at < j); // 4.7's guard, store.snapPos[a] < j
        match step {
            Step::NewOwnerTakesASnapshot if !s.new_owners_snapshot => {
                t.new_owners_snapshot = true;
                if self.rule || slot_is_below(1) {
                    t.slot = Some((1, true));
                }
            }
            Step::ReplacedHolderTakesASnapshot if !s.replaced_holder_tried_a_snapshot => {
                t.replaced_holder_tried_a_snapshot = true;
                if !self.rule && slot_is_below(2) {
                    t.slot = Some((2, false));
                }
            }
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("an_answered_commit_is_in_every_load", |m: &Race, s: &State| m.load_holds_the_answered_commit(s)),
            Property::sometimes("a_replaced_holder_takes_a_snapshot_after_the_new_owner", |_, s: &State| {
                s.replaced_holder_tried_a_snapshot && s.new_owners_snapshot
            }),
        ]
    }
}
