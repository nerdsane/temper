//! The one `unsafe` call in Temper v2's own code. Sesh, asked whether a node should compile modules at start or one small
//! crate should have an exception to the rule against `unsafe`: "yes (recommneded) to all decisions", the recommendation
//! being one small crate, so the compiler stays out of serving.
//!
//! `no-serve` keeps `cranelift-codegen` out of `temper-serve`, so a node can't compile, and the only other way to a
//! component is `Component::deserialize`. It is `unsafe` because it runs what it is given: its check of the engine that
//! made the bytes reads a header, and the code behind that header is taken as it comes. So the one thing a caller can do
//! here is hand over a hash and some bytes, and those bytes reach the call only if they are what that hash names. The hash
//! is what a verdict named, a verdict is a record only admission writes (C-15), and admission is what compiled them.
//!
//! The engine's own check still runs, and it is what refuses a wrong engine: `temper_wasm::ENGINE_PIN` is written into
//! what admission compiles and compared here, and so are the instruction count, the deadline and the WebAssembly features
//! the code was compiled for. `checks/49-one-unsafe-call` holds this file and its manifest as they are, and fails on
//! `unsafe` anywhere else.

use temper_ir::hash::{HashBytes, sha256};
use wasmtime::Engine;
use wasmtime::component::Component;

/// Why a precompiled module was not loaded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotLoaded {
    /// These are not the bytes the hash names. Nothing read them.
    NotWhatWasNamed,
    /// They are, and the engine says another engine made them, or they are no module it can read.
    EngineRefused(String),
}

/// A precompiled module, if these bytes are exactly what `named` names and this engine can run them.
pub fn load_what_was_named(engine: &Engine, named: &HashBytes, artefact: &[u8]) -> Result<Component, NotLoaded> {
    if sha256(artefact).0 != *named {
        return Err(NotLoaded::NotWhatWasNamed);
    }
    // SAFETY: `deserialize` needs bytes that a compatible engine's compiler made and nothing has changed since. These
    // hash to what a verdict named, and only admission, which compiled them, writes a verdict. The engine compares the
    // rest of what makes them compatible, and answers with an error if it differs.
    #[expect(unsafe_code, reason = "the one call decision 101's item 14 allows")]
    let read = unsafe { Component::deserialize(engine, artefact) };
    read.map_err(|error| NotLoaded::EngineRefused(error.to_string()))
}
