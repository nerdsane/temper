//! G-RECHECK on an abandoned answer (4.4, 4.9, U-4). AnswerCheck's Abandon is what makes a release safe:
//! from that position on no record carrying the claim is valid. A replaced holder's Abandon can land in
//! its old area and be dropped by the next owner's Snap. So `abandoned` leaves only after a Recheck.
//! Removed: `abandoned` leaves once the Abandon is stored, and the registry releases a claim whose
//! actor's restore never abandoned it, so a create carrying that claim can still commit.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    abandon_stored: bool,
    next_owner_took_over: bool,
    next_owner_read_the_abandon: Option<bool>,
    next_owners_snap_stored: bool,
    abandoned_answer_on_the_wire: bool,
    registry_released: bool,
}
impl State {
    fn restore_holds_the_abandon(&self) -> bool {
        if self.next_owners_snap_stored { self.next_owner_read_the_abandon == Some(true) } else { self.abandon_stored }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    AbandonIsStored,
    NextOwnerTakesOver,
    NextOwnerReadsTheRestore,
    NextOwnersSnapIsStored,
    AbandonedLeaves,
    RegistryReleases,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        use Step::*;
        out.extend([AbandonIsStored, NextOwnerTakesOver, NextOwnerReadsTheRestore, NextOwnersSnapIsStored, AbandonedLeaves, RegistryReleases]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::AbandonIsStored if !s.abandon_stored && !s.next_owners_snap_stored => t.abandon_stored = true,
            Step::NextOwnerTakesOver if !s.next_owner_took_over => t.next_owner_took_over = true,
            Step::NextOwnerReadsTheRestore if s.next_owner_took_over && s.next_owner_read_the_abandon.is_none() => t.next_owner_read_the_abandon = Some(s.abandon_stored),
            Step::NextOwnersSnapIsStored if s.next_owner_read_the_abandon.is_some() && !s.next_owners_snap_stored => t.next_owners_snap_stored = true,
            Step::AbandonedLeaves if s.abandon_stored && !s.abandoned_answer_on_the_wire && (!self.rule || !s.next_owner_took_over) => t.abandoned_answer_on_the_wire = true,
            Step::RegistryReleases if s.abandoned_answer_on_the_wire && !s.registry_released => t.registry_released = true,
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("a_released_claim_is_abandoned_in_its_actors_restore", |_, s: &State| !s.registry_released || s.restore_holds_the_abandon()),
            Property::sometimes("a_release_after_a_rechecked_abandon_survives_a_takeover", |_, s: &State| s.registry_released && s.next_owners_snap_stored),
        ]
    }
}
