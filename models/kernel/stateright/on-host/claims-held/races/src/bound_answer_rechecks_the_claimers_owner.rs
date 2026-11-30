//! G-RECHECK on a bound answer (4.4, 4.9, L-6, U-1). A handler can run on a replaced holder, and its view
//! can hold its own create before a Recheck. That create can be dropped by the next owner's Snap, so
//! AnswerCheck's `bound`, which sends no write of its own, must pass the recheck too.
//! Removed: `bound` leaves from the view. The value is bound for good to a record no restore holds.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    create_stored: bool,
    view_holds_the_create: bool,
    next_owner_took_over: bool,
    next_owner_read_the_create: Option<bool>,
    next_owners_snap_stored: bool,
    bound_answer_on_the_wire: bool,
    registry_bound: bool,
}
impl State {
    fn restore_holds_the_create(&self) -> bool {
        if self.next_owners_snap_stored { self.next_owner_read_the_create == Some(true) } else { self.create_stored }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    CreateIsStored,
    ViewTakesTheCreate,
    NextOwnerTakesOver,
    NextOwnerReadsTheRestore,
    NextOwnersSnapIsStored,
    BoundLeaves,
    RegistryBinds,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        use Step::*;
        out.extend([CreateIsStored, ViewTakesTheCreate, NextOwnerTakesOver, NextOwnerReadsTheRestore, NextOwnersSnapIsStored, BoundLeaves, RegistryBinds]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::CreateIsStored if !s.create_stored && !s.next_owners_snap_stored => t.create_stored = true,
            Step::ViewTakesTheCreate if s.create_stored && !s.view_holds_the_create => t.view_holds_the_create = true,
            Step::NextOwnerTakesOver if !s.next_owner_took_over => t.next_owner_took_over = true,
            Step::NextOwnerReadsTheRestore if s.next_owner_took_over && s.next_owner_read_the_create.is_none() => t.next_owner_read_the_create = Some(s.create_stored),
            Step::NextOwnersSnapIsStored if s.next_owner_read_the_create.is_some() && !s.next_owners_snap_stored => t.next_owners_snap_stored = true,
            Step::BoundLeaves if s.view_holds_the_create && !s.bound_answer_on_the_wire && (!self.rule || !s.next_owner_took_over) => t.bound_answer_on_the_wire = true,
            Step::RegistryBinds if s.bound_answer_on_the_wire && !s.registry_bound => t.registry_bound = true,
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("a_bound_claim_is_carried_by_a_record_in_the_restore", |_, s: &State| !s.registry_bound || s.restore_holds_the_create()),
            Property::sometimes("a_binding_survives_a_takeover", |_, s: &State| s.registry_bound && s.next_owners_snap_stored),
        ]
    }
}
