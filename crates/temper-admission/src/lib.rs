//! The install gate, the only thing that writes a verdict (C-15). It runs as a binary of its own, with no
//! modes and no clock (S-VERIFY-07). It holds the gate's steps, the store it journals to, the lock its tools
//! are compared with, and what solvers need: piping a question to them, translating what they write into the
//! one proof language, and what proving an app may cost.

pub mod gate;
pub mod mutation;
pub mod proof_budget;
pub mod solvers;
pub mod store;
pub mod tool_lock;
