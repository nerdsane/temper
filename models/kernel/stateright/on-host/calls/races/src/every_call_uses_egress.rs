//! Decision 29's third rule, D29-3 (S-MODULE-11, S-DOOR-07): one egress adapter. A function asks the egress adapter; the
//! egress checks policy and the declared destination, attaches the kernel's secret, journals the
//! start and only then sends. A function holds no secret and no socket.
//! Removed: the function connects by itself.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq)]
pub enum Asked {
    DeclaredDestination,
    UndeclaredDestination,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    egress_refused: bool,
    journaled: bool,
    sent: Option<SentRequest>,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq)]
pub struct SentRequest {
    to_a_declared_destination: bool,
    with_the_kernels_secret: bool,
    journaled_first: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    FunctionAsks(Asked),
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::FunctionAsks(Asked::DeclaredDestination), Step::FunctionAsks(Asked::UndeclaredDestination)]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        let Step::FunctionAsks(asked) = step;
        if s.sent.is_some() || s.egress_refused { return None; }
        let declared = asked == Asked::DeclaredDestination;
        if !self.rule {
            t.sent = Some(SentRequest { to_a_declared_destination: declared, with_the_kernels_secret: false, journaled_first: false });
        } else if declared {
            t.journaled = true;
            t.sent = Some(SentRequest { to_a_declared_destination: true, with_the_kernels_secret: true, journaled_first: true });
        } else {
            t.egress_refused = true;
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("every_request_used_egress", |_, s: &State| {
                s.sent.is_none_or(|sent| sent.to_a_declared_destination && sent.with_the_kernels_secret && sent.journaled_first)
            }),
            Property::sometimes("a_declared_destination_is_called", |_, s: &State| s.sent.is_some()),
            Property::sometimes("egress_refuses_an_undeclared_destination", |_, s: &State| s.egress_refused),
        ]
    }
}
