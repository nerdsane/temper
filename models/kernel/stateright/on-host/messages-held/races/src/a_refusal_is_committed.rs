//! F-M7's row of MSG_REFUSAL, R-1, M-3: the receiver commits a refusal as a record holding the
//! message's key, so a late copy meets the dedup index and gets the same decision.
//! Removed: a refusal commits nothing, and a late copy applies after its sender journaled refused.
//! (The longer run past this one breaks M-2 as well, which is what the row leaves out.)

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq)]
pub enum Decision {
    Applied,
    Refused,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    target_open: bool,
    committed: Option<Decision>,
    reply: Option<Decision>,
    outcome: Option<Decision>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    TheTargetOpens,
    ReceiveACopy,
    ReceiveReply,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::TheTargetOpens, Step::ReceiveACopy, Step::ReceiveReply]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::TheTargetOpens if !s.target_open => t.target_open = true,
            Step::ReceiveACopy if s.committed == Some(Decision::Refused) => t.reply = Some(Decision::Refused),
            Step::ReceiveACopy if s.committed == Some(Decision::Applied) => t.reply = Some(Decision::Applied),
            Step::ReceiveACopy if s.target_open => (t.committed, t.reply) = (Some(Decision::Applied), Some(Decision::Applied)),
            Step::ReceiveACopy if self.rule => (t.committed, t.reply) = (Some(Decision::Refused), Some(Decision::Refused)),
            Step::ReceiveACopy => t.reply = Some(Decision::Refused),
            Step::ReceiveReply if s.reply.is_some() && s.outcome.is_none() => t.outcome = s.reply,
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("refused_means_the_message_never_applied", |_, s: &State| {
                s.outcome != Some(Decision::Refused) || s.committed != Some(Decision::Applied)
            }),
            Property::sometimes("a_refusal_is_journaled", |_, s: &State| s.outcome == Some(Decision::Refused)),
        ]
    }
}
