//! R-21 (4.4, the proposed S-2(g)). Two attempts at one epoch and position share a claim id, and the
//! wire keeps every answer. A `taken` answer is about the slot when it was sent, so it carries the
//! attempt's number and only that attempt takes it.
//! Removed: GotClaim takes any `taken` answer with its claim id, so a later attempt can answer
//! `held by b` from an answer sent before it asked, when b held nothing during that attempt.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Hash, PartialEq)]
pub struct State {
    attempt: u8,
    attempt_is_waiting: bool,
    request_on_the_wire_of_attempt: Option<u8>,
    taken_on_the_wire_of_attempt: Option<u8>,
    other_actor_holds_the_slot: bool,
    other_actor_held_it_during_this_attempt: bool,
    answer_was_true: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    NextAttemptAsks,
    RegistryAnswersTaken,
    OtherActorsClaimIsReleased,
    GotClaimTakesTaken,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State { attempt: 0, attempt_is_waiting: false, request_on_the_wire_of_attempt: None, taken_on_the_wire_of_attempt: None, other_actor_holds_the_slot: true, other_actor_held_it_during_this_attempt: false, answer_was_true: None }]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::NextAttemptAsks, Step::RegistryAnswersTaken, Step::OtherActorsClaimIsReleased, Step::GotClaimTakesTaken]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::NextAttemptAsks if !s.attempt_is_waiting && s.attempt < 2 => {
                t.attempt += 1;
                t.attempt_is_waiting = true;
                t.request_on_the_wire_of_attempt = Some(t.attempt);
                t.other_actor_held_it_during_this_attempt = s.other_actor_holds_the_slot;
            }
            Step::RegistryAnswersTaken if s.other_actor_holds_the_slot && s.request_on_the_wire_of_attempt.is_some() => {
                t.taken_on_the_wire_of_attempt = s.request_on_the_wire_of_attempt;
                t.request_on_the_wire_of_attempt = None;
            }
            Step::OtherActorsClaimIsReleased if s.other_actor_holds_the_slot => t.other_actor_holds_the_slot = false,
            Step::GotClaimTakesTaken if s.attempt_is_waiting && (s.taken_on_the_wire_of_attempt == Some(s.attempt) || (!self.rule && s.taken_on_the_wire_of_attempt.is_some())) => {
                t.attempt_is_waiting = false;
                t.answer_was_true = Some(s.other_actor_held_it_during_this_attempt);
            }
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("every_held_by_answer_was_true_during_its_attempt", |_, s: &State| s.answer_was_true != Some(false)),
            Property::sometimes("a_held_by_answer_is_given_and_true", |_, s: &State| s.answer_was_true == Some(true)),
        ]
    }
}
