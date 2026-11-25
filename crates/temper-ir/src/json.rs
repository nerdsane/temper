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
//! | `Bytes` | a string, the bytes in base64 with padding (RFC 4648 section 4) |
//! | `Record` | an object with exactly its fields, an optional one as a key holds an option |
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
//! `InputSchema::check_request` says, and an object's keys are its own to close. A blob's hash and size
//! and a principal are what only the kernel gives (S-IR-06), so they leave and never enter.
//!
//! An optional value has one form both ways (S-IR-06, decision 191 (q)). Where a key holds it, an input key or a
//! record's field at any depth, its `Some` is what it holds and its `None` the key left out, so `{"Some": v}` and
//! `"None"` there are only what the held type reads them as. Where no key holds it (an item, a map's key or value, a
//! payload, an option's own value) nothing can be left out, so it keeps the sum's form.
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
        CallerKind::Hook => "hook",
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

/// The letters base64 writes six bits each as (RFC 4648 section 4).
const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// These bytes in base64, padded to whole groups of four letters.
pub fn base64_of(bytes: &[u8]) -> String {
    let letter = |bits: u32| {
        let at = usize::try_from(bits & 63).unwrap_or(0);
        char::from(BASE64.get(at).copied().unwrap_or(b'A'))
    };
    let mut text = String::new();
    for group in bytes.chunks(3) {
        let held = group
            .iter()
            .fold(0_u32, |held, byte| held.rotate_left(8) | u32::from(*byte));
        let held = held
            .checked_shl(8_u32.saturating_mul(3_u32.saturating_sub(u32::try_from(group.len()).unwrap_or(3))))
            .unwrap_or(0);
        for at in 0..4_u32 {
            if usize::try_from(at).unwrap_or(4) <= group.len() {
                text.push(letter(
                    held.checked_shr(18_u32.saturating_sub(at.saturating_mul(6)))
                        .unwrap_or(0),
                ));
            } else {
                text.push('=');
            }
        }
    }
    text
}

/// The bytes this base64 holds, if it is base64 padded to whole groups of four letters with each group's unused bits
/// zero, so bytes have one form.
pub fn bytes_of_base64(text: &str) -> Option<Vec<u8>> {
    let letters = text.as_bytes();
    if letters.len().checked_rem(4) != Some(0) {
        return None;
    }
    let mut groups = letters.chunks(4).peekable();
    let mut bytes = Vec::new();
    while let Some(group) = groups.next() {
        let padding = group.iter().rev().take_while(|letter| **letter == b'=').count();
        if padding > 2 || (padding > 0 && groups.peek().is_some()) {
            return None;
        }
        let mut held = 0_u32;
        for letter in group {
            let bits = if *letter == b'=' {
                0
            } else {
                u32::try_from(BASE64.iter().position(|one| one == letter)?).ok()?
            };
            held = held.checked_shl(6)? | bits;
        }
        let kept = 3_usize.saturating_sub(padding);
        let unused_bits = 8_u32.saturating_mul(u32::try_from(padding).ok()?);
        let unused = held & 1_u32.checked_shl(unused_bits)?.saturating_sub(1);
        if unused != 0 {
            return None;
        }
        for at in 0..kept {
            let shift = 16_u32.saturating_sub(8_u32.saturating_mul(u32::try_from(at).ok()?));
            bytes.push(u8::try_from(held.checked_shr(shift)? & 0xff).ok()?);
        }
    }
    Some(bytes)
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
        Value::Bytes(bytes) => Json::Text(base64_of(bytes)),
        Value::Record(fields) => {
            let mut made = Vec::new();
            for (name, held) in fields {
                if let Some(held) = under_a_key(held) {
                    made.push((name.as_str().to_string(), to_json(held, below.child())?));
                }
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

/// What a key holds of this value (S-IR-06): none of an option's `None`, a `Some`'s payload (`NO_APP_DECLARES`).
fn under_a_key(value: &Value) -> Option<&Value> {
    if let Value::Sum { variant, payload } = value {
        if variant.as_str() == "None" && payload.is_none() {
            return None;
        }
        if let (true, Some(held)) = (variant.as_str() == "Some", payload) {
            return Some(held);
        }
    }
    Some(value)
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
    for (name, ty) in fields.iter() {
        if !made.contains_key(name) {
            let none = ty.left_out_value().ok_or(JsonRefusal::MissingKey(name.clone()))?;
            made.insert(name.clone(), none);
        }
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
        Type::Bytes => Value::Bytes(bytes_of_base64(text_of(json)?).ok_or(JsonRefusal::NotOfItsType)?),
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

/// What the library's optional type holds, if this is that type.
pub fn held_by_option(ty: &Type) -> Option<&Type> {
    ty.left_out_value()?;
    let mut held = None;
    if let Type::Sum(variants) = ty {
        held = variants.get(&Name::of_the_library("Some")).and_then(Option::as_ref);
    }
    held
}

/// A key's JSON form read by its type (S-IR-06): of the library's option, what it holds, as the table's `{"Some": it}`.
pub fn key_from_json(json: &Json, expected: &Type, depth: DepthLeft) -> Result<Value, JsonRefusal> {
    let depth = depth.deeper().map_err(JsonRefusal::Limit)?.child();
    match held_by_option(expected) {
        Some(_) => from_json(&Json::Object(vec![("Some".into(), json.clone())]), expected, depth),
        None => from_json(json, expected, depth),
    }
}

/// What a request's value is once its key's type reads it (S-READ-03), for a route that holds no table and hands on
/// each JSON form as it came: by [`key_from_json`], and a value already of its type, as one the kernel holds, as it is.
/// A value that is no form of this type comes back as it was, for the action's schema to refuse, naming the key.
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

/// A record's fields as an answer writes them (S-IR-06): by [`field_to_json`], an option as what it holds or no key.
pub fn fields_to_json(app: Option<&App>, record: &Name, fields: &BTreeMap<Name, Value>) -> Result<Json, LimitReached> {
    let declared = app.and_then(|app| Some((app, app.record(record)?)));
    let mut made = Vec::new();
    for (name, value) in fields {
        let field = declared.and_then(|(app, held)| Some((app, held.fields.iter().find(|field| &field.name == name)?)));
        let form = match (field, under_a_key(value)) {
            (Some((app, field)), _) => field_to_json(app, record, field, value)?,
            (None, Some(held)) => Some(to_json(held, DepthLeft::of(RECURSION))?),
            (None, None) => None,
        };
        made.extend(form.map(|form| (name.as_str().to_string(), form)));
    }
    Ok(Json::Object(made))
}

/// A field's JSON form where a key holds it, or `None` for an option's `None`: the table's, or for a field that keeps
/// a text form, its number's digits.
pub fn field_to_json(app: &App, record: &Name, field: &Field, value: &Value) -> Result<Option<Json>, LimitReached> {
    let Some(value) = under_a_key(value) else {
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
            | Value::Bytes(_)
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
    to_json(value, DepthLeft::of(RECURSION)).map(Some)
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
        | Type::Bytes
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
