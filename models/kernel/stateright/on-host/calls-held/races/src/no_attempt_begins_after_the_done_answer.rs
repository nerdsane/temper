//! Finding F1, R-22, X-1 (4.6, S-DOOR-12). Once the done answer is journaled as the call's outcome
//! no attempt is begun: valid's Begin needs the call idle. A replaced holder's attempt journaled
//! before the answer may still be sent once, which R-22 keeps and a witness shows.
//! Removed: Begin no longer needs the call idle.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    replaced_holder_began_attempt: bool,
    replaced_holder_sent_it: bool,
    takeover: bool,
    done_answer_journaled: bool,
    new_holder_began_attempt: bool,
    attempt_begun_after_the_done_answer: bool,
    sent_after_the_done_answer: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    HolderJournalsBegin,
    Takeover,
    NewHolderJournalsSettle,
    NewHolderJournalsBegin,
    ReplacedHolderSends,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::HolderJournalsBegin, Step::Takeover, Step::NewHolderJournalsSettle, Step::NewHolderJournalsBegin, Step::ReplacedHolderSends]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::HolderJournalsBegin if !s.takeover && !s.replaced_holder_began_attempt => t.replaced_holder_began_attempt = true,
            Step::Takeover if !s.takeover => t.takeover = true,
            Step::NewHolderJournalsSettle if s.takeover && !s.done_answer_journaled && !s.new_holder_began_attempt => t.done_answer_journaled = true,
            Step::NewHolderJournalsBegin if s.takeover && !s.new_holder_began_attempt && (!self.rule || !s.done_answer_journaled) => {
                t.new_holder_began_attempt = true;
                t.attempt_begun_after_the_done_answer = s.done_answer_journaled;
            }
            Step::ReplacedHolderSends if s.replaced_holder_began_attempt && !s.replaced_holder_sent_it => {
                t.replaced_holder_sent_it = true;
                t.sent_after_the_done_answer = s.done_answer_journaled;
            }
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("no_attempt_is_begun_after_the_done_answer", |_, s: &State| !s.attempt_begun_after_the_done_answer),
            Property::sometimes("a_replaced_holder_sends_after_the_done_answer", |_, s: &State| s.sent_after_the_done_answer),
            Property::sometimes("a_new_holder_begins_a_next_attempt_before_any_done_answer", |_, s: &State| s.new_holder_began_attempt && !s.attempt_begun_after_the_done_answer),
        ]
    }
}
