//! Reading a declaration's literal syntax, with nothing evaluated (S-IR-02). The generator and the lowering
//! both read a form through these, so a form means one thing to both.

use alloc::vec::Vec;

use temper_quint_parser::{Expr, ExprKind, OperatorDefinition, Signature, Type};

use crate::program::Indexed;

/// A definition's literal value: `pure val <name>: T = <this>`.
pub fn value_of<'a>(module: &Indexed<'a>, name: &str) -> Option<&'a Expr<'a>> {
    module.definitions.get(name).and_then(|definition| definition.body.as_ref())
}

/// The items of a literal list: `[a, b]` or `List(a, b)`.
pub fn list_items<'a>(expr: &'a Expr<'a>) -> Option<&'a [Expr<'a>]> {
    match &expr.kind {
        ExprKind::List(items) => Some(items),
        ExprKind::Call { operator, arguments } if operator.as_plain().is_some_and(|plain| plain.text == "List") => {
            Some(arguments)
        }
        _ => None,
    }
}

/// One field of a literal record: `{ label: this }`.
pub fn field_of<'a>(expr: &'a Expr<'a>, label: &str) -> Option<&'a Expr<'a>> {
    match &expr.kind {
        ExprKind::Record { spread: None, fields } => fields
            .iter()
            .find(|field| field.label.text == label)
            .map(|field| &field.value),
        _ => None,
    }
}

/// Literal text.
pub fn text_of<'a>(expr: &Expr<'a>) -> Option<&'a str> {
    match &expr.kind {
        ExprKind::Text(text) => Some(text.text),
        _ => None,
    }
}

/// A literal constructor: `Name`, or `Name(payload)`.
pub fn constructor_of<'a>(expr: &'a Expr<'a>) -> Option<(&'a str, Option<&'a Expr<'a>>)> {
    match &expr.kind {
        ExprKind::Name(name) => name.as_plain().map(|plain| (plain.text, None)),
        ExprKind::Call { operator, arguments } => {
            let plain = operator.as_plain()?;
            match arguments.as_slice() {
                [payload] => Some((plain.text, Some(payload))),
                _ => None,
            }
        }
        _ => None,
    }
}

/// The items of a literal list of literal text.
pub fn texts_of<'a>(expr: &'a Expr<'a>) -> Option<Vec<&'a str>> {
    list_items(expr)?.iter().map(text_of).collect()
}

/// A definition's parameter types, in order, with the type of its result.
pub fn annotated<'a>(definition: &'a OperatorDefinition<'a>) -> Option<(Vec<&'a Type<'a>>, &'a Type<'a>)> {
    match &definition.signature {
        Signature::Annotated { parameters, result } => {
            Some((parameters.iter().map(|parameter| &parameter.annotation).collect(), result))
        }
        Signature::Plain { parameters, annotation: Some(annotation) } if parameters.is_empty() => {
            Some((Vec::new(), annotation))
        }
        Signature::Plain { .. } => None,
    }
}

/// One of a record's moves, as `moves` declares it.
pub struct MoveForm<'a> {
    pub name: &'a str,
    /// The statuses it may start from, or none for a first move.
    pub from: Option<&'a [Expr<'a>]>,
    pub span: temper_quint_parser::Span,
}

/// A record module's declared moves.
pub fn moves_of<'a>(module: &Indexed<'a>) -> Option<Vec<MoveForm<'a>>> {
    let Some(moves) = value_of(module, "moves") else {
        return Some(Vec::new());
    };
    let mut found = Vec::new();
    for item in list_items(moves)? {
        let name = text_of(field_of(item, "name")?)?;
        let from = match constructor_of(field_of(item, "from")?)? {
            ("FirstMove", None) => None,
            ("Statuses", Some(list)) => Some(list_items(list)?),
            _ => return None,
        };
        found.push(MoveForm { name, from, span: item.span });
    }
    Some(found)
}

/// The wire name of a record module: `record.name`, and the field that is its status.
pub fn record_of<'a>(module: &Indexed<'a>) -> Option<(&'a str, &'a str)> {
    let record = value_of(module, "record")?;
    Some((text_of(field_of(record, "name")?)?, text_of(field_of(record, "status")?)?))
}

/// The record a module's `ChildOf` mark names: the parent that owns it.
pub fn parent_of<'a>(module: &Indexed<'a>) -> Option<&'a str> {
    let marks = value_of(module, "marks")?;
    list_items(marks)?.iter().find_map(|mark| match constructor_of(mark)? {
        ("ChildOf", Some(parent)) => text_of(parent),
        _ => None,
    })
}
