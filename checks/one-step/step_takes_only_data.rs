//! `checks/49-no-waits-in-a-step` (S-WORK-08): the one step takes data and returns data. A handle to the
//! outside, a callback or anything else that can make a call and wait for its answer is none of these:
//! a program that holds the type of `step` and of each thing it takes stops compiling if one is added. A
//! function pointer meets all of these bounds, and `structure.rs` is what refuses one in the IR or the step.
use temper_step::{ActorRecords, Move, StepOutcome, TransitionTable, step};

fn is_plain_data<T: Clone + PartialEq + Eq + core::fmt::Debug + Send + Sync + 'static>() {}

fn main() {
    let _the_step: fn(&TransitionTable, &ActorRecords, &Move) -> StepOutcome = step;
    is_plain_data::<TransitionTable>();
    is_plain_data::<ActorRecords>();
    is_plain_data::<Move>();
    is_plain_data::<StepOutcome>();
}
