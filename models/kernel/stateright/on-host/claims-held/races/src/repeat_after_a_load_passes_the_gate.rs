//! Finding 7 on the main case, G-RECHECK on a repeat (4.2, 4.9, the replaced SC-5). Load has no epoch
//! check. With a fence at the store a replaced holder's view held only confirmed records, so its answers
//! were true. With a fence at the reply a load can hold a stored record no recheck released, which the next
//! owner's Snap drops, so a repeat's answer must pass the recheck too.
//! Removed: Request answers a repeat from the view, with no read of the epoch record.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    second_owner_took_over: bool,
    second_owners_create_landed: bool,
    third_owner_took_over: bool,
    third_owner_read_the_create: Option<bool>, // what its Recover read
    third_owners_snap_stored: bool,
    replaced_holders_view_holds_the_create: bool,
    replaced_holder_answered_the_repeat: bool,
    third_owner_answered_the_repeat: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    SecondOwnerTakesOver,
    SecondOwnersCreateLands,
    ThirdOwnerTakesOver,
    ThirdOwnerReadsTheRestore,
    ThirdOwnersSnapIsStored,
    ReplacedHolderLoads,
    ReplacedHolderAnswersTheRepeat,
    ThirdOwnerAnswersTheRepeat,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        use Step::*;
        out.extend([SecondOwnerTakesOver, SecondOwnersCreateLands, ThirdOwnerTakesOver, ThirdOwnerReadsTheRestore, ThirdOwnersSnapIsStored, ReplacedHolderLoads, ReplacedHolderAnswersTheRepeat, ThirdOwnerAnswersTheRepeat]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::SecondOwnerTakesOver if !s.second_owner_took_over => t.second_owner_took_over = true,
            Step::SecondOwnersCreateLands if s.second_owner_took_over && !s.second_owners_create_landed && !s.third_owners_snap_stored => t.second_owners_create_landed = true,
            Step::ThirdOwnerTakesOver if s.second_owner_took_over && !s.third_owner_took_over => t.third_owner_took_over = true,
            Step::ThirdOwnerReadsTheRestore if s.third_owner_took_over && s.third_owner_read_the_create.is_none() => t.third_owner_read_the_create = Some(s.second_owners_create_landed),
            Step::ThirdOwnersSnapIsStored if s.third_owner_read_the_create.is_some() && !s.third_owners_snap_stored => t.third_owners_snap_stored = true,
            Step::ReplacedHolderLoads if s.second_owners_create_landed && !s.third_owners_snap_stored && !s.replaced_holders_view_holds_the_create => t.replaced_holders_view_holds_the_create = true,
            Step::ReplacedHolderAnswersTheRepeat if s.replaced_holders_view_holds_the_create && !self.rule && !s.replaced_holder_answered_the_repeat => t.replaced_holder_answered_the_repeat = true,
            Step::ThirdOwnerAnswersTheRepeat if s.third_owners_snap_stored && s.third_owner_read_the_create == Some(true) && !s.third_owner_answered_the_repeat => t.third_owner_answered_the_repeat = true,
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("an_answered_record_is_in_every_later_restore", |_, s: &State| !(s.replaced_holder_answered_the_repeat && s.third_owners_snap_stored && s.third_owner_read_the_create == Some(false))),
            Property::sometimes("a_replaced_holders_load_holds_a_record_no_one_was_told_of", |_, s: &State| s.replaced_holders_view_holds_the_create),
            Property::sometimes("the_current_owner_answers_the_repeat", |_, s: &State| s.third_owner_answered_the_repeat),
        ]
    }
}
