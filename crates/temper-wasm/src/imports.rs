//! What a module may import (S-MODULE-01), from the one crate the compiler and the host share, read for a contract's form.

use temper_ir::kinds::module::ModuleForm;
pub use temper_module_engine::{DEBUG_MESSAGE, EGRESS_CALL, Form, ImportRefused};
use wasmtime::Engine;
use wasmtime::component::Component;

/// Every import of this component, or the first a module of this form may not have.
pub fn allowed(engine: &Engine, form: &ModuleForm, component: &Component) -> Result<(), ImportRefused> {
    let form = match form {
        ModuleForm::Pure | ModuleForm::Signing | ModuleForm::Verifying => Form::Pure,
        ModuleForm::Calling { .. } => Form::Calling,
    };
    temper_module_engine::allowed(engine, form, component)
}
