//! Reading a declaration's literal syntax, with nothing evaluated (S-IR-02). The generator and the lowering
//! both read a form through these, so a form means one thing to both.

use alloc::vec::Vec;

use temper_quint_parser::{Expr, ExprKind, OperatorDefinition, Signature, Type};

use crate::program::Indexed;

/// A definition's literal value: `pure val <name>: T = <this>`.
pub fn value_of<'a>(module: &Indexed<'a>, name: &str) -> Option<&'a Expr<'a>> {
    module
        .definitions
        .get(name)
        .and_then(|definition| definition.body.as_ref())
}

/// The items of a literal list: `[a, b]` or `List(a, b)`.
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

/// One field of a literal record: `{ label: this }`.
pub fn field_of<'a>(expr: &'a Expr<'a>, label: &str) -> Option<&'a Expr<'a>> {
    let ExprKind::Record { spread: None, fields } = &expr.kind else {
        return None;
    };
    fields
        .iter()
        .find(|field| field.label.text == label)
        .map(|field| &field.value)
}

/// Literal text.
pub fn text_of<'a>(expr: &Expr<'a>) -> Option<&'a str> {
    if let ExprKind::Text(text) = &expr.kind {
        return Some(text.text);
    }
    None
}

/// A literal constructor: `Name`, or `Name(payload)`.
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

/// The items of a literal list of literal text.
pub fn texts_of<'a>(expr: &'a Expr<'a>) -> Option<Vec<&'a str>> {
    list_items(expr)?.iter().map(text_of).collect()
}

/// A definition's parameter types, in order, with the type of its result.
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

/// One of a record's moves, as `moves` declares it.
pub struct MoveForm<'a> {
    pub name: &'a str,
    /// The statuses it may start from, or none for a first move.
    pub from: Option<&'a [Expr<'a>]>,
    /// Is it declared opening: on an absent id a first move from the record's `initial`, and on a present id
    /// a move from `from`?
    pub opening: bool,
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
        let (from, opening) = match constructor_of(field_of(item, "from")?)? {
            ("FirstMove", None) => (None, false),
            ("Statuses", Some(list)) => (Some(list_items(list)?), false),
            ("Opening", Some(list)) => (Some(list_items(list)?), true),
            _ => return None,
        };
        found.push(MoveForm {
            name,
            from,
            opening,
            span: item.span,
        });
    }
    Some(found)
}

/// One timer a record module declares on a status: its name, the status as written, and the move it fires.
#[derive(Clone, Copy, Debug)]
pub struct StatusTimerForm<'a> {
    pub name: &'a str,
    pub while_in: &'a Expr<'a>,
    pub fires: &'a str,
}

/// A record module's timers on its statuses (S-WORK-01).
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

/// The wire name of a record module: `record.name`, and the field that is its status.
pub fn record_of<'a>(module: &Indexed<'a>) -> Option<(&'a str, &'a str)> {
    let record = value_of(module, "record")?;
    Some((
        text_of(field_of(record, "name")?)?,
        text_of(field_of(record, "status")?)?,
    ))
}

/// The record a module's `ChildOf` mark names: the parent that owns it.
pub fn parent_of<'a>(module: &Indexed<'a>) -> Option<&'a str> {
    let marks = value_of(module, "marks")?;
    list_items(marks)?.iter().find_map(|mark| match constructor_of(mark)? {
        ("ChildOf", Some(parent)) => text_of(parent),
        _ => None,
    })
}
