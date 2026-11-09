//! Finding 1's second route, G-FP in GotClaim's taken branch (4.4, S-2(f)). A fresh holder took a retry
//! while its own create was still on the wire. The create lands, the slot is bound to this actor, and
//! the view is fresh when `taken` arrives, so G-FRESH lets it through. The repeat test answers the
//! first receipt. Removed: GotClaim answers `held by a` to a key its view now holds.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    create_on_the_wire: bool,
    holder_forgot_its_part: bool,
    attempt_for_the_retry: bool,
    create_landed: bool,
    view_holds_the_create: bool,
    slot_bound_to_this_actor: bool,
    taken_answer_on_the_wire: bool,
    answered_held_by: bool,
    answered_receipt: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    StageTheCreate,
    SlotIsClearedWhileThePartIsOnTheWire,
    TakeTheRetry,
    CreateLands,
    Sync,
    RegistryBindsTheSlot,
    RegistryAnswersTaken,
    TakeTheAnswer,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        use Step::*;
        out.extend([StageTheCreate, SlotIsClearedWhileThePartIsOnTheWire, TakeTheRetry, CreateLands, Sync, RegistryBindsTheSlot, RegistryAnswersTaken, TakeTheAnswer]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        let answered = s.answered_held_by || s.answered_receipt;
        match step {
            Step::StageTheCreate if !s.create_on_the_wire => t.create_on_the_wire = true,
            Step::SlotIsClearedWhileThePartIsOnTheWire if s.create_on_the_wire && !s.holder_forgot_its_part => t.holder_forgot_its_part = true,
            Step::TakeTheRetry if s.holder_forgot_its_part && !s.view_holds_the_create && !s.attempt_for_the_retry => t.attempt_for_the_retry = true,
            Step::CreateLands if s.create_on_the_wire && !s.create_landed => t.create_landed = true,
            Step::Sync if s.create_landed && !s.view_holds_the_create => t.view_holds_the_create = true,
            Step::RegistryBindsTheSlot if s.create_landed && !s.slot_bound_to_this_actor => t.slot_bound_to_this_actor = true,
            Step::RegistryAnswersTaken if s.attempt_for_the_retry && s.slot_bound_to_this_actor && !s.taken_answer_on_the_wire => t.taken_answer_on_the_wire = true,
            Step::TakeTheAnswer if s.taken_answer_on_the_wire && s.view_holds_the_create && !answered => {
                if self.rule { t.answered_receipt = true } else { t.answered_held_by = true }
            }
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("no_held_by_answer_to_a_key_in_the_log", |_, s: &State| !(s.answered_held_by && s.create_landed)),
            Property::sometimes("a_fresh_holder_gives_the_repeat_its_first_receipt", |_, s: &State| s.answered_receipt),
        ]
    }
}
