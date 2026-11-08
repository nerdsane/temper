//! v2's generator: what it writes into the marked part of a spec file (S-IR-02).
//!
//! It reads each module's authored declarations and writes the record's tables, one output variable per
//! type, its action templates and the wrapper Quint's simulator runs, so Quint's tools read the file as it
//! stands. The loader runs this again on what it admits and refuses any difference.

use alloc::string::{String, ToString};
use alloc::vec::Vec;

use temper_ir::limits::{Below, DepthLeft, RECURSION};
use temper_quint_parser::{Location, Span, Type, TypeKind};

use crate::forms::{annotated, moves_of, parent_of, record_of};
use crate::program::{Indexed, Program, TypeDeclared};
use crate::refusal::{Reason, Refusal};

/// The first marker line, as it stands in a file.
pub const BEGIN: &str = "// temper:generated begin";
/// The last marker line.
pub const END: &str = "// temper:generated end";

/// Where a module's marked part stands: from the first byte of its first marker line's indent to the byte
/// after its last marker line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Marked {
    pub start: usize,
    pub end: usize,
}

/// A module's marked part, if it has one, or why its markers can't be read.
pub fn marked_part(text: &str, span: Span) -> Result<Option<Marked>, Refusal> {
    let body = text.get(span.start..span.end).unwrap_or_default();
    let mut at = span.start;
    let (mut begin, mut end) = (None, None);
    for line in body.split_inclusive('\n') {
        let stripped = line.trim();
        if stripped == BEGIN {
            if begin.is_some() {
                return Err(Refusal::plain(text, Span { start: at, end: at }, Reason::MarkerMisplaced));
            }
            begin = Some(at);
        } else if stripped == END {
            if begin.is_none() || end.is_some() {
                return Err(Refusal::plain(text, Span { start: at, end: at }, Reason::MarkerMisplaced));
            }
            end = Some(at.saturating_add(line.len()));
        }
        at = at.saturating_add(line.len());
    }
    match (begin, end) {
        (None, None) => Ok(None),
        (Some(start), Some(end)) => Ok(Some(Marked { start, end })),
        (Some(start), None) | (None, Some(start)) => {
            Err(Refusal::plain(text, Span { start, end: start }, Reason::MarkerMisplaced))
        }
    }
}

/// What a move value is called: `Do` and the action's name with its first letter capitalised, so it can
/// never equal a status or an action.
pub fn move_value(name: &str) -> String {
    let mut made = String::from("Do");
    let mut letters = name.chars();
    if let Some(first) = letters.next() {
        made.extend(first.to_uppercase());
    }
    made.push_str(letters.as_str());
    made
}

fn refuse_missing<T>(module: &Indexed<'_>, named: &str) -> Result<T, Refusal> {
    Err(Refusal::at(module.text, module.module.span, Reason::MissingDeclaration, named))
}

/// A stretch of text, as written.
fn written<'a>(text: &'a str, span: Span) -> &'a str {
    text.get(span.start..span.end).unwrap_or_default()
}

/// A record module's child modules, each with what it is called, in file order.
fn children_of<'p, 'a>(program: &'p Program<'a>, wire_name: &str) -> Vec<&'p Indexed<'a>> {
    program
        .modules
        .iter()
        .filter(|module| !module.is_library && parent_of(module) == Some(wire_name))
        .collect()
}

/// The whole marked part of this module, what the loader compares byte for byte.
pub fn generated_part(program: &Program<'_>, index: usize) -> Result<String, Refusal> {
    let Some(module) = program.module(index) else {
        return Ok(String::new());
    };
    let mut out = String::new();
    out.push_str("  ");
    out.push_str(BEGIN);
    out.push('\n');
    if record_of(module).is_some() {
        write_record_part(program, module, &mut out)?;
    } else {
        write_app_part(program, &mut out);
    }
    out.push_str("  ");
    out.push_str(END);
    out.push('\n');
    Ok(out)
}

/// One record type's tables, templates and wrapper.
fn write_record_part(program: &Program<'_>, module: &Indexed<'_>, out: &mut String) -> Result<(), Refusal> {
    let Some((wire_name, status)) = record_of(module) else {
        return refuse_missing(module, "record");
    };
    let Some(moves) = moves_of(module) else {
        return Err(Refusal::at(module.text, module.module.span, Reason::NotLiteral, "moves"));
    };
    let children = children_of(program, wire_name);
    let table = module.name;
    let mut id_type = String::from(wire_name);
    id_type.push_str("Id");

    let mut inputs: Vec<(&str, String)> = Vec::new();
    for one in &moves {
        let mut apply = String::from(one.name);
        apply.push_str("_apply");
        let Some(definition) = module.definitions.get(apply.as_str()) else {
            return refuse_missing(module, &apply);
        };
        let Some((parameters, _)) = annotated(definition) else {
            return Err(Refusal::at(module.text, definition.span, Reason::NotFullyTyped, &apply));
        };
        let Some(input) = parameters.iter().rev().nth(1) else {
            return Err(Refusal::at(module.text, definition.span, Reason::ApplyNotAMove, &apply));
        };
        inputs.push((one.name, written(module.text, input.span).to_string()));
    }

    out.push_str("  type Do =\n");
    if inputs.is_empty() {
        out.push_str("    | NoMoveDeclared\n");
    }
    for (name, input) in &inputs {
        out.push_str("    | ");
        out.push_str(&move_value(name));
        out.push('(');
        out.push_str(input);
        out.push_str(")\n");
    }
    if !children.is_empty() {
        out.push_str("  type View = {\n    id: ");
        out.push_str(&id_type);
        out.push_str(",\n    self: Row,\n");
        for child in &children {
            let Some((child_wire, _)) = record_of(child) else {
                return refuse_missing(child, "record");
            };
            out.push_str("    ");
            out.push_str(child.name);
            out.push_str("_rows: ");
            out.push_str(child.name);
            out.push_str("::");
            out.push_str(child_wire);
            out.push_str("Id -> ");
            out.push_str(child.name);
            out.push_str("::Row,\n");
        }
        out.push_str("  }\n");
    }
    out.push_str("  var ");
    out.push_str(table);
    out.push_str("_rows: ");
    out.push_str(&id_type);
    out.push_str(" -> Row\n  var ");
    out.push_str(table);
    out.push_str("_out: List[Follow[Do, Msg, Ask]]\n");
    write_table_action(table, "_init", "Map()", out);
    let mut same = String::from(table);
    same.push_str("_rows");
    write_table_action(table, "_keep", &same, out);

    for (one, (_, input)) in moves.iter().zip(&inputs) {
        write_template(module, one, input, &id_type, status, &children, out);
    }
    write_step(program, module, &moves, &inputs, out)?;
    Ok(())
}

fn write_table_action(table: &str, suffix: &str, rows: &str, out: &mut String) {
    out.push_str("  action ");
    out.push_str(table);
    out.push_str(suffix);
    out.push_str(": bool = all {\n    ");
    out.push_str(table);
    out.push_str("_rows' = ");
    out.push_str(rows);
    out.push_str(",\n    ");
    out.push_str(table);
    out.push_str("_out' = [],\n  }\n");
}

/// One action's template: the first move's, which checks the id is absent, or the existing record's, which
/// checks it is there and in a source status. One assignment per table of the entity group.
fn write_template(
    module: &Indexed<'_>,
    one: &crate::forms::MoveForm<'_>,
    input: &str,
    id_type: &str,
    status: &str,
    children: &[&Indexed<'_>],
    out: &mut String,
) {
    let table = module.name;
    let name = one.name;
    out.push_str("  action do_");
    out.push_str(name);
    out.push_str("(id: ");
    out.push_str(id_type);
    out.push_str(", i: ");
    out.push_str(input);
    out.push_str(", c: Ctx): bool = {\n");
    let view = match &one.from {
        Some(_) if !children.is_empty() => {
            out.push_str("    val v: View = {\n      id: id,\n      self: ");
            out.push_str(table);
            out.push_str("_rows.get(id),\n");
            for child in children {
                out.push_str("      ");
                out.push_str(child.name);
                out.push_str("_rows: children_of(");
                out.push_str(child.name);
                out.push_str("::");
                out.push_str(child.name);
                out.push_str("_rows, id),\n");
            }
            out.push_str("    }\n");
            "v".to_string()
        }
        Some(_) => {
            let mut row = String::from(table);
            row.push_str("_rows.get(id)");
            row
        }
        None => String::new(),
    };
    let mut call = String::new();
    call.push_str(name);
    call.push_str("_apply(");
    if one.from.is_some() {
        call.push_str(&view);
        call.push_str(", ");
    }
    call.push_str("i, c)");
    let has_view = one.from.is_some() && !children.is_empty();
    out.push_str("    all {\n");
    match &one.from {
        Some(statuses) => {
            out.push_str("      ");
            out.push_str(table);
            out.push_str("_rows.keys().contains(id),\n      Set(");
            let mut first = true;
            for source in *statuses {
                if !first {
                    out.push_str(", ");
                }
                first = false;
                out.push_str(written(module.text, source.span));
            }
            out.push_str(").contains(");
            if has_view {
                out.push_str("v.self");
            } else {
                out.push_str(&view);
            }
            out.push('.');
            out.push_str(status);
            out.push_str("),\n      ");
            out.push_str(name);
            out.push_str("_guard(");
            out.push_str(&view);
            out.push_str(", i, c),\n");
        }
        None => {
            out.push_str("      not(");
            out.push_str(table);
            out.push_str("_rows.keys().contains(id)),\n      ");
            out.push_str(name);
            out.push_str("_guard(i, c),\n");
        }
    }
    out.push_str("      ");
    out.push_str(table);
    out.push_str("_rows' = ");
    out.push_str(table);
    out.push_str("_rows.put(id, ");
    out.push_str(&call);
    out.push_str(".next");
    if has_view {
        out.push_str(".self");
    }
    out.push_str("),\n      ");
    out.push_str(table);
    out.push_str("_out' = ");
    out.push_str(&call);
    out.push_str(".follow,\n");
    for child in children {
        out.push_str("      ");
        out.push_str(child.name);
        out.push_str("::");
        out.push_str(child.name);
        out.push_str("_rows' = ");
        if has_view {
            out.push_str("written_over(");
            out.push_str(child.name);
            out.push_str("::");
            out.push_str(child.name);
            out.push_str("_rows, ");
            out.push_str(&call);
            out.push_str(".next.");
            out.push_str(child.name);
            out.push_str("_rows),\n");
        } else {
            out.push_str(child.name);
            out.push_str("::");
            out.push_str(child.name);
            out.push_str("_rows,\n");
        }
        out.push_str("      ");
        out.push_str(child.name);
        out.push_str("::");
        out.push_str(child.name);
        out.push_str("_out' = [],\n");
    }
    out.push_str("    }\n  }\n");
}

/// The one place `nondet`, `oneOf` and `any` stand: what Quint's simulator picks from.
fn write_step(
    program: &Program<'_>,
    module: &Indexed<'_>,
    moves: &[crate::forms::MoveForm<'_>],
    inputs: &[(&str, String)],
    out: &mut String,
) -> Result<(), Refusal> {
    let table = module.name;
    out.push_str("  action ");
    out.push_str(table);
    out.push_str("_step(c: Ctx): bool = ");
    if moves.is_empty() {
        out.push_str(table);
        out.push_str("_keep\n");
        return Ok(());
    }
    out.push_str("{\n    nondet id = oneOf(wrapper_ids)\n    any {\n");
    let index = program.module_named(module.name).unwrap_or_default();
    for (name, _) in inputs {
        write_move_pick(program, index, module, name, out)?;
    }
    out.push_str("    }\n  }\n");
    Ok(())
}

/// One move of the wrapper: a pick per key of its input, then the move.
fn write_move_pick(
    program: &Program<'_>,
    index: usize,
    module: &Indexed<'_>,
    name: &str,
    out: &mut String,
) -> Result<(), Refusal> {
    let mut apply = String::from(name);
    apply.push_str("_apply");
    let parameter = module.definitions.get(apply.as_str()).and_then(|definition| annotated(definition));
    let input = parameter.as_ref().and_then(|(parameters, _)| parameters.iter().rev().nth(1).copied());
    out.push_str("      { ");
    let mut literal = String::new();
    match input.map(|ty| &ty.kind) {
        Some(TypeKind::Named(named)) => {
            let declared = program.find_type(index, named);
            match declared {
                Some((_, TypeDeclared::Alias { aliased, .. })) => match &aliased.kind {
                    TypeKind::Record(row) => {
                        literal.push_str("{ ");
                        for field in &row.fields {
                            out.push_str("nondet k_");
                            out.push_str(field.label.text);
                            out.push_str(" = oneOf(");
                            out.push_str(&samples(program, index, &field.field_type, DepthLeft::of(RECURSION)));
                            out.push_str(") ");
                            literal.push_str(field.label.text);
                            literal.push_str(": k_");
                            literal.push_str(field.label.text);
                            literal.push_str(", ");
                        }
                        literal.push('}');
                    }
                    _ => literal.push_str("Nothing"),
                },
                Some(_) | None => literal.push_str("Nothing"),
            }
        }
        Some(_) | None => literal.push_str("Nothing"),
    }
    out.push_str("do_");
    out.push_str(name);
    out.push_str("(id, ");
    out.push_str(&literal);
    out.push_str(", c) },\n");
    Ok(())
}

/// A set of a few values of this type, for the wrapper to pick from.
fn samples(program: &Program<'_>, index: usize, ty: &Type<'_>, depth: DepthLeft) -> String {
    let Ok(below) = depth.deeper() else {
        return String::from("Set()");
    };
    match &ty.kind {
        TypeKind::Int => String::from("Set(0, 1)"),
        TypeKind::Bool => String::from("Set(true, false)"),
        TypeKind::Str => String::from("Set(\"a\", \"b\")"),
        TypeKind::Set(item) => {
            let mut made = String::from("Set(Set(), ");
            made.push_str(&samples(program, index, item, below.child()));
            made.push(')');
            made
        }
        TypeKind::List(_) => String::from("Set([])"),
        TypeKind::Function { .. } => String::from("Set(Map())"),
        TypeKind::Application { constructor, .. } if constructor.last().text == "Opt" => String::from("Set(None)"),
        TypeKind::Named(named) => match program.find_type(index, named) {
            Some((behind, _)) => sample_of_name(program, behind, named.last().text, &below),
            None => String::from("Set()"),
        },
        TypeKind::Variable(_)
        | TypeKind::Operator { .. }
        | TypeKind::Unit
        | TypeKind::Tuple(_)
        | TypeKind::Record(_)
        | TypeKind::Application { .. } => String::from("Set()"),
    }
}

fn sample_of_name(program: &Program<'_>, index: usize, name: &str, below: &Below) -> String {
    let Some((behind, declared)) = program.find_plain_type(index, name) else {
        return String::from("Set()");
    };
    if program.is_from_library(behind) {
        match name {
            "Id" => return String::from("wrapper_ids"),
            "ForeignId" => return String::from("wrapper_foreign_ids"),
            "Time" => return String::from("wrapper_times"),
            "Millis" => return String::from("wrapper_spans"),
            "User" => return String::from("wrapper_users"),
            "Blob" => return String::from("wrapper_blobs"),
            "Principal" => return String::from("wrapper_people"),
            _ => {}
        }
    }
    match declared {
        TypeDeclared::Alias { aliased, .. } => samples(program, behind, aliased, below.child()),
        TypeDeclared::Bare { target, .. } => match below.child().deeper() {
            Ok(further) => sample_of_name(program, behind, target.text, &further),
            Err(_) => String::from("Set()"),
        },
        TypeDeclared::Sum { variants, .. } => {
            let mut made = String::from("Set(");
            let mut first = true;
            for variant in variants.iter().filter(|variant| variant.payload.is_none()) {
                if !first {
                    made.push_str(", ");
                }
                first = false;
                made.push_str(variant.label.text);
            }
            made.push(')');
            made
        }
        TypeDeclared::Abstract => String::from("Set()"),
    }
}

/// The app module's part: the clock and the whole file's `init` and `step`, which is all Quint's tools run.
fn write_app_part(program: &Program<'_>, out: &mut String) {
    let records: Vec<&Indexed<'_>> = program
        .modules
        .iter()
        .filter(|module| !module.is_library && record_of(module).is_some())
        .collect();
    out.push_str("  var now: Time\n  action init: bool = all {\n    now' = wrapper_start,\n");
    for record in &records {
        out.push_str("    ");
        out.push_str(record.name);
        out.push_str("::");
        out.push_str(record.name);
        out.push_str("_init,\n");
    }
    out.push_str("  }\n");
    out.push_str("  action step: bool = {\n    nondet principal = oneOf(wrapper_people)\n");
    out.push_str("    val c: Ctx = { now: now, principal: principal, cause: ByRequest }\n    all {\n");
    out.push_str("      now' = after(now, seconds(1)),\n      any {\n");
    for moved in &records {
        let wire_name = record_of(moved).map_or("", |(wire_name, _)| wire_name);
        let children = children_of(program, wire_name);
        out.push_str("        all {\n          ");
        out.push_str(moved.name);
        out.push_str("::");
        out.push_str(moved.name);
        out.push_str("_step(c),\n");
        for other in &records {
            let takes_it = other.name == moved.name || children.iter().any(|child| child.name == other.name);
            if !takes_it {
                out.push_str("          ");
                out.push_str(other.name);
                out.push_str("::");
                out.push_str(other.name);
                out.push_str("_keep,\n");
            }
        }
        out.push_str("        },\n");
    }
    out.push_str("      },\n    }\n  }\n");
}

/// The file with each module's marked part written anew, or added before its closing brace.
pub fn with_generated_parts(text: &str, program: &Program<'_>) -> Result<String, Refusal> {
    let mut out = String::new();
    let mut copied = 0;
    for (index, module) in program.modules.iter().enumerate() {
        if module.is_library || !core::ptr::eq(module.text, text) {
            continue;
        }
        let span = module.module.span;
        let (start, end) = match marked_part(text, span)? {
            Some(marked) => (marked.start, marked.end),
            None => {
                let close = span.end.saturating_sub(1);
                (close, close)
            }
        };
        out.push_str(text.get(copied..start).unwrap_or_default());
        out.push_str(&generated_part(program, index)?);
        copied = end;
    }
    out.push_str(text.get(copied..).unwrap_or_default());
    Ok(out)
}

/// Where the first difference between the marked part and what the generator writes stands.
pub fn first_difference(text: &str, marked: Marked, expected: &str) -> Location {
    let found = text.get(marked.start..marked.end).unwrap_or_default();
    let same = found
        .bytes()
        .zip(expected.bytes())
        .take_while(|(one, two)| one == two)
        .count();
    Location::of(text, marked.start.saturating_add(same))
}
