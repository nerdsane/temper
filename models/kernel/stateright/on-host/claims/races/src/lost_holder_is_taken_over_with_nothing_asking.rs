//! Finding 4, TAKEOVER (2.2, A-2, L-6). A claim waits at the registry, and only the registry's own
//! AskCheck resumes it. Once its request is gone and its holder is lost, nothing outside asks for the
//! registry, so only a takeover of a lost owner's actors settles the claim.
//! Removed: an actor is taken over only while work for it is on the wire (the other design's rule).

use crate::harness::at_rest;
use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Hash, PartialEq)]
pub struct State {
    claim_request_on_the_wire: bool,
    registry_has_a_holder: bool,
    holder_was_lost: bool,
    slot_claimed: bool,
    check_on_the_wire: bool,
    claim_abandoned: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    ClaimRequestIsLost,
    RegistryHolderIsLost,
    TakeTheRegistryOver,
    AskCheck,
    ClaimerAbandons,
    RegistryReleases,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State { claim_request_on_the_wire: true, registry_has_a_holder: true, holder_was_lost: false, slot_claimed: true, check_on_the_wire: false, claim_abandoned: false }]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        use Step::*;
        out.extend([ClaimRequestIsLost, RegistryHolderIsLost, TakeTheRegistryOver, AskCheck, ClaimerAbandons, RegistryReleases]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::ClaimRequestIsLost if s.claim_request_on_the_wire => t.claim_request_on_the_wire = false,
            Step::RegistryHolderIsLost if s.registry_has_a_holder && !s.holder_was_lost => {
                t.registry_has_a_holder = false;
                t.holder_was_lost = true;
            }
            Step::TakeTheRegistryOver if !s.registry_has_a_holder && (self.rule || s.claim_request_on_the_wire) => t.registry_has_a_holder = true,
            Step::AskCheck if s.registry_has_a_holder && s.slot_claimed && !s.check_on_the_wire => t.check_on_the_wire = true,
            Step::ClaimerAbandons if s.check_on_the_wire && !s.claim_abandoned => t.claim_abandoned = true,
            Step::RegistryReleases if s.registry_has_a_holder && s.claim_abandoned && s.slot_claimed => t.slot_claimed = false,
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("at_rest_no_slot_stays_claimed", |race: &Race, s: &State| !s.slot_claimed || !at_rest(race, s)),
            Property::sometimes("a_takeover_settles_a_claim_nothing_asked_about", |_, s: &State| s.holder_was_lost && !s.claim_request_on_the_wire && !s.slot_claimed),
        ]
    }
}
