//! F10 for a unique key (4.1, 4.4, U-1): one key retried with two different values at one epoch and
//! position. The claim id names its slot, so a grant for u2 is never taken for a create of u.
//! Removed: the id is digest(a, k, epoch, p). GotClaim takes the grant for u2 and stages a create that
//! gives u, which another record holds already.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq)]
enum Value {
    U,
    U2,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    pending_value: Option<Value>,
    asked_for_u2: bool,
    grant_of_u2_on_the_wire: bool,
    first_attempt_ended: bool,
    record_opened_with: Option<Value>, // the other actor's record holds u, from the start
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    AskForU2,
    RegistryGrantsU2,
    FirstAttemptEnds,
    SameKeyAsksForU,
    GotClaimTakesTheGrant,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        use Step::*;
        out.extend([AskForU2, RegistryGrantsU2, FirstAttemptEnds, SameKeyAsksForU, GotClaimTakesTheGrant]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        let grant_serves_this_attempt = s.grant_of_u2_on_the_wire && (s.pending_value == Some(Value::U2) || (!self.rule && s.pending_value.is_some()));
        match step {
            Step::AskForU2 if !s.asked_for_u2 => {
                t.asked_for_u2 = true;
                t.pending_value = Some(Value::U2);
            }
            Step::RegistryGrantsU2 if s.asked_for_u2 && !s.grant_of_u2_on_the_wire => t.grant_of_u2_on_the_wire = true,
            Step::FirstAttemptEnds if s.pending_value == Some(Value::U2) && !s.first_attempt_ended => {
                t.pending_value = None;
                t.first_attempt_ended = true;
            }
            Step::SameKeyAsksForU if s.first_attempt_ended && s.pending_value.is_none() && s.record_opened_with.is_none() => t.pending_value = Some(Value::U),
            Step::GotClaimTakesTheGrant if grant_serves_this_attempt && s.record_opened_with.is_none() => {
                t.record_opened_with = s.pending_value;
                t.pending_value = None;
            }
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("at_most_one_record_holds_each_value", |_, s: &State| s.record_opened_with != Some(Value::U)),
            Property::sometimes("a_grant_is_taken_for_its_own_value", |_, s: &State| s.record_opened_with == Some(Value::U2)),
            Property::sometimes("the_same_key_asks_for_another_value", |_, s: &State| s.pending_value == Some(Value::U)),
        ]
    }
}
