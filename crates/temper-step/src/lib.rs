#![no_std]

extern crate alloc;
/*@ use vstd::prelude::*; @*/

pub mod authorized;
pub mod calendar;
pub mod explore;
pub mod integers;
pub mod interpret;
mod on_values;
pub mod one_move;
pub mod rule_checks;
pub mod terms;
pub mod value_side;

pub use interpret::{Decided, Planned, Refusal, Transition};
pub use on_values::same_form;
pub use one_move::{ActorRecords, Move, Moved, RefusedMove, StepOutcome, TransitionTable, step, step_on_message};
pub use value_side::{StepError, ValueSide};

/*@ pub use on_values::{compares, gives_number, is_truth, number_in, one_kind}; @*/
