//! OPEN-2, L-5 with a run (4.2, S-CLUSTER-06: "a node unloads an actor only when nothing is pending
//! but its armings"). Between two egress calls a run has no call that has not ended, and nothing on
//! the wire asks for its actor, so Load is not fair then (A-2). Unload must wait for its final
//! outcome, or the run stays where it is for good.
//! Removed: Unload reads OPEN-2 as written: no message pending, no call that has not ended.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Copy, Debug, Default, Hash, PartialEq)]
pub enum Run {
    #[default]
    InFirstCall,
    BetweenCalls,
    InSecondCall,
    Ended,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    run: Run,
    unloaded: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    FirstCallEnds,
    FunctionStartsItsSecondCall,
    SecondCallEndsAndTheRunReturns,
    Unload,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::FirstCallEnds, Step::FunctionStartsItsSecondCall, Step::SecondCallEndsAndTheRunReturns, Step::Unload]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match (step, s.run) {
            (Step::FirstCallEnds, Run::InFirstCall) if !s.unloaded => t.run = Run::BetweenCalls,
            (Step::FunctionStartsItsSecondCall, Run::BetweenCalls) if !s.unloaded => t.run = Run::InSecondCall,
            (Step::SecondCallEndsAndTheRunReturns, Run::InSecondCall) if !s.unloaded => t.run = Run::Ended,
            (Step::Unload, Run::BetweenCalls) if !s.unloaded && !self.rule => t.unloaded = true,
            (Step::Unload, Run::Ended) if !s.unloaded => t.unloaded = true,
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("at_rest_the_run_has_its_final_outcome", |model: &Race, s: &State| !at_rest(model, s) || s.run == Run::Ended),
            Property::sometimes("an_actor_unloads_after_its_run_ended", |_, s: &State| s.unloaded && s.run == Run::Ended),
        ]
    }
}

/// No step can change the state (5.3's quiescence).
fn at_rest(model: &Race, state: &State) -> bool {
    let mut steps = vec![];
    model.actions(state, &mut steps);
    steps.into_iter().all(|step| model.next_state(state, step).is_none())
}
