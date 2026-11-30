//! Decision 29's first rule, D29-1 (S-MODULE-11): no effect before the commit. A run's function
//! starts only once the Run move's commit is confirmed, from what that commit stored.
//! Removed: the function starts while its move is still being committed, as v1's modules did.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    move_staged: bool,
    move_stored: bool,
    move_confirmed: bool,
    function_called_out: bool,
    holder_lost: bool,
    new_holder_loaded_the_move: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    StageTheMove,
    TheMoveLands,
    Recheck,
    FunctionCallsOut,
    HolderCrashes,
    NewHolderLoads,
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::StageTheMove, Step::TheMoveLands, Step::Recheck, Step::FunctionCallsOut, Step::HolderCrashes, Step::NewHolderLoads]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::StageTheMove if !s.move_staged && !s.holder_lost => t.move_staged = true,
            Step::TheMoveLands if s.move_staged && !s.move_stored && !s.holder_lost => t.move_stored = true,
            Step::Recheck if s.move_stored && !s.move_confirmed && !s.holder_lost => t.move_confirmed = true,
            Step::FunctionCallsOut if !s.function_called_out && !s.holder_lost && (if self.rule { s.move_confirmed } else { s.move_staged }) => t.function_called_out = true,
            Step::HolderCrashes if !s.holder_lost => t.holder_lost = true,
            Step::NewHolderLoads if s.holder_lost && s.new_holder_loaded_the_move.is_none() => t.new_holder_loaded_the_move = Some(s.move_stored),
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("no_call_leaves_for_a_move_that_never_happened", |_, s: &State| !(s.function_called_out && s.new_holder_loaded_the_move == Some(false))),
            Property::sometimes("a_function_calls_out_then_its_holder_crashes", |_, s: &State| s.function_called_out && s.new_holder_loaded_the_move == Some(true)),
        ]
    }
}
