//! v2's generator: what it writes into the marked part of a spec file (S-IR-02).
//!
//! It reads each module's authored declarations and writes the record's tables, one output variable per
//! type, its action templates and the wrapper Quint's simulator runs, so Quint's tools read the file as it
//! stands. The loader runs this again on what it admits and refuses any difference.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use temper_ir::limits::{DepthLeft, RECURSION};
use temper_quint_parser::{DeclarationKind, Expr, Location, Span, Type, TypeKind};

use crate::forms::{StatusTimerForm, annotated, moves_of, parent_of, record_of, status_timers_of, texts_of, value_of};
use crate::lower::AGENT_KINDS;
use crate::program::{Indexed, Program, TypeDeclared};
use crate::refusal::{Reason, Refusal};
use crate::shape::in_marked_part;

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
                return Err(Refusal::plain(
                    text,
                    Span { start: at, end: at },
                    Reason::MarkerMisplaced,
                ));
            }
            begin = Some(at);
        } else if stripped == END {
            if begin.is_none() || end.is_some() {
                return Err(Refusal::plain(
                    text,
                    Span { start: at, end: at },
                    Reason::MarkerMisplaced,
                ));
            }
            end = Some(at.saturating_add(line.len()));
        }
        at = at.saturating_add(line.len());
    }
    match (begin, end) {
        (None, None) => Ok(None),
        (Some(start), Some(end)) => Ok(Some(Marked { start, end })),
        (Some(start), None) | (None, Some(start)) => Err(Refusal::plain(
            text,
            Span { start, end: start },
            Reason::MarkerMisplaced,
        )),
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

/// Does this record module's `Do` name its variants by the module as well? Quint 0.33 types the constructor of a sum of
/// one variant as a sum of more variants with that label declared before it, in any module, imported or not, so a `Msg` of
/// one variant under the convention above, after the `Do` of two or more its receiver's moves make, is refused, and two
/// records that each send the other one are refused whichever comes first (DST findings 192). So where a label of this
/// `Do` is one another module's sum declares too, in its authored part or as the `Do` written here, and one of the two
/// sums has one variant and the other more, each variant here is `<module>_Do<Action>`, and a `pure def` under the
/// convention's name makes it, so the authored part reads as it did. Either order counts, as Quint's error holds to none
/// v2 promises. A module whose labels no such sum shares is written as before, byte for byte.
fn names_its_moves_apart(program: &Program<'_>, index: usize, labels: &[String]) -> Result<bool, Refusal> {
    let alone = labels.len() == 1;
    for (other, module) in program.modules.iter().enumerate() {
        if other == index {
            continue;
        }
        for sum in sums_of(module)? {
            if (sum.len() == 1) != alone && sum.iter().any(|label| labels.contains(label)) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// Each sum a module declares, as its labels: each of its authored part, a bare `type T = A` as a sum of one, and for a
/// record module with moves, the `Do` written here, under the convention's names. A marked part's own is left out, so
/// what is written depends on nothing a marked part held.
fn sums_of(module: &Indexed<'_>) -> Result<Vec<Vec<String>>, Refusal> {
    let marked = marked_part(module.text, module.module.span)?;
    let mut sums: Vec<Vec<String>> = Vec::new();
    for declaration in &module.module.declarations {
        if in_marked_part(declaration, marked) {
            continue;
        }
        if let DeclarationKind::SumType { variants, .. } = &declaration.kind {
            sums.push(variants.iter().map(|variant| variant.label.text.to_string()).collect());
        } else if let DeclarationKind::BareTypeName { target, .. } = &declaration.kind {
            sums.push(alloc::vec![target.text.to_string()]);
        }
    }
    if !module.is_library && record_of(module).is_some() {
        let moves = moves_of(module).unwrap_or_default();
        if !moves.is_empty() {
            sums.push(moves.iter().map(|one| move_value(one.name)).collect());
        }
    }
    Ok(sums)
}

fn refuse_missing<T>(module: &Indexed<'_>, named: &str) -> Result<T, Refusal> {
    Err(Refusal::at(
        module.text,
        module.module.span,
        Reason::MissingDeclaration,
        named,
    ))
}

/// A stretch of text, as written.
fn written(text: &str, span: Span) -> &str {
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
        return Err(Refusal::at(
            module.text,
            module.module.span,
            Reason::NotLiteral,
            "moves",
        ));
    };
    let children = children_of(program, wire_name);
    let Some(timers) = status_timers_of(module) else {
        return Err(Refusal::at(
            module.text,
            module.module.span,
            Reason::NotLiteral,
            "status_timers",
        ));
    };
    let table = module.name;
    let mut id_type = String::from(wire_name);
    id_type.push_str("Id");

    let mut inputs: Vec<(&str, String)> = Vec::new();
    for one in &moves {
        if !one.name.chars().next().is_some_and(char::is_lowercase) {
            return Err(Refusal::at(module.text, one.span, Reason::MoveNotLowerCase, one.name));
        }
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

    let index = program.module_named(module.name).unwrap_or_default();
    let labels: Vec<String> = inputs.iter().map(|(name, _)| move_value(name)).collect();
    let apart = !labels.is_empty() && names_its_moves_apart(program, index, &labels)?;
    out.push_str("  type Do =\n");
    if inputs.is_empty() {
        out.push_str("    | NoMoveDeclared\n");
    }
    for ((_, input), label) in inputs.iter().zip(&labels) {
        out.push_str("    | ");
        if apart {
            out.extend([table, "_"]);
        }
        out.push_str(label);
        out.push('(');
        out.push_str(input);
        out.push_str(")\n");
    }
    if apart {
        for ((_, input), label) in inputs.iter().zip(&labels) {
            out.extend([
                "  pure def ",
                label,
                "(i: ",
                input,
                "): Do = ",
                table,
                "_",
                label,
                "(i)\n",
            ]);
        }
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
            out.extend([child.name, "::", child_wire, "Id -> ", child.name, "::Row,\n"]);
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

    let on_status: Vec<OnStatus<'_>> = timers
        .iter()
        .map(|timer| OnStatus {
            timer: *timer,
            fire: move_value(timer.fires),
            input: no_input(program, index, module, timer.fires),
        })
        .collect();
    let part = RecordPart {
        module,
        id_type: &id_type,
        status,
        children: &children,
        on_status: &on_status,
    };
    for (one, (_, input)) in moves.iter().zip(&inputs) {
        let start = one.from.map_or(Start::Absent, Start::Present);
        write_template(&part, one, start, input, out);
        if one.opening {
            if !module.definitions.contains_key("initial") {
                return refuse_missing(module, "initial");
            }
            write_template(&part, one, Start::Blank, input, out);
        }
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

/// What every template of one record type reads.
struct RecordPart<'p, 'a> {
    module: &'p Indexed<'a>,
    id_type: &'p str,
    status: &'a str,
    children: &'p [&'p Indexed<'a>],
    on_status: &'p [OnStatus<'a>],
}

/// A timer on a status, as a template writes what the step does with it: its move's value, with no input.
struct OnStatus<'a> {
    timer: StatusTimerForm<'a>,
    fire: String,
    input: String,
}

/// What a move takes when it is given nothing: `Nothing`, or each field of its input record left out, which a timer on
/// a status gives the move it fires (S-WORK-01).
fn no_input(program: &Program<'_>, index: usize, module: &Indexed<'_>, name: &str) -> String {
    let mut apply = String::from(name);
    apply.push_str("_apply");
    let input = module
        .definitions
        .get(apply.as_str())
        .and_then(|definition| annotated(definition))
        .and_then(|(parameters, _)| parameters.iter().rev().nth(1).copied());
    if let Some(ty) = input
        && let TypeKind::Named(named) = &ty.kind
        && let Some((_, TypeDeclared::Alias { aliased, .. })) = program.find_type(index, named)
        && let TypeKind::Record(row) = &aliased.kind
    {
        let mut literal = String::from("{ ");
        for field in &row.fields {
            literal.extend([field.label.text, ": None, "]);
        }
        literal.push('}');
        return literal;
    }
    String::from("Nothing")
}

/// What a template's move leaves of each timer on its record's status, after what its apply follows: an arming where the
/// move enters the status and a cancel where it leaves it, as the step works it out (S-WORK-01). A record with none
/// leaves its templates as they were.
fn write_on_status(part: &RecordPart<'_, '_>, was: Option<&str>, now: &str, out: &mut String) {
    for one in part.on_status {
        let status = written(part.module.text, one.timer.while_in.span);
        let is_now = format!("{now} == {status}");
        let enters = match was {
            Some(was) => format!("not({was} == {status}) and {is_now}"),
            None => is_now.clone(),
        };
        out.extend([
            ".concat(if (",
            &enters,
            ") [ArmTimer({ timer: \"",
            one.timer.name,
            "\", input: ",
            &one.fire,
            "(",
            &one.input,
            ") })] else [])",
        ]);
        if let Some(was) = was {
            out.extend([
                ".concat(if (",
                was,
                " == ",
                status,
                " and not(",
                &is_now,
                ")) [CancelTimer(\"",
                one.timer.name,
                "\")] else [])",
            ]);
        }
    }
}

/// What a template starts from.
#[derive(Clone, Copy)]
enum Start<'a> {
    /// A first move: the id is absent, and its guard and apply read no record.
    Absent,
    /// A move on an existing record, in one of these statuses.
    Present(&'a [Expr<'a>]),
    /// An action declared opening, on an absent id: its guard and apply read the record's `initial`.
    Blank,
}

/// What an opening action's template on an absent id is called, beside its name's own. Both are one wire name.
const ON_AN_ABSENT_ID: &str = "_first";

/// One action's template: the first move's, which checks the id is absent, or the existing record's, which
/// checks it is there and in a source status. One assignment per table of the entity group.
fn write_template(
    part: &RecordPart<'_, '_>,
    one: &crate::forms::MoveForm<'_>,
    start: Start<'_>,
    input: &str,
    out: &mut String,
) {
    let RecordPart {
        module,
        id_type,
        status,
        children,
        on_status: _,
    } = *part;
    let table = module.name;
    let name = one.name;
    out.push_str("  action do_");
    out.push_str(name);
    if matches!(start, Start::Blank) {
        out.push_str(ON_AN_ABSENT_ID);
    }
    out.push_str("(id: ");
    out.push_str(id_type);
    out.push_str(", i: ");
    out.push_str(input);
    out.push_str(", c: Ctx): bool = {\n");
    let mut read_row = String::from(table);
    read_row.push_str("_rows.get(id)");
    let row = match start {
        Start::Absent => "",
        Start::Present(_) => read_row.as_str(),
        Start::Blank => "initial",
    };
    let reads_a_record = !matches!(start, Start::Absent);
    let has_view = reads_a_record && !children.is_empty();
    let view = if has_view {
        out.push_str("    val v: View = {\n      id: id,\n      self: ");
        out.push_str(row);
        out.push_str(",\n");
        for child in children {
            out.extend([
                "      ",
                child.name,
                "_rows: children_of(",
                child.name,
                "::",
                child.name,
                "_rows, id),\n",
            ]);
        }
        out.push_str("    }\n");
        "v"
    } else {
        row
    };
    let mut call = String::new();
    call.push_str(name);
    call.push_str("_apply(");
    if reads_a_record {
        call.push_str(view);
        call.push_str(", ");
    }
    call.push_str("i, c)");
    out.push_str("    all {\n");
    match start {
        Start::Present(statuses) => {
            out.push_str("      ");
            out.push_str(table);
            out.push_str("_rows.keys().contains(id),\n      Set(");
            let mut first = true;
            for source in statuses {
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
                out.push_str(view);
            }
            out.extend([".", status, "),\n      "]);
            out.push_str(name);
            out.push_str("_guard(");
            out.push_str(view);
            out.push_str(", i, c),\n");
        }
        Start::Absent | Start::Blank => {
            out.push_str("      not(");
            out.push_str(table);
            out.push_str("_rows.keys().contains(id)),\n      ");
            out.push_str(name);
            out.push_str("_guard(");
            if reads_a_record {
                out.push_str(view);
                out.push_str(", ");
            }
            out.push_str("i, c),\n");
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
    out.push_str(".follow");
    let mut was = String::new();
    if matches!(start, Start::Present(_)) {
        was.push_str(if has_view { "v.self" } else { view });
        was.extend([".", status]);
    }
    let mut now = call.clone();
    now.push_str(".next");
    if has_view {
        now.push_str(".self");
    }
    now.extend([".", status]);
    write_on_status(part, (!was.is_empty()).then_some(was.as_str()), &now, out);
    out.push_str(",\n");
    for child in children {
        out.extend(["      ", child.name, "::", child.name, "_rows' = "]);
        if has_view {
            out.extend([
                "written_over(",
                child.name,
                "::",
                child.name,
                "_rows, ",
                &call,
                ".next.",
                child.name,
                "_rows),\n",
            ]);
        } else {
            out.extend([child.name, "::", child.name, "_rows,\n"]);
        }
        out.extend(["      ", child.name, "::", child.name, "_out' = [],\n"]);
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
    for (one, (name, _)) in moves.iter().zip(inputs) {
        write_move_pick(program, index, module, name, "", out)?;
        if one.opening {
            write_move_pick(program, index, module, name, ON_AN_ABSENT_ID, out)?;
        }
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
    template_ends: &str,
    out: &mut String,
) -> Result<(), Refusal> {
    let mut apply = String::from(name);
    apply.push_str("_apply");
    let parameter = module
        .definitions
        .get(apply.as_str())
        .and_then(|definition| annotated(definition));
    let input = parameter
        .as_ref()
        .and_then(|(parameters, _)| parameters.iter().rev().nth(1).copied());
    out.push_str("      { ");
    let mut literal = String::from("Nothing");
    let named = input.and_then(|ty| match &ty.kind {
        TypeKind::Named(named) => Some(named),
        TypeKind::Int
        | TypeKind::Str
        | TypeKind::Bool
        | TypeKind::Variable(_)
        | TypeKind::Set(_)
        | TypeKind::List(_)
        | TypeKind::Function { .. }
        | TypeKind::Operator { .. }
        | TypeKind::Unit
        | TypeKind::Tuple(_)
        | TypeKind::Record(_)
        | TypeKind::Application { .. } => None,
    });
    if let Some(named) = named
        && let Some((_, TypeDeclared::Alias { aliased, .. })) = program.find_type(index, named)
        && let TypeKind::Record(row) = &aliased.kind
    {
        literal = String::from("{ ");
        for field in &row.fields {
            out.extend(["nondet k_", field.label.text, " = oneOf("]);
            out.push_str(&samples(program, index, &field.field_type, DepthLeft::of(RECURSION)));
            out.push_str(") ");
            literal.extend([field.label.text, ": k_", field.label.text, ", "]);
        }
        literal.push('}');
    }
    out.push_str("do_");
    out.push_str(name);
    out.push_str(template_ends);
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
            Some((behind, _)) => sample_of_name(program, behind, named.last().text, below.child()),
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

fn sample_of_name(program: &Program<'_>, index: usize, name: &str, depth: DepthLeft) -> String {
    let Ok(below) = depth.deeper() else {
        return String::from("Set()");
    };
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
        TypeDeclared::Bare { target, .. } => sample_of_name(program, behind, target.text, below.child()),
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

/// Who Quint's simulator picks a caller from: an agent of each kind the app declares, beside the library's own.
fn people_to_pick_from(program: &Program<'_>) -> String {
    let declared = program.modules.last().and_then(|app| value_of(app, AGENT_KINDS));
    let kinds = declared.and_then(texts_of).filter(|kinds| !kinds.is_empty());
    kinds.map_or_else(
        || String::from("wrapper_people"),
        |kinds| {
            let quoted: Vec<String> = kinds.iter().map(|kind| format!("\"{kind}\"")).collect();
            format!("wrapper_people_of(Set({}))", quoted.join(", "))
        },
    )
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
        out.extend(["    ", record.name, "::", record.name, "_init,\n"]);
    }
    out.push_str("  }\n");
    out.push_str("  action step: bool = {\n    nondet principal = oneOf(");
    out.push_str(&people_to_pick_from(program));
    out.push_str(")\n");
    out.push_str("    val c: Ctx = { now: now, principal: principal, cause: ByRequest }\n    all {\n");
    out.push_str("      now' = after(now, seconds(1)),\n      any {\n");
    for moved in &records {
        let wire_name = record_of(moved).map_or("", |(wire_name, _)| wire_name);
        let children = children_of(program, wire_name);
        out.extend(["        all {\n          ", moved.name, "::", moved.name, "_step(c),\n"]);
        for other in &records {
            let takes_it = other.name == moved.name || children.iter().any(|child| child.name == other.name);
            if !takes_it {
                out.extend(["          ", other.name, "::", other.name, "_keep,\n"]);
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
        if module.is_library || module.text != text {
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
