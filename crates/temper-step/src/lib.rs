//! The one interpreter of the transition table, written once over a value trait.
//!
//! Everything an app means is here: `interpret` reads the IR's kinds and asks [`ValueSide`] for every
//! operation, the runtime, the simulator and the explorer passing values (`on_values`) and the prover
//! solver terms (S-VERIFY-05). Over values a move goes through [`one_move::step`], which checks the
//! app's safety rules on the next records it computed (S-VERIFY-06, `rule_checks`).
//!
//! Nothing here waits. A step takes data, returns data, and is done: a saga, a retry or a human
//! approval is a record's declared moves, one step each, and all that happens later leaves as
//! [`interpret::Planned`] data for the commit to hold (S-WORK-08). `checks/49-no-waits-in-a-step`
//! and `checks/49-one-owner` hold that to the code.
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
pub use one_move::{ActorRecords, Move, Moved, RefusedMove, StepOutcome, TransitionTable, step, step_on_message};
pub use value_side::{StepError, ValueSide};

// What the step over values gives, for a proof of what a question's text means beside it.
/*@ pub use on_values::{compares, gives_number, is_truth, number_in, one_kind}; @*/
