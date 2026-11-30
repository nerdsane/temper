//! F-M6, 3.3, 4.1 Sync's G-ACK, G-SNAPCOVER: a node's part can land with its reply lost, and another
//! holder can then snapshot and compact past it. Sync's test of that position reads the off-path
//! copy, which holds it. Removed: it reads the log, finds nothing there, and takes a stored part for
//! one that lost its place.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    part_landed: bool,
    compacted_past_it: bool,
    confirmed: bool,
    taken_for_lost: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    ThePartLandsAndItsReplyIsLost,
    AnotherHolderSnapshotsAndCompacts,
    Sync,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::ThePartLandsAndItsReplyIsLost, Step::AnotherHolderSnapshotsAndCompacts, Step::Sync]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::ThePartLandsAndItsReplyIsLost if !s.part_landed => t.part_landed = true,
            Step::AnotherHolderSnapshotsAndCompacts if s.part_landed && !s.compacted_past_it => t.compacted_past_it = true,
            Step::Sync if s.part_landed && !s.confirmed && !s.taken_for_lost => {
                if s.compacted_past_it && !self.rule {
                    t.taken_for_lost = true;
                } else {
                    t.confirmed = true;
                }
            }
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("a_stored_part_is_never_taken_for_lost", |_, s: &State| !s.taken_for_lost),
            Property::sometimes("a_part_below_the_compacted_base_is_confirmed", |_, s: &State| s.confirmed && s.compacted_past_it),
        ]
    }
}
