//! The contract's typed values as a component's, both ways, so a module reads and answers only through its typed
//! interface and the kernel has no pointer protocol of its own into its memory (S-MODULE-05).
//!
//! Each IR type is one interface type: an integer or a time is `s64`, a count of milliseconds `u64`, a set a sorted
//! `list`, a map a sorted `list` of `tuple`s, a sum a `variant`, an id or a user a `string`. A field's or a variant's
//! label is its name in kebab case. A blob and a principal go in as records, and no answer can make either, as only the
//! kernel does. S-MODULE-02's generated interface is the same table, so a mismatch is refused at admission, and it
//! declares a record's fields in the order the IR's record holds them, since the engine lowers them by position.

use std::collections::{BTreeMap, BTreeSet};

use temper_ir::errors::LimitReached;
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::limits::{DepthLeft, RECURSION};
use temper_ir::values::{Int, Name, OpaqueId, Time, Type, Value};
use wasmtime::component::Val;

/// Why a value did not cross.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DidNotCross {
    /// A number too large for its interface type, or an answer not of the contract's type.
    NotItsType,
    /// It is deeper than any value may be (C-03).
    TooDeep(LimitReached),
    /// There was no memory to carry it in.
    NoRoom,
}

impl From<LimitReached> for DidNotCross {
    fn from(reached: LimitReached) -> Self {
        Self::TooDeep(reached)
    }
}

/// A declared name as a label of the interface: `max_items` and `maxItems` are both `max-items`.
pub fn label_of(name: &Name) -> String {
    let mut label = String::new();
    let mut after_lower = false;
    for letter in name.as_str().chars() {
        if letter == '_' {
            label.push('-');
        } else {
            if after_lower && letter.is_ascii_uppercase() {
                label.push('-');
            }
            label.push(letter.to_ascii_lowercase());
        }
        after_lower = letter.is_ascii_lowercase() || letter.is_ascii_digit();
    }
    label
}

/// The IR's integer as `s64`, if it fits.
fn int_to_i64(int: &Int) -> Option<i64> {
    int.to_decimal().parse().ok()
}

fn signed(int: &Int) -> Result<Val, DidNotCross> {
    int_to_i64(int).map(Val::S64).ok_or(DidNotCross::NotItsType)
}

fn optional_text(text: Option<&str>) -> Val {
    Val::Option(text.map(|held| Box::new(Val::String(held.to_owned()))))
}

/// A word for each caller kind, which is all a module hears of one.
const fn word_of(kind: CallerKind) -> &'static str {
    match kind {
        CallerKind::Person => "person",
        CallerKind::AgentForPerson => "agent-for-person",
        CallerKind::App => "app",
        CallerKind::Platform => "platform",
        CallerKind::Anonymous => "anonymous",
        CallerKind::Hook => "hook",
    }
}

fn principal_to_val(principal: &Principal) -> Val {
    Val::Record(vec![
        (
            "acting-for".to_owned(),
            optional_text(principal.acting_for().map(OpaqueId::as_str)),
        ),
        (
            "agent-kind".to_owned(),
            optional_text(principal.agent_kind().map(Name::as_str)),
        ),
        ("id".to_owned(), Val::String(principal.id().as_str().to_owned())),
        ("kind".to_owned(), Val::String(word_of(principal.kind()).to_owned())),
    ])
}

/// A list with room for this many, or why it can't have it, so what an app gave can't end the process (C-03).
fn room_for<T>(count: usize) -> Result<Vec<T>, DidNotCross> {
    let mut room = Vec::new();
    room.try_reserve_exact(count).map_err(|_| DidNotCross::NoRoom)?;
    Ok(room)
}

/// A value as the component's interface carries it.
pub fn to_val(value: &Value, depth: DepthLeft) -> Result<Val, DidNotCross> {
    let below = depth.deeper()?;
    Ok(match value {
        Value::Bool(held) => Val::Bool(*held),
        Value::Int(int) => signed(int)?,
        Value::Time(Time(int)) => signed(int)?,
        Value::Milliseconds(int) => {
            let count = int_to_i64(int).and_then(|held| u64::try_from(held).ok());
            Val::U64(count.ok_or(DidNotCross::NotItsType)?)
        }
        Value::Text(text) => Val::String(text.as_str().to_owned()),
        Value::Bytes(bytes) => {
            let mut crossing = room_for(bytes.len())?;
            crossing.extend(bytes.iter().copied().map(Val::U8));
            Val::List(crossing)
        }
        Value::Blob(blob) => Val::Record(vec![
            (
                "hash".to_owned(),
                Val::List(blob.hash.iter().copied().map(Val::U8).collect()),
            ),
            ("size".to_owned(), Val::U64(blob.size.0)),
        ]),
        Value::Record(fields) => {
            let mut crossing = room_for(fields.len())?;
            for (name, held) in fields {
                crossing.push((label_of(name), to_val(held, below.child())?));
            }
            Val::Record(crossing)
        }
        Value::List(items) => {
            let mut crossing = room_for(items.len())?;
            for held in items {
                crossing.push(to_val(held, below.child())?);
            }
            Val::List(crossing)
        }
        Value::Set(items) => {
            let mut crossing = room_for(items.len())?;
            for held in items {
                crossing.push(to_val(held, below.child())?);
            }
            Val::List(crossing)
        }
        Value::Map(entries) => {
            let mut crossing = room_for(entries.len())?;
            for (key, held) in entries {
                crossing.push(Val::Tuple(vec![
                    to_val(key, below.child())?,
                    to_val(held, below.child())?,
                ]));
            }
            Val::List(crossing)
        }
        Value::Sum { variant, payload } => {
            let crossing = match payload {
                Some(held) => Some(Box::new(to_val(held, below.child())?)),
                None => None,
            };
            Val::Variant(label_of(variant), crossing)
        }
        Value::Id { id, .. } | Value::ForeignId { id, .. } | Value::User(id) => Val::String(id.as_str().to_owned()),
        Value::Principal(principal) => principal_to_val(principal),
    })
}

fn int_of(val: &Val) -> Result<Int, DidNotCross> {
    let Val::S64(held) = val else {
        return Err(DidNotCross::NotItsType);
    };
    Ok(Int::from_i128(i128::from(*held)))
}

fn text_of(val: &Val) -> Result<&str, DidNotCross> {
    let Val::String(text) = val else {
        return Err(DidNotCross::NotItsType);
    };
    Ok(text)
}

/// An id a module gives back is text from outside, held to the one rule of an id (S-IR-05).
fn id_of(val: &Val) -> Result<OpaqueId, DidNotCross> {
    OpaqueId::parse(text_of(val)?).map_err(|_| DidNotCross::NotItsType)
}

fn items_of(val: &Val) -> Result<&[Val], DidNotCross> {
    let Val::List(items) = val else {
        return Err(DidNotCross::NotItsType);
    };
    Ok(items)
}

/// What a module answered, as a value of the type its contract declares, or why it is none.
pub fn from_val(val: &Val, expected: &Type, depth: DepthLeft) -> Result<Value, DidNotCross> {
    let below = depth.deeper()?;
    Ok(match expected {
        Type::Bool => {
            let Val::Bool(held) = val else {
                return Err(DidNotCross::NotItsType);
            };
            Value::Bool(*held)
        }
        Type::Int => Value::Int(int_of(val)?),
        Type::Time => Value::Time(Time(int_of(val)?)),
        Type::Milliseconds => {
            let Val::U64(held) = val else {
                return Err(DidNotCross::NotItsType);
            };
            Value::Milliseconds(Int::from_i128(i128::from(*held)))
        }
        Type::Text => Value::Text(text_of(val)?.into()),
        Type::Blob | Type::Principal => return Err(DidNotCross::NotItsType),
        Type::Bytes => {
            let Val::List(crossing) = val else {
                return Err(DidNotCross::NotItsType);
            };
            let mut bytes = room_for(crossing.len())?;
            for held in crossing {
                let Val::U8(byte) = held else {
                    return Err(DidNotCross::NotItsType);
                };
                bytes.push(*byte);
            }
            Value::Bytes(bytes)
        }
        Type::Record(fields) => {
            let Val::Record(crossing) = val else {
                return Err(DidNotCross::NotItsType);
            };
            if crossing.len() != fields.len() {
                return Err(DidNotCross::NotItsType);
            }
            let mut made = BTreeMap::new();
            for (name, field_type) in fields {
                let label = label_of(name);
                let held = crossing
                    .iter()
                    .find(|(named, _)| *named == label)
                    .ok_or(DidNotCross::NotItsType)?;
                made.insert(name.clone(), from_val(&held.1, field_type, below.child())?);
            }
            Value::Record(made.into())
        }
        Type::List(item) => {
            let mut made = Vec::new();
            for held in items_of(val)? {
                made.push(from_val(held, item, below.child())?);
            }
            Value::List(made)
        }
        Type::Set(item) => {
            let mut made = BTreeSet::new();
            for held in items_of(val)? {
                if !made.insert(from_val(held, item, below.child())?) {
                    return Err(DidNotCross::NotItsType);
                }
            }
            Value::Set(made.into())
        }
        Type::Map(key, held_type) => {
            let mut made = BTreeMap::new();
            for entry in items_of(val)? {
                let Val::Tuple(pair) = entry else {
                    return Err(DidNotCross::NotItsType);
                };
                let [key_val, held] = pair.as_slice() else {
                    return Err(DidNotCross::NotItsType);
                };
                let inserted = made.insert(
                    from_val(key_val, key, below.child())?,
                    from_val(held, held_type, below.child())?,
                );
                if inserted.is_some() {
                    return Err(DidNotCross::NotItsType);
                }
            }
            Value::Map(made.into())
        }
        Type::Sum(variants) => {
            let Val::Variant(label, crossing) = val else {
                return Err(DidNotCross::NotItsType);
            };
            let (variant, payload_type) = variants
                .iter()
                .find(|(name, _)| label_of(name) == *label)
                .ok_or(DidNotCross::NotItsType)?;
            let payload = match (crossing, payload_type) {
                (Some(held), Some(payload_type)) => Some(Box::new(from_val(held, payload_type, below.child())?)),
                (None, None) => None,
                (Some(_), None) | (None, Some(_)) => return Err(DidNotCross::NotItsType),
            };
            Value::Sum {
                variant: variant.clone(),
                payload,
            }
        }
        Type::Id(record) => Value::Id {
            record: record.clone(),
            id: id_of(val)?,
        },
        Type::ForeignId(alias) => Value::ForeignId {
            alias: alias.clone(),
            id: id_of(val)?,
        },
        Type::User => Value::User(id_of(val)?),
    })
}

/// What a call returned, `option<A>`: no answer, or one of the contract's type.
pub fn answer_of(returned: &Val, expected: &Type) -> Result<Option<Value>, DidNotCross> {
    let Val::Option(answer) = returned else {
        return Err(DidNotCross::NotItsType);
    };
    match answer {
        Some(held) => from_val(held, expected, DepthLeft::of(RECURSION)).map(Some),
        None => Ok(None),
    }
}
