//! Finding 2, GrantClaim (4.4, S-2(d) as restated). A slot bound to the claiming actor is answered
//! `taken(a)`, and that answer is true. A slot the claiming actor has only claimed gets no answer yet:
//! its first claim may still be released, so `taken(a)` would be false.
//! Removed: GrantClaim answers `taken(a)` for the actor's own pending claim too.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Copy, Debug, Default, Hash, PartialEq)]
enum Hold {
    #[default]
    Free,
    ClaimedByThisActor,
    BoundToThisActor,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    hold: Hold,
    second_request_on_the_wire: bool,
    taken_for_a_slot_it_had_bound: bool,
    taken_for_a_slot_it_only_claimed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    FirstClaimLands,
    FirstClaimBinds,
    SecondRequestIsSent,
    RegistryDecidesTheSecondRequest,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::FirstClaimLands, Step::FirstClaimBinds, Step::SecondRequestIsSent, Step::RegistryDecidesTheSecondRequest]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match (step, s.hold) {
            (Step::FirstClaimLands, Hold::Free) => t.hold = Hold::ClaimedByThisActor,
            (Step::FirstClaimBinds, Hold::ClaimedByThisActor) => t.hold = Hold::BoundToThisActor,
            (Step::SecondRequestIsSent, _) if !s.second_request_on_the_wire => t.second_request_on_the_wire = true,
            (Step::RegistryDecidesTheSecondRequest, Hold::BoundToThisActor) if s.second_request_on_the_wire => t.taken_for_a_slot_it_had_bound = true,
            (Step::RegistryDecidesTheSecondRequest, Hold::ClaimedByThisActor) if s.second_request_on_the_wire && !self.rule => t.taken_for_a_slot_it_only_claimed = true,
            _ => return None,
        }
        (t != *s).then_some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("taken_names_the_claiming_actor_only_if_the_log_bound_the_slot_to_it", |_, s: &State| !s.taken_for_a_slot_it_only_claimed),
            Property::sometimes("a_taken_answer_names_the_actor_that_bound_the_slot", |_, s: &State| s.taken_for_a_slot_it_had_bound),
        ]
    }
}
