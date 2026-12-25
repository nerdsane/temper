//! A simulated move's value before its run fills it (S-READ-10, docs/design/sim-anywhere.md section 7): a value as it is,
//! `{"literal": v}`, which is `v` as it is, or `{"draw": d}`, which the run's seed fills. The program fills them
//! (`temper-simulate`'s `Draws`) and the route reads them for the people they may name (`Subjects`), by this one reading.

use temper_ir::errors::NotSimulable;
use temper_ir::json::Json;
use temper_ir::values::{Name, OpaqueId};

/// What a simulated value is before its run fills it.
pub enum Unfilled<'j> {
    /// `{"literal": v}`: `v`, taken as it is.
    Literal(&'j Json),
    /// `{"draw": d}`: what `d` draws.
    Draw(&'j Json),
    /// Anything else: itself, with what it holds filled.
    Value,
}

#[must_use]
pub fn unfilled(json: &Json) -> Unfilled<'_> {
    if let Some(held) = only(json, "literal") {
        return Unfilled::Literal(held);
    }
    only(json, "draw").map_or(Unfilled::Value, Unfilled::Draw)
}

/// The one member of an object that has only that member.
#[must_use]
pub fn only<'j>(json: &'j Json, key: &str) -> Option<&'j Json> {
    match json {
        Json::Object(fields) => match fields.as_slice() {
            [(name, value)] if name == key => Some(value),
            [] | [_] | [_, _, ..] => None,
        },
        Json::Null | Json::Bool(_) | Json::Number(_) | Json::Text(_) | Json::Array(_) => None,
    }
}

/// Each value this may be once its run fills it, as far as a person it names goes: a value as it is, a literal's, and
/// each a `one_of` draw lists; an `int` or `seed` draw is a number and names no one. A draw or a literal held inside a
/// value is not looked into, so a subject one gives names no one the route asks about.
#[must_use]
pub fn may_be(json: &Json) -> Vec<&Json> {
    match unfilled(json) {
        Unfilled::Literal(held) => vec![held],
        Unfilled::Draw(draw) => match only(draw, "one_of") {
            Some(Json::Array(values)) => values.iter().collect(),
            Some(_) | None => Vec::new(),
        },
        Unfilled::Value => vec![json],
    }
}

/// `<Type>('<id>')`, as a route names a record.
///
/// # Errors
///
/// Why the text names no record so.
pub fn record_named(named: &str) -> Result<(Name, OpaqueId), NotSimulable> {
    let refused = || NotSimulable(format!("{named} names no record as <Type>('<id>')"));
    let (set, rest) = named.split_once("('").ok_or_else(refused)?;
    let id = rest.strip_suffix("')").ok_or_else(refused)?;
    let set = Name::parse(set).map_err(|_| refused())?;
    Ok((set, OpaqueId::new(id.to_owned())))
}
