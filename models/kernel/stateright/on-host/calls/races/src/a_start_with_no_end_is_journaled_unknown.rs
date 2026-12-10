//! Finding F4, R-7 (4.6, S-DOOR-12). A new holder that finds a start with no end cannot tell whether
//! it left, and the replaced holder may still send it. So it journals unknown, even though the
//! attempt may never have reached the egress adapter, which is why S-DOOR-12's "at least once" has this
//! exception. At an at-most-once destination that unknown is final.
//! Removed: the new holder takes "no end" to mean it was not sent, and journals failed.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq)]
pub enum Outcome {
    Unknown,
    Failed,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    takeover: bool,
    outcome: Option<Outcome>,
    replaced_holder_sent: bool,
    performed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Takeover,
    NewHolderEndsTheAttempt,
    ReplacedHolderSends,
    DestinationPerforms,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::Takeover, Step::NewHolderEndsTheAttempt, Step::ReplacedHolderSends, Step::DestinationPerforms]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::Takeover if !s.takeover => t.takeover = true,
            Step::NewHolderEndsTheAttempt if s.takeover && s.outcome.is_none() => t.outcome = Some(if self.rule { Outcome::Unknown } else { Outcome::Failed }),
            Step::ReplacedHolderSends if !s.replaced_holder_sent => t.replaced_holder_sent = true,
            Step::DestinationPerforms if s.replaced_holder_sent && !s.performed => t.performed = true,
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("a_call_journaled_failed_was_not_performed", |_, s: &State| !(s.outcome == Some(Outcome::Failed) && s.performed)),
            Property::sometimes("a_call_ends_unknown_with_no_request_ever_sent", |_, s: &State| s.outcome == Some(Outcome::Unknown) && !s.replaced_holder_sent),
            Property::sometimes("a_call_ends_unknown_and_is_then_performed", |_, s: &State| s.outcome == Some(Outcome::Unknown) && s.performed),
        ]
    }
}
