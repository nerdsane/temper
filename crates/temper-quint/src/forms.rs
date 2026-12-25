use alloc::string::String;
use alloc::vec::Vec;

use temper_ir::limits::{DepthLeft, RECURSION};
use temper_quint_parser::{Expr, ExprKind, OperatorDefinition, Row, Signature, Type, TypeKind};

use crate::program::{Indexed, Program, TypeDeclared};
use crate::refusal::{Reason, Refusal};

pub fn value_of<'a>(module: &Indexed<'a>, name: &str) -> Option<&'a Expr<'a>> {
    module
        .definitions
        .get(name)
        .and_then(|definition| definition.body.as_ref())
}

pub fn list_items<'a>(expr: &'a Expr<'a>) -> Option<&'a [Expr<'a>]> {
    if let ExprKind::List(items) = &expr.kind {
        return Some(items);
    }
    if let ExprKind::Call { operator, arguments } = &expr.kind
        && operator.as_plain().is_some_and(|plain| plain.text == "List")
    {
        return Some(arguments);
    }
    None
}

pub fn field_of<'a>(expr: &'a Expr<'a>, label: &str) -> Option<&'a Expr<'a>> {
    let ExprKind::Record { spread: None, fields } = &expr.kind else {
        return None;
    };
    fields
        .iter()
        .find(|field| field.label.text == label)
        .map(|field| &field.value)
}

pub fn text_of<'a>(expr: &Expr<'a>) -> Option<&'a str> {
    if let ExprKind::Text(text) = &expr.kind {
        return Some(text.text);
    }
    None
}

pub fn constructor_of<'a>(expr: &'a Expr<'a>) -> Option<(&'a str, Option<&'a Expr<'a>>)> {
    if let ExprKind::Name(name) = &expr.kind {
        return name.as_plain().map(|plain| (plain.text, None));
    }
    let ExprKind::Call { operator, arguments } = &expr.kind else {
        return None;
    };
    let plain = operator.as_plain()?;
    let [payload] = arguments.as_slice() else {
        return None;
    };
    Some((plain.text, Some(payload)))
}

pub fn texts_of<'a>(expr: &'a Expr<'a>) -> Option<Vec<&'a str>> {
    list_items(expr)?.iter().map(text_of).collect()
}

pub fn annotated<'a>(definition: &'a OperatorDefinition<'a>) -> Option<(Vec<&'a Type<'a>>, &'a Type<'a>)> {
    match &definition.signature {
        Signature::Annotated { parameters, result } => Some((
            parameters.iter().map(|parameter| &parameter.annotation).collect(),
            result,
        )),
        Signature::Plain {
            parameters,
            annotation: Some(annotation),
        } if parameters.is_empty() => Some((Vec::new(), annotation)),
        Signature::Plain { .. } => None,
    }
}

pub struct MoveForm<'a> {
    pub name: &'a str,
    pub from: Option<&'a [Expr<'a>]>,
    pub opening: bool,
    /// Declared `Imported`: a first move, so `from` is `None`, that brings its record in from another system
    /// (S-EVOLVE-05).
    pub imported: bool,
    pub span: temper_quint_parser::Span,
}

pub fn moves_of<'a>(module: &Indexed<'a>) -> Option<Vec<MoveForm<'a>>> {
    let Some(moves) = value_of(module, "moves") else {
        return Some(Vec::new());
    };
    let mut found = Vec::new();
    for item in list_items(moves)? {
        let name = text_of(field_of(item, "name")?)?;
        let (from, opening, imported) = match constructor_of(field_of(item, "from")?)? {
            ("FirstMove", None) => (None, false, false),
            ("Imported", None) => (None, false, true),
            ("Statuses", Some(list)) => (Some(list_items(list)?), false, false),
            ("Opening", Some(list)) => (Some(list_items(list)?), true, false),
            _ => return None,
        };
        found.push(MoveForm {
            name,
            from,
            opening,
            imported,
            span: item.span,
        });
    }
    Some(found)
}

#[derive(Clone, Copy, Debug)]
pub struct StatusTimerForm<'a> {
    pub name: &'a str,
    pub while_in: &'a Expr<'a>,
    pub fires: &'a str,
}

pub fn status_timers_of<'a>(module: &Indexed<'a>) -> Option<Vec<StatusTimerForm<'a>>> {
    let Some(timers) = value_of(module, "status_timers") else {
        return Some(Vec::new());
    };
    let mut found = Vec::new();
    for item in list_items(timers)? {
        found.push(StatusTimerForm {
            name: text_of(field_of(item, "name")?)?,
            while_in: field_of(item, "while_in")?,
            fires: text_of(field_of(item, "fires")?)?,
        });
    }
    Some(found)
}

pub fn record_of<'a>(module: &Indexed<'a>) -> Option<(&'a str, &'a str)> {
    let record = value_of(module, "record")?;
    Some((
        text_of(field_of(record, "name")?)?,
        text_of(field_of(record, "status")?)?,
    ))
}

/// Does this move's guard or apply take a View first? A child's move that reads its entity group does (decision 204 (c)).
pub fn takes_a_view(definition: &OperatorDefinition<'_>) -> bool {
    let first = annotated(definition).and_then(|(parameters, _)| parameters.first().copied());
    first.is_some_and(|ty| matches!(&ty.kind, TypeKind::Named(named) if named.last().text == "View"))
}

pub fn parent_of<'a>(module: &Indexed<'a>) -> Option<&'a str> {
    let marks = value_of(module, "marks")?;
    list_items(marks)?.iter().find_map(|mark| match constructor_of(mark)? {
        ("ChildOf", Some(parent)) => text_of(parent),
        _ => None,
    })
}

pub fn move_value(name: &str) -> String {
    let mut made = String::from("Do");
    let mut letters = name.chars();
    if let Some(first) = letters.next() {
        made.extend(first.to_uppercase());
    }
    made.push_str(letters.as_str());
    made
}

pub(crate) enum ResolvedInput<'a> {
    Empty,
    Record { module: usize, row: &'a Row<'a> },
}

/// Resolves a move's input annotation to either the library's `NoInput` (`Empty`) or a closed record (`Record`),
/// following aliases (`Alias`, `Bare`, and imported types) from each step's defining module.
/// Cycles, unknown types, and non-record non-empty inputs are refused at the app's line.
pub(crate) fn resolve_input<'a>(
    program: &Program<'a>,
    origin: usize,
    ty: &'a Type<'a>,
) -> Result<ResolvedInput<'a>, Refusal> {
    let origin_text = program.module(origin).map_or("", |found| found.text);
    let origin_span = ty.span;
    let mut seen: Vec<(usize, &'a str)> = Vec::new();
    let mut depth = DepthLeft::of(RECURSION);
    let mut current_module = origin;
    let mut current_ty = ty;
    loop {
        let below = depth
            .deeper()
            .map_err(|reached| Refusal::plain(origin_text, origin_span, Reason::Limit(reached)))?;
        depth = below.child();
        match &current_ty.kind {
            TypeKind::Record(row) if row.rest.is_none() => {
                return Ok(ResolvedInput::Record {
                    module: current_module,
                    row,
                });
            }
            TypeKind::Named(named) => {
                let Some((mut behind, mut declared)) = program.find_type(current_module, named) else {
                    let text = program.module(current_module).map_or(origin_text, |found| found.text);
                    return Err(Refusal::at(
                        text,
                        current_ty.span,
                        Reason::UnknownType,
                        named.last().text,
                    ));
                };
                let mut target_name = named.last().text;
                let mut step_module = current_module;
                let mut step_span = current_ty.span;
                loop {
                    if program.is_from_library(behind) && target_name == "NoInput" {
                        return Ok(ResolvedInput::Empty);
                    }
                    if seen.contains(&(behind, target_name)) {
                        return Err(Refusal::at(origin_text, origin_span, Reason::Cyclic, target_name));
                    }
                    seen.push((behind, target_name));
                    match declared {
                        TypeDeclared::Alias { head, aliased } => {
                            if !head.parameters.is_empty() {
                                let text = program.module(step_module).map_or(origin_text, |found| found.text);
                                return Err(Refusal::at(text, step_span, Reason::WrongArgumentCount, target_name));
                            }
                            current_module = behind;
                            current_ty = aliased;
                            break;
                        }
                        TypeDeclared::Bare { head, target } => {
                            if !head.parameters.is_empty() {
                                let text = program.module(step_module).map_or(origin_text, |found| found.text);
                                return Err(Refusal::at(text, step_span, Reason::WrongArgumentCount, target_name));
                            }
                            let below = depth
                                .deeper()
                                .map_err(|reached| Refusal::plain(origin_text, origin_span, Reason::Limit(reached)))?;
                            depth = below.child();
                            let Some((next_behind, next_declared)) = program.find_plain_type(behind, target.text)
                            else {
                                let text = program.module(behind).map_or(origin_text, |found| found.text);
                                return Err(Refusal::at(text, target.span, Reason::UnknownType, target.text));
                            };
                            step_module = behind;
                            step_span = target.span;
                            behind = next_behind;
                            target_name = target.text;
                            declared = next_declared;
                        }
                        TypeDeclared::Sum { .. }
                        | TypeDeclared::Abstract
                        | TypeDeclared::MoveSum
                        | TypeDeclared::RecordView => {
                            return Err(Refusal::at(
                                origin_text,
                                origin_span,
                                Reason::MoveInputNotARecord,
                                target_name,
                            ));
                        }
                    }
                }
            }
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
            | TypeKind::Application { .. } => {
                return Err(Refusal::plain(origin_text, origin_span, Reason::MoveInputNotARecord));
            }
        }
    }
}
