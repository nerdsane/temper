//! Finding 11, positions under FENCE's second value (4.1, 4.9). stage names a part's position by the
//! view's length, 4.9's StoreReceive takes a part when its position is its area's length, and 4.9 says a
//! restored list's positions are positions in that list. With a restored list of 2 records the new owner's
//! area holds its Snap, length 1, and its next part is at position 2 of the list. The rule: an area's next
//! place is the Snap's list length plus the area's records after the Snap.
//! Removed: the words read as they are. The part never lands, and the holder never answers.

use crate::harness::at_rest;
use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

const RESTORED_LIST: u8 = 2;

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    area_length: u8,
    part_on_the_wire: bool,
    part_landed: bool,
    answered: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    NewOwnerStoresItsSnap,
    HolderStagesARecord,
    StoreTakesThePart,
    HolderAnswers,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::NewOwnerStoresItsSnap, Step::HolderStagesARecord, Step::StoreTakesThePart, Step::HolderAnswers]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        let part_position = RESTORED_LIST; // the view's length
        let next_place = if self.rule { RESTORED_LIST + s.area_length.saturating_sub(1) } else { s.area_length };
        match step {
            Step::NewOwnerStoresItsSnap if s.area_length == 0 => t.area_length = 1,
            Step::HolderStagesARecord if s.area_length == 1 && !s.part_on_the_wire => t.part_on_the_wire = true,
            Step::StoreTakesThePart if s.part_on_the_wire && !s.part_landed && part_position == next_place => {
                t.part_landed = true;
                t.area_length += 1;
            }
            Step::HolderAnswers if s.part_landed && !s.answered => t.answered = true,
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("at_rest_a_staged_record_is_answered", |race: &Race, s: &State| !s.part_on_the_wire || s.answered || !at_rest(race, s)),
            Property::sometimes("a_record_lands_after_a_restored_list", |_, s: &State| s.answered),
        ]
    }
}
