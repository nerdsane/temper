use temper_ir::hash::{Hash, sha256};
use wasmtime::Engine;
use wasmtime::component::Component;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotLoaded {
    NotWhatWasNamed,
    EngineRefused(String),
}

pub fn load_what_was_named(engine: &Engine, named: &Hash, artefact: &[u8]) -> Result<Component, NotLoaded> {
    if sha256(artefact) != *named {
        return Err(NotLoaded::NotWhatWasNamed);
    }
    // SAFETY: `deserialize` needs bytes that a compatible engine's compiler made and nothing has changed since. These
    // hash to what a verdict named, and only admission, which compiled them, writes a verdict. The engine compares the
    // rest of what makes them compatible, and answers with an error if it differs.
    #[expect(unsafe_code, reason = "the one call decision 101's item 14 allows")]
    let read = unsafe { Component::deserialize(engine, artefact) };
    read.map_err(|error| NotLoaded::EngineRefused(error.to_string()))
}
