//! One stated table: each value type's JSON form, both ways (S-IR-06, S-READ-03).
//!
//! | Type | JSON form |
//! | --- | --- |
//! | `Bool` | `true` or `false` |
//! | `Int` | a number of any size |
//! | `Text` | a string |
//! | `Time` | a number, milliseconds since the Unix epoch |
//! | `Milliseconds` | a number, never below zero |
//! | `Blob` | `{"hash": "<lower-case hex>", "size": <number>}`, out only |
//! | `Record` | an object with exactly its fields, each optional one held as a key holds an option |
//! | `List` | an array, in order |
//! | `Set` | an array in the values' order, with no value twice |
//! | `Map` | an array of `[key, value]` pairs in the keys' order, with no key twice |
//! | `Sum` | a payload-free variant's name as a string; else `{"<variant>": <payload>}` |
//! | the library's option, where a key holds it | what it holds, or the key left out for `None` |
//! | `Id` | a string, the opaque id, which its type says the record type of |
//! | `ForeignId` | a string, the opaque id, which its type says the alias of |
//! | `User` | a string, the opaque id |
//! | `Principal` | `{"kind": "<kind>", "id": "<id>", "acting_for": "<id>" or null}`, and `"agent_kind": "<name>"` for an agent of a kind, out only |
//!
//! So a value comes back from its form as the same value, given its type, and nothing else reads as it.
//! No type's form is `null` on the way in: a left-out optional input key means `None` (S-IR-06), which
//! `InputSchema::check_request` says, a left-out optional field of a record does too, and an object's keys are its
//! own to close. A blob's hash and size and a principal are what only the kernel gives (S-IR-06), so they leave and
//! never enter.
//!
//! An optional value has one form, both ways (S-IR-06, decision 191 (q)). Where a key holds it, an input key or a
//! record's field at any depth, its `Some` is the form of what it holds and its `None` is the key left out, so
//! `{"Some": v}` and `"None"` are no form of it there, unless what it holds reads them as itself: an option of text takes
//! the string `"None"` as that text. Where no key holds it (an item of a list or a set, a map's key or value, a variant's
//! payload, or an option's own value) nothing can be left out, so it keeps the sum's form, its one form there. Writing
//! that form needs the value's type, so [`to_json_as`] writes it and [`to_json`], which has no type, writes the sum's.
//!
//! A field that must keep a text form declares it (`DoorMark::KeepsTextForm`), and then its number is a
//! string of decimal digits, both ways. [`json_from_text`] is the one reader of JSON's own text, which takes the
//! numbers' digits through `Int::from_decimal`, and it holds no writer of it, which is the API's.

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use crate::errors::{InputError, LimitReached};
use crate::hash::hex_of;
use crate::kinds::App;
use crate::kinds::action::Action;
use crate::kinds::principal::{CallerKind, Principal};
use crate::kinds::record::Field;
use crate::limits::{Bytes, DepthLeft, RECURSION};
use crate::schema::InputKey;
use crate::sorted::{SortedMap, SortedSet};
use crate::values::{Blob, Int, Name, OpaqueId, Time, Type, Value};

/// One JSON value. An object is a list, since a body can repeat a key and that is for the table to refuse.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Json {
    Null,
    Bool(bool),
    Number(Int),
    Text(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

/// Why a JSON form is no value of a type. A key is the caller's own text, shown back to that caller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JsonRefusal {
    /// It is not the form this type has.
    NotOfItsType,
    /// An object has a key its record does not declare.
    UndeclaredKey(String),
    /// An object leaves out a field its record declares.
    MissingKey(Name),
    /// An object, a set or a map holds one key or value twice.
    Repeated,
    /// This type's values come only from the kernel.
    OnlyTheKernelGives,
    /// It went past a limit, a depth limit included.
    Limit(LimitReached),
}

fn id_text(id: &OpaqueId) -> Json {
    Json::Text(id.as_str().to_string())
}

fn kind_word(kind: CallerKind) -> &'static str {
    match kind {
        CallerKind::Person => "person",
        CallerKind::AgentForPerson => "agent_for_person",
        CallerKind::App => "app",
        CallerKind::Platform => "platform",
        CallerKind::Anonymous => "anonymous",
    }
}

fn principal_form(principal: &Principal) -> Json {
    let acting_for = principal.acting_for().map_or(Json::Null, id_text);
    let mut form = vec![
        ("kind".to_string(), Json::Text(kind_word(principal.kind()).to_string())),
        ("id".to_string(), id_text(principal.id())),
        ("acting_for".to_string(), acting_for),
    ];
    if let Some(kind) = principal.agent_kind() {
        form.push(("agent_kind".to_string(), Json::Text(kind.as_str().to_string())));
    }
    Json::Object(form)
}

fn blob_form(blob: &Blob) -> Json {
    let Bytes(size) = blob.size;
    Json::Object(vec![
        ("hash".to_string(), Json::Text(hex_of(&blob.hash))),
        ("size".to_string(), Json::Number(Int::from_i128(i128::from(size)))),
    ])
}

/// A value's JSON form, by the table.
pub fn to_json(value: &Value, depth: DepthLeft) -> Result<Json, LimitReached> {
    let below = depth.deeper()?;
    Ok(match value {
        Value::Bool(held) => Json::Bool(*held),
        Value::Int(number) | Value::Milliseconds(number) | Value::Time(Time(number)) => Json::Number(number.clone()),
        Value::Text(text) => Json::Text(text.as_str().to_string()),
        Value::Blob(blob) => blob_form(blob),
        Value::Record(fields) => {
            let mut made = Vec::new();
            for (name, held) in fields {
                made.push((name.as_str().to_string(), to_json(held, below.child())?));
            }
            Json::Object(made)
        }
        Value::List(items) => {
            let mut made = Vec::new();
            for item in items {
                made.push(to_json(item, below.child())?);
            }
            Json::Array(made)
        }
        Value::Set(items) => {
            let mut made = Vec::new();
            for item in items {
                made.push(to_json(item, below.child())?);
            }
            Json::Array(made)
        }
        Value::Map(entries) => {
            let mut made = Vec::new();
            for (key, held) in entries {
                let pair = vec![to_json(key, below.child())?, to_json(held, below.child())?];
                made.push(Json::Array(pair));
            }
            Json::Array(made)
        }
        Value::Sum { variant, payload } => match payload {
            None => Json::Text(variant.as_str().to_string()),
            Some(held) => Json::Object(vec![(variant.as_str().to_string(), to_json(held, below.child())?)]),
        },
        Value::Id { id, .. } | Value::ForeignId { id, .. } | Value::User(id) => id_text(id),
        Value::Principal(principal) => principal_form(principal),
    })
}

/// The `Some` of the library's optional type and what it holds, if this is that type.
fn held_by_option(ty: &Type) -> Option<(&Name, &Type)> {
    ty.left_out_value()?;
    let variants = match ty {
        Type::Sum(variants) => variants,
        Type::Bool
        | Type::Int
        | Type::Text
        | Type::Time
        | Type::Milliseconds
        | Type::Blob
        | Type::Record(_)
        | Type::List(_)
        | Type::Set(_)
        | Type::Map(..)
        | Type::Id(_)
        | Type::ForeignId(_)
        | Type::User
        | Type::Principal => return None,
    };
    let (some, held) = variants.iter().find(|(name, _)| name.as_str() == "Some")?;
    Some((some, held.as_ref()?))
}

/// The fields a value holds, if it is a record.
fn fields_of(value: &Value) -> Option<&SortedMap<Name, Value>> {
    match value {
        Value::Record(fields) => Some(fields),
        Value::Bool(_)
        | Value::Int(_)
        | Value::Text(_)
        | Value::Time(_)
        | Value::Milliseconds(_)
        | Value::Blob(_)
        | Value::List(_)
        | Value::Set(_)
        | Value::Map(_)
        | Value::Sum { .. }
        | Value::Id { .. }
        | Value::ForeignId { .. }
        | Value::User(_)
        | Value::Principal(_) => None,
    }
}

/// The entries a value holds, if it is a map.
fn entries_of(value: &Value) -> Option<&SortedMap<Value, Value>> {
    match value {
        Value::Map(entries) => Some(entries),
        Value::Bool(_)
        | Value::Int(_)
        | Value::Text(_)
        | Value::Time(_)
        | Value::Milliseconds(_)
        | Value::Blob(_)
        | Value::Record(_)
        | Value::List(_)
        | Value::Set(_)
        | Value::Sum { .. }
        | Value::Id { .. }
        | Value::ForeignId { .. }
        | Value::User(_)
        | Value::Principal(_) => None,
    }
}

/// What a key holding this value of this type writes (S-IR-06): nothing for an option's `None`, and for its `Some` what
/// it holds, of the type it holds. Any other value is itself, of its own type.
fn under_a_key<'a>(value: &'a Value, ty: &'a Type) -> Option<(&'a Value, &'a Type)> {
    let Some((_, held)) = held_by_option(ty) else {
        return Some((value, ty));
    };
    match value {
        Value::Sum { variant, payload } => match payload {
            None if variant.as_str() == "None" => None,
            Some(inner) if variant.as_str() == "Some" => Some((inner, held)),
            None | Some(_) => Some((value, ty)),
        },
        Value::Bool(_)
        | Value::Int(_)
        | Value::Text(_)
        | Value::Time(_)
        | Value::Milliseconds(_)
        | Value::Blob(_)
        | Value::Record(_)
        | Value::List(_)
        | Value::Set(_)
        | Value::Map(_)
        | Value::Id { .. }
        | Value::ForeignId { .. }
        | Value::User(_)
        | Value::Principal(_) => Some((value, ty)),
    }
}

/// A value's JSON form, given its type: the table's, with each record's optional field, at any depth, as a key holds an
/// option (S-IR-06). What is not of its type, which no checked value is, is written by the table alone.
pub fn to_json_as(value: &Value, ty: &Type, depth: DepthLeft) -> Result<Json, LimitReached> {
    let below = depth.deeper()?;
    Ok(match ty {
        Type::Record(types) => {
            let Some(fields) = fields_of(value) else {
                return to_json(value, below.child());
            };
            let mut made = Vec::new();
            for (name, held) in fields {
                let Some(field_type) = types.get(name) else {
                    return to_json(value, below.child());
                };
                if let Some((inner, inner_type)) = under_a_key(held, field_type) {
                    made.push((name.as_str().to_string(), to_json_as(inner, inner_type, below.child())?));
                }
            }
            Json::Object(made)
        }
        Type::List(item) | Type::Set(item) => {
            let items: Vec<&Value> = match value {
                Value::List(items) => items.iter().collect(),
                Value::Set(items) => items.iter().collect(),
                Value::Bool(_)
                | Value::Int(_)
                | Value::Text(_)
                | Value::Time(_)
                | Value::Milliseconds(_)
                | Value::Blob(_)
                | Value::Record(_)
                | Value::Map(_)
                | Value::Sum { .. }
                | Value::Id { .. }
                | Value::ForeignId { .. }
                | Value::User(_)
                | Value::Principal(_) => return to_json(value, below.child()),
            };
            let mut made = Vec::new();
            for one in items {
                made.push(to_json_as(one, item, below.child())?);
            }
            Json::Array(made)
        }
        Type::Map(key_type, value_type) => {
            let Some(entries) = entries_of(value) else {
                return to_json(value, below.child());
            };
            let mut made = Vec::new();
            for (key, held) in entries {
                let pair = vec![
                    to_json_as(key, key_type, below.child())?,
                    to_json_as(held, value_type, below.child())?,
                ];
                made.push(Json::Array(pair));
            }
            Json::Array(made)
        }
        Type::Sum(variants) => match value {
            Value::Sum {
                variant,
                payload: Some(held),
            } => match variants.get(variant) {
                Some(Some(payload_type)) => Json::Object(vec![(
                    variant.as_str().to_string(),
                    to_json_as(held, payload_type, below.child())?,
                )]),
                Some(None) | None => to_json(value, below.child())?,
            },
            Value::Bool(_)
            | Value::Int(_)
            | Value::Text(_)
            | Value::Time(_)
            | Value::Milliseconds(_)
            | Value::Blob(_)
            | Value::Record(_)
            | Value::List(_)
            | Value::Set(_)
            | Value::Map(_)
            | Value::Sum { .. }
            | Value::Id { .. }
            | Value::ForeignId { .. }
            | Value::User(_)
            | Value::Principal(_) => to_json(value, below.child())?,
        },
        Type::Bool
        | Type::Int
        | Type::Text
        | Type::Time
        | Type::Milliseconds
        | Type::Blob
        | Type::Id(_)
        | Type::ForeignId(_)
        | Type::User
        | Type::Principal => to_json(value, below.child())?,
    })
}

fn items_of(json: &Json) -> Result<&[Json], JsonRefusal> {
    match json {
        Json::Array(items) => Ok(items),
        Json::Null | Json::Bool(_) | Json::Number(_) | Json::Text(_) | Json::Object(_) => {
            Err(JsonRefusal::NotOfItsType)
        }
    }
}

fn number_of(json: &Json) -> Result<&Int, JsonRefusal> {
    match json {
        Json::Number(number) => Ok(number),
        Json::Null | Json::Bool(_) | Json::Text(_) | Json::Array(_) | Json::Object(_) => Err(JsonRefusal::NotOfItsType),
    }
}

fn text_of(json: &Json) -> Result<&str, JsonRefusal> {
    match json {
        Json::Text(text) => Ok(text),
        Json::Null | Json::Bool(_) | Json::Number(_) | Json::Array(_) | Json::Object(_) => {
            Err(JsonRefusal::NotOfItsType)
        }
    }
}

/// An id from a request's text, held to the one rule of an id (S-IR-05).
fn opaque_id(json: &Json) -> Result<OpaqueId, JsonRefusal> {
    OpaqueId::parse(text_of(json)?).map_err(|_| JsonRefusal::NotOfItsType)
}

fn milliseconds(number: Int) -> Result<Value, JsonRefusal> {
    if number.is_negative() {
        return Err(JsonRefusal::NotOfItsType);
    }
    Ok(Value::Milliseconds(number))
}

fn record_from(fields: &SortedMap<Name, Type>, json: &Json, depth: DepthLeft) -> Result<Value, JsonRefusal> {
    let below = depth.deeper().map_err(JsonRefusal::Limit)?;
    let Json::Object(given) = json else {
        return Err(JsonRefusal::NotOfItsType);
    };
    let mut made = BTreeMap::new();
    for (key, held) in given {
        let Some((name, field_type)) = fields.iter().find(|(name, _)| name.as_str() == key) else {
            return Err(JsonRefusal::UndeclaredKey(key.clone()));
        };
        let value = key_from_json(held, field_type, below.child())?;
        if made.insert(name.clone(), value).is_some() {
            return Err(JsonRefusal::Repeated);
        }
    }
    for (name, field_type) in fields.iter() {
        if made.contains_key(name) {
            continue;
        }
        let Some(none) = field_type.left_out_value() else {
            return Err(JsonRefusal::MissingKey(name.clone()));
        };
        made.insert(name.clone(), none);
    }
    Ok(Value::Record(SortedMap::of_within(made, &below)))
}

fn sum_from(variants: &SortedMap<Name, Option<Type>>, json: &Json, depth: DepthLeft) -> Result<Value, JsonRefusal> {
    let below = depth.deeper().map_err(JsonRefusal::Limit)?;
    let (key, payload) = match json {
        Json::Text(text) => (text, None),
        Json::Object(given) => match given.as_slice() {
            [(key, payload)] => (key, Some(payload)),
            _ => return Err(JsonRefusal::NotOfItsType),
        },
        Json::Null | Json::Bool(_) | Json::Number(_) | Json::Array(_) => return Err(JsonRefusal::NotOfItsType),
    };
    let Some((variant, payload_type)) = variants.iter().find(|(name, _)| name.as_str() == key) else {
        return Err(JsonRefusal::NotOfItsType);
    };
    let held = match (payload_type, payload) {
        (None, None) => None,
        (Some(payload_type), Some(payload)) => {
            Some(alloc::boxed::Box::new(from_json(payload, payload_type, below.child())?))
        }
        (None, Some(_)) | (Some(_), None) => return Err(JsonRefusal::NotOfItsType),
    };
    Ok(Value::Sum {
        variant: variant.clone(),
        payload: held,
    })
}

fn map_from(key_type: &Type, value_type: &Type, json: &Json, depth: DepthLeft) -> Result<Value, JsonRefusal> {
    let below = depth.deeper().map_err(JsonRefusal::Limit)?;
    let mut made = BTreeMap::new();
    for pair in items_of(json)? {
        let [key, held] = items_of(pair)? else {
            return Err(JsonRefusal::NotOfItsType);
        };
        let key = from_json(key, key_type, below.child())?;
        let held = from_json(held, value_type, below.child())?;
        if made.insert(key, held).is_some() {
            return Err(JsonRefusal::Repeated);
        }
    }
    Ok(Value::Map(SortedMap::of_within(made, &below)))
}

/// The value of this type a JSON form is, by the table, or why it is none.
pub fn from_json(json: &Json, expected: &Type, depth: DepthLeft) -> Result<Value, JsonRefusal> {
    let below = depth.deeper().map_err(JsonRefusal::Limit)?;
    Ok(match expected {
        Type::Bool => match json {
            Json::Bool(held) => Value::Bool(*held),
            Json::Null | Json::Number(_) | Json::Text(_) | Json::Array(_) | Json::Object(_) => {
                return Err(JsonRefusal::NotOfItsType);
            }
        },
        Type::Int => Value::Int(number_of(json)?.clone()),
        Type::Text => Value::Text(text_of(json)?.into()),
        Type::Time => Value::Time(Time(number_of(json)?.clone())),
        Type::Milliseconds => milliseconds(number_of(json)?.clone())?,
        Type::Blob | Type::Principal => return Err(JsonRefusal::OnlyTheKernelGives),
        Type::Record(fields) => record_from(fields, json, below.child())?,
        Type::List(item) => {
            let mut made = Vec::new();
            for held in items_of(json)? {
                made.push(from_json(held, item, below.child())?);
            }
            Value::List(made)
        }
        Type::Set(item) => {
            let mut made = BTreeSet::new();
            for held in items_of(json)? {
                if !made.insert(from_json(held, item, below.child())?) {
                    return Err(JsonRefusal::Repeated);
                }
            }
            Value::Set(SortedSet::of_within(made, &below))
        }
        Type::Map(key, value) => map_from(key, value, json, below.child())?,
        Type::Sum(variants) => sum_from(variants, json, below.child())?,
        Type::Id(record) => Value::Id {
            record: record.clone(),
            id: opaque_id(json)?,
        },
        Type::ForeignId(alias) => Value::ForeignId {
            alias: alias.clone(),
            id: opaque_id(json)?,
        },
        Type::User => Value::User(opaque_id(json)?),
    })
}

/// The value a key's JSON form is, given the key's type (S-IR-06): of an option, what it holds, as `Some`, and of any
/// other type, its form by the table. A key left out is for its reader to say, `None` of an option.
pub fn key_from_json(json: &Json, expected: &Type, depth: DepthLeft) -> Result<Value, JsonRefusal> {
    let below = depth.deeper().map_err(JsonRefusal::Limit)?;
    let Some((some, held)) = held_by_option(expected) else {
        return from_json(json, expected, below.child());
    };
    Ok(Value::Sum {
        variant: some.clone(),
        payload: Some(alloc::boxed::Box::new(from_json(json, held, below.child())?)),
    })
}

/// What a request's value is once its key's type reads it (S-READ-03), for a route that holds no table and hands on
/// each JSON form as it came: a text as a status, an id or a person, and of an optional key what it holds, as `Some`, by
/// [`key_from_json`] (S-IR-06). A value already of its type, as one the kernel holds, stays as it is. A value that is no
/// form of this type comes back as it was, for the action's schema to refuse, naming the key, as it does any other.
pub fn as_its_type(value: Value, expected: &Type) -> Value {
    if value.conforms_to(expected, DepthLeft::of(RECURSION)) == Ok(true) {
        return value;
    }
    let Ok(form) = to_json(&value, DepthLeft::of(RECURSION)) else {
        return value;
    };
    key_from_json(&form, expected, DepthLeft::of(RECURSION)).unwrap_or(value)
}

/// The field of its action's record that this key sets and that keeps a text form, if it names one of that type.
pub fn field_keeping_text<'a>(app: &'a App, action: &Action, key: &InputKey) -> Option<&'a Field> {
    app.record(&action.record)?
        .fields
        .iter()
        .find(|field| field.name == key.name && field.ty == key.ty)
        .filter(|field| app.keeps_text_form(&action.record, &field.name))
}

/// What a request's value of this key is once its action reads it (S-IR-06): [`as_its_type`], or if it sets a field that
/// keeps a text form, by that field's rule, so a form a read gives can be sent back as it is.
pub fn key_as_its_type(app: &App, action: &Action, key: &InputKey, value: Value) -> Value {
    let Some(field) = field_keeping_text(app, action, key) else {
        return as_its_type(value, &key.ty);
    };
    let read = to_json(&value, DepthLeft::of(RECURSION))
        .ok()
        .and_then(|form| field_from_json(app, &action.record, field, &form).ok());
    read.unwrap_or(value)
}

/// A record's fields as an answer writes them (S-IR-06, S-READ-03): each by [`field_to_json`], so an optional field is
/// what it holds or no key at all, and a read gives each field the form a move takes. A field the IR serving it does not
/// declare, or any field when no IR is held, is written by the table alone. The record spends one level of the limit,
/// as its value would.
pub fn fields_to_json(app: Option<&App>, record: &Name, fields: &BTreeMap<Name, Value>) -> Result<Json, LimitReached> {
    let declared = app.and_then(|app| Some((app, app.record(record)?)));
    let mut made = Vec::new();
    for (name, value) in fields {
        let field = declared.and_then(|(app, held)| Some((app, held.fields.iter().find(|field| &field.name == name)?)));
        let form = match field {
            Some((app, field)) => field_to_json(app, record, field, value)?,
            None => Some(to_json(value, DepthLeft::of(RECURSION))?),
        };
        if let Some(form) = form {
            made.push((name.as_str().to_string(), form));
        }
    }
    Ok(Json::Object(made))
}

/// A field's JSON form where a key holds it: the table's, an optional field as what it holds and its `None` as no key
/// (`None` here), or for a field that keeps a text form, its number's digits.
pub fn field_to_json(app: &App, record: &Name, field: &Field, value: &Value) -> Result<Option<Json>, LimitReached> {
    let Some((value, ty)) = under_a_key(value, &field.ty) else {
        return Ok(None);
    };
    if app.keeps_text_form(record, &field.name) {
        match value {
            Value::Int(number) | Value::Milliseconds(number) | Value::Time(Time(number)) => {
                return Ok(Some(Json::Text(number.to_decimal())));
            }
            Value::Bool(_)
            | Value::Text(_)
            | Value::Blob(_)
            | Value::Record(_)
            | Value::List(_)
            | Value::Set(_)
            | Value::Map(_)
            | Value::Sum { .. }
            | Value::Id { .. }
            | Value::ForeignId { .. }
            | Value::User(_)
            | Value::Principal(_) => {}
        }
    }
    to_json_as(value, ty, DepthLeft::of(RECURSION)).map(Some)
}

/// The value of a field a JSON form is, by [`field_to_json`]'s rule, or why it is none.
pub fn field_from_json(app: &App, record: &Name, field: &Field, json: &Json) -> Result<Value, JsonRefusal> {
    if !app.keeps_text_form(record, &field.name) {
        return key_from_json(json, &field.ty, DepthLeft::of(RECURSION));
    }
    let number = Int::from_decimal(text_of(json)?).map_err(|why| match why {
        InputError::Limit(reached) => JsonRefusal::Limit(reached),
        InputError::Malformed { .. } => JsonRefusal::NotOfItsType,
    })?;
    match &field.ty {
        Type::Int => Ok(Value::Int(number)),
        Type::Time => Ok(Value::Time(Time(number))),
        Type::Milliseconds => milliseconds(number),
        Type::Bool
        | Type::Text
        | Type::Blob
        | Type::Record(_)
        | Type::List(_)
        | Type::Set(_)
        | Type::Map(..)
        | Type::Sum(_)
        | Type::Id(_)
        | Type::ForeignId(_)
        | Type::User
        | Type::Principal => Err(JsonRefusal::NotOfItsType),
    }
}

/// The JSON a text holds, whole, or why it holds none (S-TENANT-06). It takes one strict form and fails closed: its
/// depth is spent as it goes, whatever its caller has already bounded of its length, a byte out of place refuses it
/// all, and a key may repeat, which is for the table to refuse. A number with a fraction or an exponent is no
/// value of any type the table holds, so it reads as what no type takes, and refuses only what asks for it.
pub fn json_from_text(text: &[u8], depth: DepthLeft) -> Result<Json, JsonRefusal> {
    let text = core::str::from_utf8(text).map_err(|_| JsonRefusal::NotOfItsType)?;
    let mut reader = TextReader { text, at: 0 };
    let json = reader.next_json(depth)?;
    reader.spaces();
    if reader.at == text.len() {
        Ok(json)
    } else {
        Err(JsonRefusal::NotOfItsType)
    }
}

/// How much each of a `\u` escape's digits counts for.
const ESCAPE_DIGITS: [u16; 4] = [0x1000, 0x100, 0x10, 0x1];

/// A text being read, front to back.
struct TextReader<'a> {
    text: &'a str,
    at: usize,
}

impl TextReader<'_> {
    fn next_byte(&self) -> Option<u8> {
        self.text.as_bytes().get(self.at).copied()
    }

    fn advance(&mut self) {
        self.at = self.at.saturating_add(1);
    }

    fn spaces(&mut self) {
        while matches!(self.next_byte(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.advance();
        }
    }

    /// Goes past this word, if it comes next.
    fn past_word(&mut self, word: &str, value: Json) -> Result<Json, JsonRefusal> {
        let rest = self.text.get(self.at..).unwrap_or_default();
        if !rest.starts_with(word) {
            return Err(JsonRefusal::NotOfItsType);
        }
        self.at = self.at.saturating_add(word.len());
        Ok(value)
    }

    fn past(&mut self, byte: u8) -> Result<(), JsonRefusal> {
        if self.next_byte() != Some(byte) {
            return Err(JsonRefusal::NotOfItsType);
        }
        self.advance();
        Ok(())
    }

    fn next_json(&mut self, depth: DepthLeft) -> Result<Json, JsonRefusal> {
        let below = depth.deeper().map_err(JsonRefusal::Limit)?;
        self.spaces();
        match self.next_byte() {
            Some(b'n') => self.past_word("null", Json::Null),
            Some(b't') => self.past_word("true", Json::Bool(true)),
            Some(b'f') => self.past_word("false", Json::Bool(false)),
            Some(b'"') => Ok(Json::Text(self.string()?)),
            Some(b'[') => {
                self.advance();
                let mut items = Vec::new();
                self.spaces();
                if self.next_byte() == Some(b']') {
                    self.advance();
                    return Ok(Json::Array(items));
                }
                loop {
                    items.push(self.next_json(below.child())?);
                    self.spaces();
                    if self.next_byte() == Some(b']') {
                        self.advance();
                        return Ok(Json::Array(items));
                    }
                    self.past(b',')?;
                }
            }
            Some(b'{') => {
                self.advance();
                let mut pairs = Vec::new();
                self.spaces();
                if self.next_byte() == Some(b'}') {
                    self.advance();
                    return Ok(Json::Object(pairs));
                }
                loop {
                    self.spaces();
                    let key = self.string()?;
                    self.spaces();
                    self.past(b':')?;
                    pairs.push((key, self.next_json(below.child())?));
                    self.spaces();
                    if self.next_byte() == Some(b'}') {
                        self.advance();
                        return Ok(Json::Object(pairs));
                    }
                    self.past(b',')?;
                }
            }
            Some(_) | None => self.written_number(),
        }
    }

    fn digits(&mut self) -> usize {
        let from = self.at;
        while self.next_byte().is_some_and(|byte| byte.is_ascii_digit()) {
            self.advance();
        }
        self.at.saturating_sub(from)
    }

    fn written_number(&mut self) -> Result<Json, JsonRefusal> {
        let from = self.at;
        if self.next_byte() == Some(b'-') {
            self.advance();
        }
        if self.digits() == 0 {
            return Err(JsonRefusal::NotOfItsType);
        }
        let whole = self.text.get(from..self.at).unwrap_or_default();
        let number = Int::from_decimal(whole).map_err(|_| JsonRefusal::NotOfItsType)?;
        let mut held = Json::Number(number);
        if self.next_byte() == Some(b'.') {
            self.advance();
            if self.digits() == 0 {
                return Err(JsonRefusal::NotOfItsType);
            }
            held = Json::Null;
        }
        if matches!(self.next_byte(), Some(b'e' | b'E')) {
            self.advance();
            if matches!(self.next_byte(), Some(b'+' | b'-')) {
                self.advance();
            }
            if self.digits() == 0 {
                return Err(JsonRefusal::NotOfItsType);
            }
            held = Json::Null;
        }
        Ok(held)
    }

    /// The four digits of a `\u` escape.
    fn escape_unit(&mut self) -> Result<u16, JsonRefusal> {
        let mut unit = 0_u16;
        for worth in ESCAPE_DIGITS {
            let digit = self
                .next_byte()
                .and_then(|byte| char::from(byte).to_digit(0x10))
                .and_then(|digit| u16::try_from(digit).ok())
                .ok_or(JsonRefusal::NotOfItsType)?;
            self.advance();
            unit = unit.saturating_add(digit.saturating_mul(worth));
        }
        Ok(unit)
    }

    /// A `\u` escape past its mark, with its other half if it is one half of a character.
    fn escaped_char(&mut self) -> Result<char, JsonRefusal> {
        let first = self.escape_unit()?;
        if let Some(whole) = char::from_u32(u32::from(first)) {
            return Ok(whole);
        }
        self.past(b'\\')?;
        self.past(b'u')?;
        let second = self.escape_unit()?;
        match char::decode_utf16([first, second]).next() {
            Some(Ok(whole)) => Ok(whole),
            Some(Err(_)) | None => Err(JsonRefusal::NotOfItsType),
        }
    }

    fn string(&mut self) -> Result<String, JsonRefusal> {
        self.past(b'"')?;
        let mut made = String::new();
        loop {
            let rest = self.text.get(self.at..).unwrap_or_default();
            let found = rest
                .char_indices()
                .find(|(_, one)| matches!(one, '"' | '\\') || one.is_control());
            let Some((plain, stop)) = found else {
                return Err(JsonRefusal::NotOfItsType);
            };
            made.push_str(rest.get(..plain).unwrap_or_default());
            self.at = self.at.saturating_add(plain);
            match stop {
                '"' => {
                    self.advance();
                    return Ok(made);
                }
                '\\' => {
                    self.advance();
                    let escape = self.next_byte().ok_or(JsonRefusal::NotOfItsType)?;
                    self.advance();
                    made.push(match escape {
                        b'"' => '"',
                        b'\\' => '\\',
                        b'/' => '/',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        b'u' => self.escaped_char()?,
                        _ => return Err(JsonRefusal::NotOfItsType),
                    });
                }
                _ => return Err(JsonRefusal::NotOfItsType),
            }
        }
    }
}
