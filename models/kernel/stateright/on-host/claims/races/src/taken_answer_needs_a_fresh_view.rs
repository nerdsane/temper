//! Finding 1, G-FRESH in GotClaim's taken branch (4.4, S-2(f)). A replaced holder takes a retry and
//! claims again while the next holder commits the create, so the holder actor answers `taken` naming
//! the claiming actor itself. G-FRESH stops the replaced holder from passing that on.
//! Removed: GotClaim answers `held by a` from whatever view it has.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    next_holder_took_over: bool,
    old_holder_has_an_attempt: bool,
    create_committed: bool,
    slot_bound_to_this_actor: bool,
    taken_answer_on_the_wire: bool,
    answered_held_by: bool,
    answered_receipt: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    NextHolderTakesOver,
    OldHolderTakesTheRetry,
    NextHolderCommitsTheCreate,
    RegistryBindsTheSlot,
    RegistryAnswersTaken,
    OldHolderTakesTheAnswer,
    NextHolderAnswersTheRetry,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        use Step::*;
        out.extend([NextHolderTakesOver, OldHolderTakesTheRetry, NextHolderCommitsTheCreate, RegistryBindsTheSlot, RegistryAnswersTaken, OldHolderTakesTheAnswer, NextHolderAnswersTheRetry]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        let view_is_fresh = !s.next_holder_took_over; // G-FRESH
        match step {
            Step::NextHolderTakesOver if !s.next_holder_took_over => t.next_holder_took_over = true,
            Step::OldHolderTakesTheRetry if !s.old_holder_has_an_attempt => t.old_holder_has_an_attempt = true,
            Step::NextHolderCommitsTheCreate if s.next_holder_took_over && !s.create_committed => t.create_committed = true,
            Step::RegistryBindsTheSlot if s.create_committed && !s.slot_bound_to_this_actor => t.slot_bound_to_this_actor = true,
            Step::RegistryAnswersTaken if s.old_holder_has_an_attempt && s.slot_bound_to_this_actor && !s.taken_answer_on_the_wire => t.taken_answer_on_the_wire = true,
            Step::OldHolderTakesTheAnswer if s.taken_answer_on_the_wire && !s.answered_held_by && (view_is_fresh || !self.rule) => t.answered_held_by = true,
            Step::NextHolderAnswersTheRetry if s.create_committed && !s.answered_receipt => t.answered_receipt = true,
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("no_held_by_answer_to_a_key_in_the_log", |_, s: &State| !(s.answered_held_by && s.create_committed)),
            Property::sometimes("a_replaced_holder_holds_a_taken_answer_naming_its_own_actor", |_, s: &State| s.taken_answer_on_the_wire && s.next_holder_took_over),
            Property::sometimes("the_retry_gets_its_first_receipt", |_, s: &State| s.answered_receipt),
        ]
    }
}
