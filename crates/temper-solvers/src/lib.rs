//! Solver piping, proof translation, pinned tool lock, and pure Verus module proof-file generation,
//! shared by `temper-admission` and the offline `temper-lean` / `proof-gate` tooling.

pub mod module_proof;
pub mod opaque_core;
pub mod opaque_std;
pub mod solvers;
pub mod tool_lock;
