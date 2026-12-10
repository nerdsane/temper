//! The install checks, the only thing that writes a verdict (C-15). They run as a binary of their own, with no
//! modes and no clock (S-VERIFY-07). This crate holds their steps, the store they journal to, the lock their tools
//! are compared with, what solvers need: piping a question to them, translating what they write into the
//! one proof language, and what proving an app may cost, and the app as the explorer drives it over the one step.

pub mod dead_moves;
pub mod explore_app;
pub mod gate;
pub mod lean_export;
pub mod modules;
pub mod mutation;
pub mod opaque_core;
pub mod opaque_std;
pub mod proof_budget;
pub mod proposed;
pub mod review;
pub mod rules;
pub mod solvers;
pub mod spec_mutants;
pub mod steady;
pub mod store;
pub mod tool_lock;
pub mod vacuity;
mod value_classes;
pub mod verus_vc;
