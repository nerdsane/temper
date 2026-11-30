//! F10 for a grant use (4.1, 4.4, U-2). One key sent with two uses at one epoch and position. The claim
//! id names its slot, so a grant for one use is never taken for a move on another.
//! Removed: the id is digest(a, k, epoch, p). GotClaim takes the grant for use 2 and stages a spend of
//! use 1, which another actor has spent already.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    pending_use: Option<u8>,
    asked_for_use_two: bool,
    grant_of_use_two_on_the_wire: bool,
    first_attempt_ended: bool,
    spends_of_use_one: u8, // the other actor's spend is one, from the start
    spends_of_use_two: u8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    AskForUseTwo,
    ControlGrantsUseTwo,
    FirstAttemptEnds,
    SameKeyAsksForUseOne,
    GotClaimTakesTheGrant,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State { spends_of_use_one: 1, ..State::default() }]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        use Step::*;
        out.extend([AskForUseTwo, ControlGrantsUseTwo, FirstAttemptEnds, SameKeyAsksForUseOne, GotClaimTakesTheGrant]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        let grant_serves_this_attempt = s.grant_of_use_two_on_the_wire && (s.pending_use == Some(2) || (!self.rule && s.pending_use.is_some()));
        match step {
            Step::AskForUseTwo if !s.asked_for_use_two => {
                t.asked_for_use_two = true;
                t.pending_use = Some(2);
            }
            Step::ControlGrantsUseTwo if s.asked_for_use_two && !s.grant_of_use_two_on_the_wire => t.grant_of_use_two_on_the_wire = true,
            Step::FirstAttemptEnds if s.pending_use == Some(2) && !s.first_attempt_ended => {
                t.pending_use = None;
                t.first_attempt_ended = true;
            }
            Step::SameKeyAsksForUseOne if s.first_attempt_ended && s.pending_use.is_none() && s.spends_of_use_one < 2 => t.pending_use = Some(1),
            Step::GotClaimTakesTheGrant if grant_serves_this_attempt => {
                t.pending_use = None;
                if s.pending_use == Some(1) { t.spends_of_use_one += 1 } else { t.spends_of_use_two += 1 }
            }
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("each_use_is_spent_at_most_once", |_, s: &State| s.spends_of_use_one <= 1 && s.spends_of_use_two <= 1),
            Property::sometimes("a_grant_is_taken_for_its_own_use", |_, s: &State| s.spends_of_use_two == 1),
            Property::sometimes("the_same_key_asks_for_another_use", |_, s: &State| s.pending_use == Some(1)),
        ]
    }
}
