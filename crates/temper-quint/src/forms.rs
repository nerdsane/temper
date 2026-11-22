use alloc::vec::Vec;

use temper_quint_parser::{Expr, ExprKind, OperatorDefinition, Signature, Type, TypeKind};

use crate::program::Indexed;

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
