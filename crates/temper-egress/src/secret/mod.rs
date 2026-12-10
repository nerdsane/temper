//! The secret type (S-DOOR-09), and the only code that can make or read one.
//!
//! A secret holds its value where only this module's children can reach it: the vault, the egress adapter's
//! crossing and the inbound check. The rest of the kernel, this crate's other modules included, can hold
//! one, pass it on and ask for its handle, and that is all, so S-DOOR-02 holds by construction and not by
//! redaction at some choke point. `checks/44-secret-type` compiles what must not compile.

pub mod egress;
pub mod inbound;
mod value;
pub mod vault;

pub use value::Secret;
