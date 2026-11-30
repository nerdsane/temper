//! G-RECHECK on Deliver (4.3, 4.9, M-4, U-1). 4.3 says Deliver has no epoch test, which is safe while a
//! view holds only confirmed commits. With a fence at the reply a replaced holder's view can hold its
//! own Close, which the next owner's Snap drops, so a GiveUp must pass the recheck.
//! Removed: Deliver sends from the view. reg frees a value whose record is still open in the restore.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    close_stored: bool,
    view_holds_the_close: bool,
    next_owner_took_over: bool,
    next_owner_read_the_close: Option<bool>,
    next_owners_snap_stored: bool,
    give_up_on_the_wire: bool,
    value_is_free: bool,
}
impl State {
    fn restore_holds_the_close(&self) -> bool {
        if self.next_owners_snap_stored { self.next_owner_read_the_close == Some(true) } else { self.close_stored }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    CloseIsStored,
    ViewTakesTheClose,
    NextOwnerTakesOver,
    NextOwnerReadsTheRestore,
    NextOwnersSnapIsStored,
    Deliver,
    RegistryApplies,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        use Step::*;
        out.extend([CloseIsStored, ViewTakesTheClose, NextOwnerTakesOver, NextOwnerReadsTheRestore, NextOwnersSnapIsStored, Deliver, RegistryApplies]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::CloseIsStored if !s.close_stored && !s.next_owners_snap_stored => t.close_stored = true,
            Step::ViewTakesTheClose if s.close_stored && !s.view_holds_the_close => t.view_holds_the_close = true,
            Step::NextOwnerTakesOver if !s.next_owner_took_over => t.next_owner_took_over = true,
            Step::NextOwnerReadsTheRestore if s.next_owner_took_over && s.next_owner_read_the_close.is_none() => t.next_owner_read_the_close = Some(s.close_stored),
            Step::NextOwnersSnapIsStored if s.next_owner_read_the_close.is_some() && !s.next_owners_snap_stored => t.next_owners_snap_stored = true,
            Step::Deliver if s.view_holds_the_close && !s.give_up_on_the_wire && (!self.rule || !s.next_owner_took_over) => t.give_up_on_the_wire = true,
            Step::RegistryApplies if s.give_up_on_the_wire && !s.value_is_free => t.value_is_free = true,
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("a_freed_value_belongs_to_a_record_closed_in_the_restore", |_, s: &State| !s.value_is_free || s.restore_holds_the_close()),
            Property::sometimes("a_value_is_freed_and_the_close_survives_a_takeover", |_, s: &State| s.value_is_free && s.next_owners_snap_stored),
        ]
    }
}
