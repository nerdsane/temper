//! Loader checks, explorer, obligation builder, the small proof checker and the verdict.
#![no_std]

extern crate alloc;
/*@ use vstd::prelude::*; @*/

pub mod checker;
pub mod evaluator;
pub mod evolution;
pub mod explorer;
pub mod gate;
pub mod loader;
pub mod loader_checks;
pub mod obligation;
pub mod one_meaning;
pub mod sheet;
pub mod vacuity;
