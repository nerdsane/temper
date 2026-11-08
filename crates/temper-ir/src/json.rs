//! One stated table: each value type's JSON form, both ways (S-IR-06, S-READ-03).
//!
//! | Type           | JSON form                                                                        |
//! |----------------|----------------------------------------------------------------------------------|
//! | `Bool`         | `true` or `false`                                                                |
//! | `Int`          | a number of any size                                                             |
//! | `Text`         | a string                                                                         |
//! | `Time`         | a number, milliseconds since the Unix epoch                                      |
//! | `Milliseconds` | a number, never below zero                                                       |
//! | `Blob`         | `{"hash": "<lower-case hex>", "size": <number>}`, out only                       |
//! | `Record`       | an object with exactly its fields                                                |
//! | `List`         | an array, in order                                                               |
//! | `Set`          | an array in the values' order, with no value twice                               |
//! | `Map`          | an array of `[key, value]` pairs in the keys' order, with no key twice           |
//! | `Sum`          | a payload-free variant's name as a string; else `{"<variant>": <payload>}`       |
//! | `Id`           | a string, the opaque id, which its type says the record type of                  |
//! | `ForeignId`    | a string, the opaque id, which its type says the alias of                        |
//! | `User`         | a string, the opaque id                                                          |
//! | `Principal`    | `{"kind": "<kind>", "id": "<id>", "acting_for": "<id>" or null}`, out only       |
//!
//! So a value comes back from its form as the same value, given its type, and nothing else reads as it.
//! No type's form is `null` on the way in: a left-out optional input key means `None` (S-IR-06), which
//! `InputSchema::check_request` says, and an object's keys are its own to close. A blob's hash and size
//! and a principal are what only the kernel gives (S-IR-06), so they leave and never enter.
//!
//! A field that must keep a text form declares it (`Field::keeps_text_form`), and then its number is a
//! string of decimal digits, both ways. This holds no parser or writer of JSON's own text, which is the
//! API's, and that takes the numbers' digits through `Int::to_decimal` and `Int::from_decimal`.

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use crate::errors::{InputError, LimitReached};
use crate::kinds::principal::{CallerKind, Principal};
use crate::kinds::record::Field;
use crate::limits::{Bytes, DepthLeft, RECURSION};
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
    Json::Object(vec![
        ("kind".to_string(), Json::Text(kind_word(principal.kind()).to_string())),
        ("id".to_string(), id_text(principal.id())),
        ("acting_for".to_string(), acting_for),
    ])
}

fn blob_form(blob: &Blob) -> Json {
    const HEX_DIGITS: &[u8] = b"0123456789abcdef";
    let mut hash = String::new();
    for byte in &blob.hash {
        hash.extend(HEX_DIGITS.get(usize::from(byte >> 4)).copied().map(char::from));
        hash.extend(HEX_DIGITS.get(usize::from(byte & 0x0f)).copied().map(char::from));
    }
    let Bytes(size) = blob.size;
    Json::Object(vec![
        ("hash".to_string(), Json::Text(hash)),
        ("size".to_string(), Json::Number(Int::from_i128(i128::from(size)))),
    ])
}

/// A value's JSON form, by the table.
pub fn to_json(value: &Value, depth: DepthLeft) -> Result<Json, LimitReached> {
    let below = depth.deeper()?;
    Ok(match value {
        Value::Bool(held) => Json::Bool(*held),
        Value::Int(number) | Value::Milliseconds(number) | Value::Time(Time(number)) => Json::Number(number.clone()),
        Value::Text(text) => Json::Text(text.clone()),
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

fn opaque_id(json: &Json) -> Result<OpaqueId, JsonRefusal> {
    Ok(OpaqueId::new(text_of(json)?.to_string()))
}

fn milliseconds(number: Int) -> Result<Value, JsonRefusal> {
    if number.is_negative() {
        return Err(JsonRefusal::NotOfItsType);
    }
    Ok(Value::Milliseconds(number))
}

fn record_from(fields: &BTreeMap<Name, Type>, json: &Json, depth: DepthLeft) -> Result<Value, JsonRefusal> {
    let below = depth.deeper().map_err(JsonRefusal::Limit)?;
    let Json::Object(given) = json else {
        return Err(JsonRefusal::NotOfItsType);
    };
    let mut made = BTreeMap::new();
    for (key, held) in given {
        let Some((name, field_type)) = fields.iter().find(|(name, _)| name.as_str() == key) else {
            return Err(JsonRefusal::UndeclaredKey(key.clone()));
        };
        let value = from_json(held, field_type, below.child())?;
        if made.insert(name.clone(), value).is_some() {
            return Err(JsonRefusal::Repeated);
        }
    }
    if let Some(name) = fields.keys().find(|name| !made.contains_key(*name)) {
        return Err(JsonRefusal::MissingKey(name.clone()));
    }
    Ok(Value::Record(made))
}

fn sum_from(variants: &BTreeMap<Name, Option<Type>>, json: &Json, depth: DepthLeft) -> Result<Value, JsonRefusal> {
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
    Ok(Value::Map(made))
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
        Type::Text => Value::Text(text_of(json)?.to_string()),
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
            Value::Set(made)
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

/// A field's JSON form: the table's, or for a field that keeps a text form, its number's digits.
pub fn field_to_json(field: &Field, value: &Value) -> Result<Json, LimitReached> {
    if field.keeps_text_form {
        match value {
            Value::Int(number) | Value::Milliseconds(number) | Value::Time(Time(number)) => {
                return Ok(Json::Text(number.to_decimal()));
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
    to_json(value, DepthLeft::of(RECURSION))
}

/// The value of a field a JSON form is, by [`field_to_json`]'s rule, or why it is none.
pub fn field_from_json(field: &Field, json: &Json) -> Result<Value, JsonRefusal> {
    if !field.keeps_text_form {
        return from_json(json, &field.ty, DepthLeft::of(RECURSION));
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
