//! Offline proof-gate checker and Lean 4 certificate exporter over `temper-check::obligation`'s single
//! canonical translator.
//!
//! Ships in no serving or admission binary (C-12, C-15). Lean and Lake are invoked exclusively from
//! `src/bin/proof_gate/`; this library crate stays strictly Lean-free.

pub mod lean_emit;
pub mod mutation;
pub mod verus_vc;
