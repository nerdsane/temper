//! Closed kinds and value types, canonical encoding, content hash and the transition table.
#![no_std]

extern crate alloc;
/*~ use vstd::prelude::*; ~*/

pub mod built_from;
pub mod bundle;
pub mod encoding;
pub mod errors;
pub mod hash;
pub mod ids;
pub mod json;
pub mod kinds;
pub mod limits;
pub mod schema;
pub mod scope;
pub mod seed_answer;
pub mod sorted;
mod sorted_from;
pub mod values;
pub mod verdict_record;
pub mod views;
