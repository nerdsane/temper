//! Closed kinds and value types, canonical encoding, content hash and the transition table.
#![no_std]

extern crate alloc;

pub mod bundle;
pub mod encoding;
mod encoding_app;
pub mod errors;
pub mod hash;
pub mod ids;
pub mod kinds;
pub mod limits;
pub mod schema;
pub mod scope;
pub mod values;
pub mod verdict_record;
pub mod views;
mod wire;
