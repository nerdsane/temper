//! What the engine that compiles a module at admission and the engine that runs it on a node must agree on, and what a
//! module may import (S-MODULE-01). It links only wasmtime, so the pinned compiler that links it moves only when this,
//! wasmtime or the toolchain does (Sesh, decision 118).
//!
//! A module may import the kernel's debug-message function, and a calling module the door's one call function. Admission
//! refuses anything else, whatever a linker could satisfy, so no module can read a secret, a clock, randomness or a file,
//! reach the store or the kernel, or start a move, and only a calling module can call out.

use wasmtime::component::Component;
use wasmtime::component::types::{ComponentFunc, ComponentItem, Type};
use wasmtime::{Config, Engine, ModuleVersionStrategy};

/// What an artefact is compiled for, written into each one and compared when a node loads it, so a node refuses what any
/// other engine made. It says the engine's version, which `=36.0.20` in this crate's manifest and in
/// `tools/module-compile`'s pins, and `checks/49-one-unsafe-call` holds these and both locks to the same one. The number
/// moves whenever what the two engines share or what only the compiler reads changes, so old artefacts stop loading.
pub const ENGINE_PIN: &str = "temper-v2 engine 1 on wasmtime 36.0.20";
/// The one machine a module is compiled for. Naming it turns off guessing at the processor of the machine that compiles, so
/// one module compiles to one artefact wherever it does (S-MODULE-03), and no node's processor can be short of what it needs.
const ENGINE_TARGET: &str = "x86_64-unknown-linux-gnu";

/// The settings both engines share: its units are deterministic, since it charges instructions, and it takes no SIMD,
/// relaxed or not, which on this target would need processor features the compiler is told of only by an `unsafe` setting.
/// So the same call on the same module runs the same on any node. The compiler's engine adds what only a compiler reads,
/// NaN canonicalisation among it.
pub fn engine_settings() -> Result<Config, EngineRefused> {
    let refused = |error: wasmtime::Error| EngineRefused(error.to_string());
    let mut settings = Config::new();
    settings
        .consume_fuel(true)
        .epoch_interruption(true)
        .wasm_relaxed_simd(false)
        .wasm_simd(false)
        .module_version(ModuleVersionStrategy::Custom(ENGINE_PIN.to_owned()))
        .map_err(refused)?
        .target(ENGINE_TARGET)
        .map_err(refused)?;
    Ok(settings)
}

/// The kernel's debug-message function: `func(message: list<u8>) -> bool`.
pub const DEBUG_MESSAGE: &str = "debug-message";
/// The door's one call function, whose request and reply are generated from the module's contract (S-MODULE-02).
pub const DOOR_CALL: &str = "door-call";

/// An import no module of this form may have, by the name it goes by.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportRefused {
    pub import: String,
}

/// Is this `func(message: list<u8>) -> bool`?
fn is_debug_message(function: &ComponentFunc) -> bool {
    let mut parameters = function.params();
    let takes_bytes = matches!(parameters.next(), Some((_, Type::List(list))) if list.ty() == Type::U8);
    let mut results = function.results();
    takes_bytes && parameters.next().is_none() && matches!(results.next(), Some(Type::Bool)) && results.next().is_none()
}

/// Which form of module a component is read as: a calling module may import the door's one call function.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    Pure,
    Calling,
}

/// Every import of this component, or the first it may not have.
pub fn allowed(engine: &Engine, form: Form, component: &Component) -> Result<(), ImportRefused> {
    for (import, item) in component.component_type().imports(engine) {
        let as_it_may_be = match &item {
            ComponentItem::ComponentFunc(function) if import == DEBUG_MESSAGE => is_debug_message(function),
            ComponentItem::ComponentFunc(_) if import == DOOR_CALL => form == Form::Calling,
            ComponentItem::ComponentFunc(_)
            | ComponentItem::CoreFunc(_)
            | ComponentItem::Module(_)
            | ComponentItem::Component(_)
            | ComponentItem::ComponentInstance(_)
            | ComponentItem::Type(_)
            | ComponentItem::Resource(_) => false,
        };
        if !as_it_may_be {
            return Err(ImportRefused {
                import: import.to_owned(),
            });
        }
    }
    Ok(())
}

/// Why wasmtime took none of the settings both engines share, in its own words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EngineRefused(pub String);
