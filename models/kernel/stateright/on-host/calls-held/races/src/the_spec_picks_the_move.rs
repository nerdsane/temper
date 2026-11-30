//! Decision 29's fourth rule, D29-4 (S-MODULE-06, S-MODULE-11): code never chooses the move. A
//! function's result is a value, and the spec's table picks the move it feeds.
//! Removed: the function's result names its own next move, as in v1's modules.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq)]
pub enum Result {
    Complete,
    Incomplete,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq)]
pub enum Move {
    TakeTheAnswer,
    TakeTheFailurePath,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    outcome: Option<(Result, Move)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    /// The function returns a result, and names a move too, which only the rule ignores.
    FunctionReturns(Result, Move),
}

fn specs_table(result: Result) -> Move {
    match result {
        Result::Complete => Move::TakeTheAnswer,
        Result::Incomplete => Move::TakeTheFailurePath,
    }
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        for result in [Result::Complete, Result::Incomplete] {
            for named_move in [Move::TakeTheAnswer, Move::TakeTheFailurePath] {
                out.push(Step::FunctionReturns(result, named_move));
            }
        }
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let Step::FunctionReturns(result, named_move) = step;
        if s.outcome.is_some() { return None; }
        let picked = if self.rule { specs_table(result) } else { named_move };
        Some(State { outcome: Some((result, picked)) })
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("the_move_is_the_specs_for_the_result", |_, s: &State| s.outcome.is_none_or(|(result, picked)| picked == specs_table(result))),
            Property::sometimes("a_result_feeds_the_failure_path", |_, s: &State| matches!(s.outcome, Some((_, Move::TakeTheFailurePath)))),
            Property::sometimes("a_result_feeds_the_answer", |_, s: &State| matches!(s.outcome, Some((_, Move::TakeTheAnswer)))),
        ]
    }
}
