//! Finding 10, S-3 ViewsAreConfirmed over restore(a) (4.2, 5.2). Load reads whatever the restore is now.
//! With a fence at the reply that can be a stored record no recheck released, which the next owner's Snap
//! then drops, so a replaced holder's view stops being a prefix of the restore. The rule here is a
//! candidate, not the protocol: Load reads the epoch record, and a replaced holder stops holding.
//! Removed: the protocol as written, where only the recheck on answers keeps such a view from misleading.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    next_owner_took_over: bool,
    next_owners_create_stored: bool,
    third_owner_took_over: bool,
    third_owner_read_the_create: Option<bool>,
    third_owners_snap_stored: bool,
    replaced_holder_is_a_holder: bool,
    replaced_holders_view_holds_the_create: bool,
    replaced_holder_stopped: bool,
}
impl State {
    fn restore_holds_the_create(&self) -> bool {
        if self.third_owners_snap_stored { self.third_owner_read_the_create == Some(true) } else { self.next_owners_create_stored }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    NextOwnerTakesOver,
    NextOwnersCreateIsStored,
    ThirdOwnerTakesOver,
    ThirdOwnerReadsTheRestore,
    ThirdOwnersSnapIsStored,
    ReplacedHolderLoads,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State { replaced_holder_is_a_holder: true, ..State::default() }]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        use Step::*;
        out.extend([NextOwnerTakesOver, NextOwnersCreateIsStored, ThirdOwnerTakesOver, ThirdOwnerReadsTheRestore, ThirdOwnersSnapIsStored, ReplacedHolderLoads]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::NextOwnerTakesOver if !s.next_owner_took_over => t.next_owner_took_over = true,
            Step::NextOwnersCreateIsStored if s.next_owner_took_over && !s.next_owners_create_stored && !s.third_owners_snap_stored => t.next_owners_create_stored = true,
            Step::ThirdOwnerTakesOver if s.next_owner_took_over && !s.third_owner_took_over => t.third_owner_took_over = true,
            Step::ThirdOwnerReadsTheRestore if s.third_owner_took_over && s.third_owner_read_the_create.is_none() => t.third_owner_read_the_create = Some(s.next_owners_create_stored),
            Step::ThirdOwnersSnapIsStored if s.third_owner_read_the_create.is_some() && !s.third_owners_snap_stored => t.third_owners_snap_stored = true,
            Step::ReplacedHolderLoads if s.replaced_holder_is_a_holder && s.next_owner_took_over && self.rule => {
                t.replaced_holder_is_a_holder = false;
                t.replaced_holder_stopped = true;
            }
            Step::ReplacedHolderLoads if s.replaced_holder_is_a_holder && !s.replaced_holders_view_holds_the_create => t.replaced_holders_view_holds_the_create = s.restore_holds_the_create(),
            _ => return None,
        }
        (t != *s).then_some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("every_holders_view_is_a_prefix_of_the_restore", |_, s: &State| !(s.replaced_holder_is_a_holder && s.replaced_holders_view_holds_the_create) || s.restore_holds_the_create()),
            Property::sometimes("a_load_finds_its_holder_replaced", |_, s: &State| s.replaced_holder_stopped),
            Property::sometimes("a_snap_drops_a_record_no_one_was_told_of", |_, s: &State| s.next_owners_create_stored && s.third_owners_snap_stored && s.third_owner_read_the_create == Some(false)),
        ]
    }
}
