//! What every reported path goes through before it counts: the step itself, one offered move at a
//! time. A path that does not replay refuses the bundle as a checker defect, so every bug the explorer
//! reports is a real run (S-VERIFY-04).

use alloc::vec::Vec;

use temper_step::explore::{ExploreStep, Instance, Taken, offered_moves};

use super::report::Defect;

/// The state after each move in order, or why the moves don't run. A move must be one the state offers,
/// as well as one the step takes.
pub fn replay<S: ExploreStep>(
    step: &S,
    instance: &Instance<S::Value>,
    start: &S::State,
    moves: &[S::Move],
) -> Result<Vec<S::State>, Defect> {
    let mut taken = Taken::none_of(step.facts().branches.len());
    let mut offered = Vec::new();
    let mut states: Vec<S::State> = Vec::new();
    for (move_number, one_move) in moves.iter().enumerate() {
        let does_not_replay = Defect::DoesNotReplay {
            move_number: u64::try_from(move_number).unwrap_or(u64::MAX),
        };
        let state = states.last().unwrap_or(start);
        offered_moves(step, instance, state, &mut offered);
        if !offered.contains(one_move) {
            return Err(does_not_replay);
        }
        let Some(next) = step.step(state, one_move, &mut taken) else {
            return Err(does_not_replay);
        };
        states.push(next);
    }
    Ok(states)
}
