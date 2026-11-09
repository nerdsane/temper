//! S-MODULE-11's lost-ownership signal, D29-5. A function may read a reply before its End is
//! rechecked, since one commit can hold a call's end and the next call's start. If its holder
//! loses the actor, that commit may be dropped by the next owner's Snap, and the journal then
//! ends that call otherwise. The signal stops the instance, and a later run replays from the journal.
//! Removed: the instance lives on in memory when its node takes the actor back.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq)]
pub enum Reply {
    MorePages,
    Unknown,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    instance_memory: Option<Reply>,
    instance_stopped: bool,
    lost_the_actor: bool,
    journaled_reply: Option<Reply>,
    took_the_actor_back: bool,
    second_page_asked_from: Option<Reply>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    FunctionReadsTheAnswer,
    HolderLosesTheActor,
    NewOwnerJournalsUnknown,
    NodeTakesTheActorBack,
    FunctionGoesOn,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::FunctionReadsTheAnswer, Step::HolderLosesTheActor, Step::NewOwnerJournalsUnknown, Step::NodeTakesTheActorBack, Step::FunctionGoesOn]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::FunctionReadsTheAnswer if s.instance_memory.is_none() && !s.lost_the_actor => t.instance_memory = Some(Reply::MorePages),
            Step::HolderLosesTheActor if s.instance_memory.is_some() && !s.lost_the_actor => {
                t.lost_the_actor = true;
                t.instance_stopped = self.rule;
            }
            Step::NewOwnerJournalsUnknown if s.lost_the_actor && s.journaled_reply.is_none() => t.journaled_reply = Some(Reply::Unknown),
            Step::NodeTakesTheActorBack if s.journaled_reply.is_some() && !s.took_the_actor_back => t.took_the_actor_back = true,
            Step::FunctionGoesOn if s.took_the_actor_back && s.second_page_asked_from.is_none() => {
                t.second_page_asked_from = if s.instance_stopped { s.journaled_reply } else { s.instance_memory };
            }
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("a_function_goes_on_from_its_journal", |_, s: &State| {
                s.second_page_asked_from.is_none() || s.second_page_asked_from == s.journaled_reply
            }),
            Property::sometimes("the_node_takes_the_actor_back_and_the_run_goes_on", |_, s: &State| s.second_page_asked_from.is_some()),
        ]
    }
}
