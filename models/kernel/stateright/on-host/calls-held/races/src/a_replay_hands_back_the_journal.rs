//! Decision 29's second rule, D29-2b (S-MODULE-11's planted defect). After a crash the function runs
//! again from its first line, and the kernel hands back each journaled reply by place. A
//! destination that does not honour keys must see one request.
//! Removed: the replay sends the call again instead of handing back its journaled reply.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    start_journaled: bool,
    requests: u8,
    reply_journaled: bool,
    instance_alive: bool,
    instance_has_the_reply: bool,
    crashes: u8,
    result_returned: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    FreshInstanceStarts,
    JournalTheStart,
    SendCall,
    JournalTheReply,
    ReplayReachesTheCall,
    Crash,
    FunctionReturns,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::FreshInstanceStarts, Step::JournalTheStart, Step::SendCall, Step::JournalTheReply, Step::ReplayReachesTheCall, Step::Crash, Step::FunctionReturns]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::FreshInstanceStarts if !s.instance_alive => t.instance_alive = true,
            Step::JournalTheStart if s.instance_alive && !s.start_journaled => t.start_journaled = true,
            Step::SendCall if s.instance_alive && s.start_journaled && s.requests == 0 => t.requests = 1,
            Step::JournalTheReply if s.instance_alive && s.requests >= 1 && !s.reply_journaled => {
                t.reply_journaled = true;
                t.instance_has_the_reply = true;
            }
            Step::ReplayReachesTheCall if s.instance_alive && s.reply_journaled && !s.instance_has_the_reply => {
                t.instance_has_the_reply = true;
                if !self.rule { t.requests += 1; }
            }
            Step::Crash if s.crashes == 0 => {
                t.crashes = 1;
                t.instance_alive = false;
                t.instance_has_the_reply = false;
            }
            Step::FunctionReturns if s.instance_has_the_reply && !s.result_returned => t.result_returned = true,
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("a_destination_that_ignores_keys_sees_one_request", |_, s: &State| s.requests <= 1),
            Property::sometimes("a_run_returns_after_a_crash_from_its_journaled_reply", |_, s: &State| s.result_returned && s.crashes == 1 && s.requests == 1),
        ]
    }
}
