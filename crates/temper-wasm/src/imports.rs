//! What a module may import (S-MODULE-01): the kernel's debug-message function, and for a calling module the door's one
//! call function. Admission refuses anything else, whatever a linker could satisfy, so no module can read a secret, a
//! clock, randomness or a file, reach the store or the kernel, or start a move, and only a calling module can call out.

use temper_ir::kinds::module::ModuleForm;
use wasmtime::Engine;
use wasmtime::component::Component;
use wasmtime::component::types::{ComponentFunc, ComponentItem, Type as InterfaceType};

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
    let takes_bytes =
        matches!(parameters.next(), Some((_, InterfaceType::List(list))) if list.ty() == InterfaceType::U8);
    let mut results = function.results();
    takes_bytes
        && parameters.next().is_none()
        && matches!(results.next(), Some(InterfaceType::Bool))
        && results.next().is_none()
}

/// Every import of this component, or the first it may not have.
pub fn allowed(engine: &Engine, form: &ModuleForm, component: &Component) -> Result<(), ImportRefused> {
    for (import, item) in component.component_type().imports(engine) {
        let as_it_may_be = match &item.ty {
            ComponentItem::ComponentFunc(function) if import == DEBUG_MESSAGE => is_debug_message(function),
            ComponentItem::ComponentFunc(_) if import == DOOR_CALL => matches!(form, ModuleForm::Calling { .. }),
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
