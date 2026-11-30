//! Finding 5, G-DRAIN in Adopt (4.5, R-10, GotClaim's fallback). Adopt drops an older unsent part. The
//! node's slot may hold a newer part already sent, which may still land, so the slot stays. Clearing it
//! makes the node Serving with a view that lacks its own part: a retry takes a new attempt, and GotClaim's
//! fallback, which with WINDOW none should never answer, gives a repeat receipt.
//! Removed: Adopt clears the slot whenever it drops a part for the actor (the text before 1 November).

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    older_part_dropped: bool,
    create_on_the_wire: bool,
    slot_holds_the_create: bool,
    create_landed: bool,
    view_holds_the_create: bool,
    attempt_for_the_retry: bool,
    answered_receipt: bool,
    fallback_gave_a_receipt: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    StageTheCreate,
    AdoptDropsAnOlderPart,
    CreateLands,
    TakeTheRetry,
    Sync,
    GotClaimForTheRetry,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        use Step::*;
        out.extend([StageTheCreate, AdoptDropsAnOlderPart, CreateLands, TakeTheRetry, Sync, GotClaimForTheRetry]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::StageTheCreate if !s.create_on_the_wire => {
                t.create_on_the_wire = true;
                t.slot_holds_the_create = true;
            }
            Step::AdoptDropsAnOlderPart if !s.older_part_dropped => {
                t.older_part_dropped = true;
                if !self.rule { t.slot_holds_the_create = false }
            }
            Step::CreateLands if s.create_on_the_wire && !s.create_landed => {
                t.create_landed = true;
                if s.slot_holds_the_create {
                    t.slot_holds_the_create = false;
                    t.view_holds_the_create = true;
                    t.answered_receipt = true;
                }
            }
            Step::TakeTheRetry if s.create_on_the_wire && !s.slot_holds_the_create && !s.view_holds_the_create && !s.attempt_for_the_retry => t.attempt_for_the_retry = true,
            Step::Sync if s.create_landed && !s.view_holds_the_create => t.view_holds_the_create = true,
            Step::GotClaimForTheRetry if s.attempt_for_the_retry && s.view_holds_the_create => {
                t.attempt_for_the_retry = false;
                t.fallback_gave_a_receipt = true;
            }
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("got_claims_fallback_gives_no_repeat_receipt", |_, s: &State| !s.fallback_gave_a_receipt),
            Property::sometimes("the_create_gets_its_receipt_after_an_adopt", |_, s: &State| s.answered_receipt && s.older_part_dropped),
        ]
    }
}
