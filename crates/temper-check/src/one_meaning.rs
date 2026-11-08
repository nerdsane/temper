//! One meaning (S-VERIFY-05): the step over solver terms, its result evaluated on a move's concrete values by
//! this crate's one small evaluator, against the step over values; and the explorer's replay of a list of moves.
//!
//! Not built yet: nothing here runs the step over solver terms or the replay, so no move compares and no
//! list replays.

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use temper_ir::values::{Name, Value};
use temper_step::{ActorRecords, Move, StepOutcome, TransitionTable};

use crate::explorer::report::Defect;

/// Where the two readings of one move part.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Disagreement {
    /// The step over solver terms came to no answer on this move, which never counts as agreeing.
    NoAnswer,
    /// One reading applied the move and the other refused it.
    Decision { applied_over_values: bool },
    /// Both applied it, and this record type's next records differ.
    NextRecords { record: Name },
}

/// Does the step over solver terms, evaluated on this move's concrete values, come to what the step over
/// values did from these records?
pub fn compare_move(
    _table: &TransitionTable,
    _before: &ActorRecords,
    _one: &Move,
    _over_values: &StepOutcome,
) -> Result<(), Disagreement> {
    Err(Disagreement::NoAnswer)
}

/// What one move came to through the explorer's replay.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Replayed {
    /// It happened, and left the record it names with these fields, its stamps among them.
    Applied { next: BTreeMap<Name, Value> },
    /// The step refused it, and nothing changed.
    Refused,
}

/// Runs these moves in order from an actor with no records, through the explorer's replay.
pub fn replay_moves(_table: &TransitionTable, _moves: &[Move]) -> Result<Vec<Replayed>, Defect> {
    Ok(Vec::new())
}
