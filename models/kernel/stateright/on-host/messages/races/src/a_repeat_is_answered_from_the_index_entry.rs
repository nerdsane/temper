//! F-M3, R-12, G-MDEDUP, L-4: the index entry keeps the decision, so a holder whose view starts at a
//! snapshot past the decision still answers a repeat. Removed: it can only read the record, which
//! its view no longer holds. The reply lost, the message stays pending for good.

use crate::harness::at_rest;
use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    decided: bool,
    reply_on_wire: bool,
    reply_lost: bool,
    view_starts_past_the_decision: bool,
    answered_past_the_snapshot: bool,
    outcome_journaled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    ReceiveACopy,
    TheReplyIsLost,
    SnapshotAndLoad,
    ReceiveReply,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::ReceiveACopy, Step::TheReplyIsLost, Step::SnapshotAndLoad, Step::ReceiveReply]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::ReceiveACopy if !s.decided => (t.decided, t.reply_on_wire) = (true, true),
            Step::ReceiveACopy if !s.reply_on_wire && !s.outcome_journaled && (self.rule || !s.view_starts_past_the_decision) => {
                t.reply_on_wire = true;
                t.answered_past_the_snapshot |= s.view_starts_past_the_decision;
            }
            Step::TheReplyIsLost if s.reply_on_wire && !s.reply_lost => (t.reply_on_wire, t.reply_lost) = (false, true),
            Step::SnapshotAndLoad if s.decided && !s.view_starts_past_the_decision => t.view_starts_past_the_decision = true,
            Step::ReceiveReply if s.reply_on_wire && !s.outcome_journaled => (t.reply_on_wire, t.outcome_journaled) = (false, true),
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("at_rest_the_message_has_its_outcome", |race: &Race, s: &State| !at_rest(race, s) || s.outcome_journaled),
            Property::sometimes("a_repeat_is_answered_past_the_snapshot", |_, s: &State| s.answered_past_the_snapshot),
        ]
    }
}
