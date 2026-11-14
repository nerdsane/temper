//! G-RECHECK in Sync (4.1, 4.9, the replaced SC-5). 4.1's Sync confirms a part it finds at its position,
//! before it tests the epoch. Read over restore(a), a replaced holder's late part is at its position
//! until the next owner's Snap lands, so that test passes for a part no recheck released.
//! Removed: Sync confirms as 4.1 writes it. The receipt names a record the Snap then drops.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    next_owner_took_over: bool,
    next_owner_read_the_create: Option<bool>,
    next_owners_snap_stored: bool,
    create_stored: bool,
    receipt_answered: bool,
}
impl State {
    fn restore_holds_the_create(&self) -> bool {
        if self.next_owners_snap_stored { self.next_owner_read_the_create == Some(true) } else { self.create_stored }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    CreateIsStored,
    NextOwnerTakesOver,
    NextOwnerReadsTheRestore,
    NextOwnersSnapIsStored,
    SyncFindsThePart,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        use Step::*;
        out.extend([CreateIsStored, NextOwnerTakesOver, NextOwnerReadsTheRestore, NextOwnersSnapIsStored, SyncFindsThePart]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::CreateIsStored if !s.create_stored && !s.next_owners_snap_stored => t.create_stored = true,
            Step::NextOwnerTakesOver if !s.next_owner_took_over => t.next_owner_took_over = true,
            Step::NextOwnerReadsTheRestore if s.next_owner_took_over && s.next_owner_read_the_create.is_none() => t.next_owner_read_the_create = Some(s.create_stored),
            Step::NextOwnersSnapIsStored if s.next_owner_read_the_create.is_some() && !s.next_owners_snap_stored => t.next_owners_snap_stored = true,
            Step::SyncFindsThePart if s.restore_holds_the_create() && !s.receipt_answered && (!self.rule || !s.next_owner_took_over) => t.receipt_answered = true,
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("an_answered_record_is_in_every_later_restore", |_, s: &State| !s.receipt_answered || s.restore_holds_the_create()),
            Property::sometimes("a_receipt_from_sync_survives_a_takeover", |_, s: &State| s.receipt_answered && s.next_owners_snap_stored),
        ]
    }
}
