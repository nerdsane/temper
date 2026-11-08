//! The Quint skin (S-IR-02): the Temper library for Quint, v2's own typechecker for its accepted subset, the
//! generator of a spec file's marked part, and the lowering to the IR.
//!
//! A spec enters through `read_spec`, which refuses at the first thing it does not enforce, with a reason
//! naming it and its line and column, and there is no other way in: `temper-check`'s one loader calls it, and
//! serve decodes stored IR bytes and links none of this (S-IR-01). Quint's own tools never admit
//! or refuse a bundle. They hold this crate to their reading in the gate (`checks/49-quint-skin`).
#![no_std]

extern crate alloc;
/*@ use vstd::prelude::*; @*/

pub mod builtins;
pub mod closed;
pub mod forms;
pub mod generate;
pub mod library;
pub mod lower;
pub mod lower_app;
pub mod program;
pub mod refusal;
pub mod shape;
pub mod typecheck;
pub mod types;

use alloc::collections::BTreeSet;
use alloc::string::String;
use alloc::vec;

use temper_quint_parser::{DeclarationKind, Definition, Location, Spec, parse};

pub use lower_app::{SpecRead, TemplateUse};
pub use program::{Program, Source};
pub use refusal::{Reason, Refusal, TypeWord};

use crate::forms::record_of;
use crate::generate::{first_difference, generated_part, marked_part, with_generated_parts};
use crate::lower_app::lower_spec;
use crate::typecheck::typecheck;

/// The name of the module the builtins' signatures sit in.
pub const BUILTIN_MODULE: &str = "temper_builtins";

/// The builtins' tree.
pub fn builtin_tree() -> Result<Spec<'static>, Refusal> {
    Ok(parse(builtins::SIGNATURES)?)
}

/// Each name Quint keeps, out of its tree.
pub fn builtin_names<'a>(tree: &Spec<'a>) -> BTreeSet<&'a str> {
    let mut names = BTreeSet::new();
    for module in &tree.modules {
        for declaration in &module.declarations {
            if let DeclarationKind::Definition(Definition::Operator(definition)) = &declaration.kind {
                names.insert(definition.name.last().text);
            }
        }
    }
    names
}

/// The builtins' tree and the library's tree, every spec's first two sources.
fn index_with_library<'a>(
    builtin_spec: &'a Spec<'a>,
    library_spec: &'a Spec<'a>,
    file_spec: &'a Spec<'a>,
    text: &'a str,
) -> Result<Program<'a>, Refusal> {
    let names = builtin_names(builtin_spec);
    let is_builtin = |name: &str| names.contains(name) || builtins::is_builtin_form(name);
    let sources = [
        Source {
            text: builtins::SIGNATURES,
            spec: builtin_spec,
            is_library: true,
        },
        Source {
            text: library::TEXT,
            spec: library_spec,
            is_library: true,
        },
        Source {
            text,
            spec: file_spec,
            is_library: false,
        },
    ];
    Program::index(&sources, &is_builtin)
}

/// The file with its marked part written, whatever it held before: what an authoring tool runs.
pub fn write_generated(text: &str) -> Result<String, Refusal> {
    let (builtin_spec, library_spec) = (builtin_tree()?, parse(library::TEXT)?);
    let file_spec = parse(text)?;
    let program = index_with_library(&builtin_spec, &library_spec, &file_spec, text)?;
    must_have_a_record(&program)?;
    with_generated_parts(text, &program)
}

/// A spec holds at least one record module, and the generator has no tables or moves to write without one.
fn must_have_a_record(program: &Program<'_>) -> Result<(), Refusal> {
    let has_a_record = program
        .modules
        .iter()
        .any(|module| !module.is_library && record_of(module).is_some());
    if has_a_record {
        return Ok(());
    }
    Err(Refusal {
        location: Location { line: 1, column: 1 },
        reason: Reason::MissingDeclaration,
        naming: None,
    })
}

/// Reads one spec file into the IR, or refuses it at its first error. Nothing here evaluates anything.
pub fn read_spec(text: &str) -> Result<SpecRead, Refusal> {
    let (builtin_spec, library_spec) = (builtin_tree()?, parse(library::TEXT)?);
    let file_spec = parse(text)?;
    let program = index_with_library(&builtin_spec, &library_spec, &file_spec, text)?;
    let builtins_at = program.module_named(BUILTIN_MODULE).unwrap_or_default();

    let authored = |index: usize| program.module(index).is_some_and(|module| !module.is_library);
    for (index, module) in program.modules.iter().enumerate().filter(|(index, _)| authored(*index)) {
        let marked = marked_part(text, module.module.span)?;
        shape::check_module(&program, index, marked)?;
    }
    for (index, module) in program.modules.iter().enumerate().filter(|(index, _)| authored(*index)) {
        let Some(marked) = marked_part(text, module.module.span)? else {
            return Err(Refusal::at(
                text,
                module.module.span,
                Reason::GeneratedPartMissing,
                module.name,
            ));
        };
        let expected = generated_part(&program, index)?;
        if text.get(marked.start..marked.end) != Some(expected.as_str()) {
            return Err(Refusal {
                location: first_difference(text, marked, &expected),
                reason: Reason::GeneratedPartDiffers,
                naming: temper_ir::values::Name::parse(module.name).ok(),
            });
        }
    }
    let typed = typecheck(&program, builtins_at, true);
    if let Some(refusal) = typed.first_refusal(authored) {
        return Err(refusal);
    }
    must_have_a_record(&program)?;
    lower_spec(&program)
}

/// The sources a file imports, the builtins first: what a caller outside a loader, the gate's comparison with
/// Quint, types a file and its library with.
pub fn sources_with_builtins<'a>(builtin_spec: &'a Spec<'a>, rest: &[Source<'a>]) -> alloc::vec::Vec<Source<'a>> {
    let mut sources = vec![Source {
        text: builtins::SIGNATURES,
        spec: builtin_spec,
        is_library: true,
    }];
    sources.extend_from_slice(rest);
    sources
}
