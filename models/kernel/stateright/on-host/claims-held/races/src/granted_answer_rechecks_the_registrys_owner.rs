//! G-RECHECK on a granted answer (4.9, U-1). The registry's store takes a replaced holder's Claim into
//! its old area, and the next owner's Snap may drop it. So `granted` leaves only if a read of the epoch
//! record, after the Claim is stored, finds the holder's own epoch.
//! Removed: `granted` leaves once the Claim is stored. Two records open with one value.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    next_owner_took_over: bool,
    next_owner_read_the_claim: Option<bool>,
    next_owners_snap_stored: bool,
    claim_for_g_stored: bool,
    granted_to_g: bool,
    g_opened_with_the_value: bool,
    b_opened_with_the_value: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    ClaimForGIsStored,
    NextOwnerTakesOver,
    NextOwnerReadsTheRestore,
    NextOwnersSnapIsStored,
    GrantedLeavesForG,
    GCommitsItsCreate,
    NextOwnerGrantsBAndBCommits,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        use Step::*;
        out.extend([ClaimForGIsStored, NextOwnerTakesOver, NextOwnerReadsTheRestore, NextOwnersSnapIsStored, GrantedLeavesForG, GCommitsItsCreate, NextOwnerGrantsBAndBCommits]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::ClaimForGIsStored if !s.claim_for_g_stored && !s.next_owners_snap_stored => t.claim_for_g_stored = true,
            Step::NextOwnerTakesOver if !s.next_owner_took_over => t.next_owner_took_over = true,
            Step::NextOwnerReadsTheRestore if s.next_owner_took_over && s.next_owner_read_the_claim.is_none() => t.next_owner_read_the_claim = Some(s.claim_for_g_stored),
            Step::NextOwnersSnapIsStored if s.next_owner_read_the_claim.is_some() && !s.next_owners_snap_stored => t.next_owners_snap_stored = true,
            Step::GrantedLeavesForG if s.claim_for_g_stored && !s.granted_to_g && (!self.rule || !s.next_owner_took_over) => t.granted_to_g = true,
            Step::GCommitsItsCreate if s.granted_to_g && !s.g_opened_with_the_value => t.g_opened_with_the_value = true,
            Step::NextOwnerGrantsBAndBCommits if s.next_owners_snap_stored && s.next_owner_read_the_claim == Some(false) && !s.b_opened_with_the_value => t.b_opened_with_the_value = true,
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("at_most_one_record_holds_the_value", |_, s: &State| !(s.g_opened_with_the_value && s.b_opened_with_the_value)),
            Property::sometimes("a_rechecked_claim_survives_a_takeover", |_, s: &State| s.g_opened_with_the_value && s.next_owner_read_the_claim == Some(true)),
            Property::sometimes("a_snap_drops_a_claim_no_one_was_told_of_and_b_commits", |_, s: &State| s.claim_for_g_stored && s.b_opened_with_the_value),
        ]
    }
}
