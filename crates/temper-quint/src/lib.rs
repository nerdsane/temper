#![no_std]

extern crate alloc;
/*@ use vstd::prelude::*; @*/

pub mod builtins;
pub mod closed;
pub mod forms;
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
use alloc::vec::Vec;

use temper_quint_parser::{DeclarationKind, Definition, Location, Span, Spec, parse};

pub use lower_app::{SpecRead, TemplateUse};
pub use program::{Program, Source};
pub use refusal::{LocatedLine, Reason, Refusal, TypeWord, locate_in_spec};

use crate::forms::record_of;
use crate::lower_app::lower_spec;
use crate::typecheck::typecheck;

pub const BUILTIN_MODULE: &str = "temper_builtins";

pub const GENERATED_BEGIN: &str = "// temper:generated begin";
pub const GENERATED_END: &str = "// temper:generated end";

pub fn builtin_tree() -> Result<Spec<'static>, Refusal> {
    Ok(parse(builtins::SIGNATURES)?)
}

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

fn index_with_library<'a>(
    builtin_spec: &'a Spec<'a>,
    library_spec: &'a Spec<'a>,
    file_spec: &'a Spec<'a>,
    text: &'a str,
    is_builtin: &dyn Fn(&str) -> bool,
) -> Result<Program<'a>, Refusal> {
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
    Program::index(&sources, is_builtin)
}

/// Blanks any legacy `// temper:generated begin ... // temper:generated end` blocks in `text`
/// (replacing every non-`\n` byte inside each block with an ASCII space so all authored byte
/// offsets, lines, and columns are preserved identically). Returns `Ok(None)` when `text`
/// contains no markers at all, or `Err(MarkerMisplaced)` if markers are nested or unbalanced.
pub fn strip_generated_blocks(text: &str) -> Result<Option<String>, Refusal> {
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    let mut at = 0_usize;
    let mut begin: Option<usize> = None;
    for line in text.split_inclusive('\n') {
        let stripped = line.trim();
        if stripped == GENERATED_BEGIN {
            if begin.is_some() {
                return Err(Refusal::plain(
                    text,
                    Span { start: at, end: at },
                    Reason::MarkerMisplaced,
                ));
            }
            begin = Some(at);
        } else if stripped == GENERATED_END {
            let Some(start) = begin.take() else {
                return Err(Refusal::plain(
                    text,
                    Span { start: at, end: at },
                    Reason::MarkerMisplaced,
                ));
            };
            ranges.push((start, at.saturating_add(line.len())));
        }
        at = at.saturating_add(line.len());
    }
    if let Some(start) = begin {
        return Err(Refusal::plain(
            text,
            Span { start, end: start },
            Reason::MarkerMisplaced,
        ));
    }
    if ranges.is_empty() {
        return Ok(None);
    }
    let mut bytes = text.as_bytes().to_vec();
    for (start, end) in ranges {
        if let Some(slice) = bytes.get_mut(start..end) {
            for byte in slice {
                if *byte != b'\n' {
                    *byte = b' ';
                }
            }
        }
    }
    let cleaned = String::from_utf8(bytes).unwrap_or_else(|_| String::from(text));
    Ok(Some(cleaned))
}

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
        naming: temper_ir::values::Name::parse("record").ok(),
    })
}

pub fn read_spec(text: &str) -> Result<SpecRead, Refusal> {
    let stripped = strip_generated_blocks(text)?;
    let source = stripped.as_deref().unwrap_or(text);
    let (builtin_spec, library_spec) = (builtin_tree()?, parse(library::TEXT)?);
    let file_spec = parse(source)?;
    let names = builtin_names(&builtin_spec);
    let is_builtin = |name: &str| names.contains(name) || builtins::is_builtin_form(name);
    let mut program = index_with_library(&builtin_spec, &library_spec, &file_spec, source, &is_builtin)?;
    let builtins_at = program.module_named(BUILTIN_MODULE).unwrap_or_default();

    program.index_tables();
    for index in 0..program.modules.len() {
        if program.module(index).is_some_and(|module| !module.is_library) {
            shape::check_module(&program, index)?;
        }
    }
    program.synthesize_records(&is_builtin)?;
    let authored = |index: usize| program.module(index).is_some_and(|module| !module.is_library);
    let typed = typecheck(&program, builtins_at, true);
    if let Some(refusal) = typed.first_refusal(authored) {
        return Err(refusal);
    }
    must_have_a_record(&program)?;
    lower_spec(&program)
}
