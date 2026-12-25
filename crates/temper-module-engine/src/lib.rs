use wasmtime::component::Component;
use wasmtime::component::types::{ComponentFunc, ComponentItem, Type};
use wasmtime::{Config, Engine, ModuleVersionStrategy};

pub const ENGINE_PIN: &str = "temper-v2 engine 1 on wasmtime 36.0.20";
const ENGINE_TARGET: &str = "x86_64-unknown-linux-gnu";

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

pub const DEBUG_MESSAGE: &str = "debug-message";
/// The egress adapter's one call function, as a component imports it.
pub const EGRESS_CALL: &str = "egress-call";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportRefused {
    pub import: String,
}

fn is_debug_message(function: &ComponentFunc) -> bool {
    let mut parameters = function.params();
    let takes_bytes = matches!(parameters.next(), Some((_, Type::List(list))) if list.ty() == Type::U8);
    let mut results = function.results();
    takes_bytes && parameters.next().is_none() && matches!(results.next(), Some(Type::Bool)) && results.next().is_none()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    Pure,
    Calling,
}

pub fn allowed(engine: &Engine, form: Form, component: &Component) -> Result<(), ImportRefused> {
    for (import, item) in component.component_type().imports(engine) {
        let as_it_may_be = match &item {
            ComponentItem::ComponentFunc(function) if import == DEBUG_MESSAGE => is_debug_message(function),
            ComponentItem::ComponentFunc(_) if import == EGRESS_CALL => form == Form::Calling,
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EngineRefused(pub String);
