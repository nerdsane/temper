//! The IR's closed value types and the values of those types (S-IR-04).
//!
//! A value type is added only by a SPEC change, and `checks/49-ir-vocabulary` holds this list to the
//! one SPEC gives. Integers are unbounded, to match Quint and the solvers. A blob field holds the hash
//! and size of its bytes, and never the bytes. Past SPEC's named list, three types carry what its entries
//! already say a value can be: an id of a record (a reference), an alias-qualified foreign id (S-WORK-06)
//! and a user, the field a personal field names as its owner; a fourth is the principal, which only the
//! kernel builds.

use alloc::boxed::Box;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::cmp::Ordering;

use crate::errors::{InputError, LimitReached};
use crate::kinds::principal::Principal;
use crate::limits::{Bytes, Count, DECIMAL_DIGITS, DepthLeft};

/// The library's erased value: what a personal field holds once its owner is erased (S-LOG-08). A
/// personal field's type has this payload-free variant, and the loader refuses one that does not.
pub const ERASED_VALUE: &str = "ErasedValue";

/*~ verus! { ~*/

/// A bare name an app declares, parsed once where it enters v2 (S-IR-05). The kernel qualifies it with
/// its tenant and app (S-TENANT-02). Names compare exactly, case included.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Name(String);

impl Clone for Name {
    fn clone(&self) -> Self /*~ named copy ~*/
    /*~ ensures copy == *self, copy@ == self@, ~*/ {
        Self(self.0.clone())
    }
}

impl Name {
    /// Are these one name? The same as `==`, said so a proof can read it.
    pub fn same(&self, other: &Self) -> bool /*~ named same ~*/
    /*~ ensures same == (self@ == other@), ~*/ {
        self.0.eq(&other.0)
    }
}

/*~
impl View for Name {
    type V = Seq<char>;

    closed spec fn view(&self) -> Seq<char> {
        self.0@
    }
}
~*/

/*~ } ~*/

impl Name {
    /// A name is a letter or an underscore, then letters, digits and underscores. A skin's own form of
    /// a qualified name is lowered to this before it reaches the IR.
    pub fn parse(text: &str) -> Result<Self, InputError> {
        let mut chars = text.chars();
        let starts_well = chars
            .next()
            .is_some_and(|first| first.is_ascii_alphabetic() || first == '_');
        if !starts_well || !chars.all(|rest| rest.is_ascii_alphanumeric() || rest == '_') {
            return Err(InputError::Malformed {
                reading: "a declared name",
            });
        }
        Ok(Self(String::from(text)))
    }

    /// A name the library gives, written where it is called, so never one an app chose.
    pub(crate) fn of_the_library(text: &str) -> Self {
        Self(String::from(text))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A name reads the same as the text it was parsed from.
impl PartialEq<str> for Name {
    fn eq(&self, text: &str) -> bool {
        self.0 == text
    }
}

/*~ data { ~*/

/// An id no code reads into: it can be stored, compared for equality and sent, and nothing else.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct OpaqueId(String);

/*~ } ~*/

/// What stands between a parent's id and a child's own part.
const CHILD_PART: char = '.';

impl OpaqueId {
    /// A child's id: its parent's, then its own part, as a request names it (S-COMMIT-04). This and the next are the
    /// wire's one form of a child's id, and the only reading of an id.
    pub fn of_child(parent: &Self, own: &str) -> Self {
        let mut text = parent.0.clone();
        text.push(CHILD_PART);
        text.push_str(own);
        Self(text)
    }

    /// The id of the parent this child's id names, read from the right, so a root's id may hold what stands between
    /// the parts and an own part may not. An id with no parts names none.
    pub fn parent_of_child(&self) -> Option<Self> {
        let at = self.0.rfind(CHILD_PART)?;
        self.0.get(..at).map(|parent| Self(String::from(parent)))
    }

    pub fn new(id: String) -> Self {
        Self(id)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/*~ data { ~*/

/// An unbounded integer, as sign and magnitude. The magnitude's bytes run most significant first with
/// no leading zero byte, and zero has no bytes and is not negative, so each number has one form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Int {
    negative: bool,
    magnitude: Vec<u8>,
}

/*~ } ~*/

/*~ verus! { ~*/

impl Int {
    pub fn is_negative(&self) -> bool {
        self.negative
    }

    pub fn magnitude(&self) -> &[u8] {
        self.magnitude.as_slice()
    }
}

/*~ } ~*/

impl Int {
    pub fn from_i128(value: i128) -> Self {
        let bytes = value.unsigned_abs().to_be_bytes();
        let magnitude: Vec<u8> = bytes.iter().copied().skip_while(|byte| *byte == 0).collect();
        Self {
            negative: value < 0,
            magnitude,
        }
    }

    /// The one store encoding (S-IR-04): a sign byte, 0 for zero and above and 1 below zero, then the
    /// magnitude's bytes.
    pub fn to_store_bytes(&self) -> Vec<u8> {
        let mut bytes = vec![u8::from(self.negative)];
        bytes.extend_from_slice(&self.magnitude);
        bytes
    }

    /// The number in decimal digits, a minus before them if it is below zero.
    pub fn to_decimal(&self) -> String {
        let base = decimal_base();
        let mut digits = Vec::new();
        let mut left = self.magnitude.clone();
        while !left.is_empty() {
            let mut remainder = 0_u8;
            let mut quotient = Vec::new();
            for byte in &left {
                let held = u16::from_be_bytes([remainder, *byte]);
                let [_, digit] = held.checked_div(base).unwrap_or_default().to_be_bytes();
                let [_, rest] = held.checked_rem(base).unwrap_or_default().to_be_bytes();
                quotient.push(digit);
                remainder = rest;
            }
            digits.push(char::from(b'0'.wrapping_add(remainder)));
            left = quotient.into_iter().skip_while(|byte| *byte == 0).collect();
        }
        if digits.is_empty() {
            digits.push('0');
        }
        if self.negative {
            digits.push('-');
        }
        digits.into_iter().rev().collect()
    }

    /// Reads decimal digits back, in the one form `to_decimal` writes: no plus, no leading zero, no
    /// negative zero. The work grows with the square of the digits, so the limit comes first.
    pub fn from_decimal(text: &str) -> Result<Self, InputError> {
        let refused = InputError::Malformed {
            reading: "a number in decimal digits",
        };
        let length = u64::try_from(text.len()).unwrap_or(u64::MAX);
        DECIMAL_DIGITS.within(Count(length))?;
        let (negative, digits) = match text.strip_prefix('-') {
            Some(digits) => (true, digits),
            None => (false, text),
        };
        let bytes = digits.as_bytes();
        let is_zero = matches!(bytes, [b'0']);
        if bytes.is_empty() || (bytes.first() == Some(&b'0') && !is_zero) || (negative && is_zero) {
            return Err(refused);
        }
        let base = decimal_base();
        let mut magnitude: Vec<u8> = Vec::new();
        for byte in bytes {
            if !byte.is_ascii_digit() {
                return Err(refused);
            }
            let mut carry = u16::from(byte.wrapping_sub(b'0'));
            for held in magnitude.iter_mut().rev() {
                let [high, low] = u16::from(*held).wrapping_mul(base).wrapping_add(carry).to_be_bytes();
                *held = low;
                carry = u16::from(high);
            }
            let [_, low] = carry.to_be_bytes();
            if low != 0 {
                magnitude.insert(0, low);
            }
        }
        Ok(Self { negative, magnitude })
    }

    /// Reads the store encoding back. Bytes that are not the one form of the number they spell are
    /// refused: an unknown sign, a negative zero or a leading zero byte.
    pub fn from_store_bytes(bytes: &[u8]) -> Result<Self, InputError> {
        let refused = InputError::Malformed {
            reading: "a stored integer",
        };
        let Some((sign, magnitude)) = bytes.split_first() else {
            return Err(refused);
        };
        let negative = match sign {
            0 => false,
            1 => true,
            _ => return Err(refused),
        };
        if magnitude.first() == Some(&0) || (negative && magnitude.is_empty()) {
            return Err(refused);
        }
        Ok(Self {
            negative,
            magnitude: magnitude.to_vec(),
        })
    }
}

/// Ten, for decimal digits, said in what a digit is, since it is no limit.
fn decimal_base() -> u16 {
    u16::from(b'9'.wrapping_sub(b'0').wrapping_add(1))
}

/// By the numbers' order, so that a set or a map of integers keeps it.
impl Ord for Int {
    fn cmp(&self, other: &Self) -> Ordering {
        // With no leading zero byte, a longer magnitude is the larger, and then the first byte that differs says.
        let by_magnitude = |one: &[u8], two: &[u8]| {
            if one == two {
                Ordering::Equal
            } else if (one.len(), one) < (two.len(), two) {
                Ordering::Less
            } else {
                Ordering::Greater
            }
        };
        match (self.negative, other.negative) {
            (false, true) => Ordering::Greater,
            (true, false) => Ordering::Less,
            (false, false) => by_magnitude(&self.magnitude, &other.magnitude),
            (true, true) => by_magnitude(&other.magnitude, &self.magnitude),
        }
    }
}

impl PartialOrd for Int {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/*~ data { ~*/

/// A moment, as milliseconds since the Unix epoch. The commit's time is "now" for guards and effects.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Time(pub Int);

/// What a blob field holds, both computed by the kernel from the stored bytes (S-IR-06).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Blob {
    pub hash: Vec<u8>,
    pub size: Bytes,
}

/// The closed set of value types.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Type {
    Bool,
    Int,
    Text,
    Time,
    /// A count of milliseconds, never below zero.
    Milliseconds,
    Blob,
    Record(BTreeMap<Name, Type>),
    List(Box<Type>),
    Set(Box<Type>),
    Map(Box<Type>, Box<Type>),
    /// Each variant with its payload's type, or none for a payload-free one.
    Sum(BTreeMap<Name, Option<Type>>),
    /// The id of a record of this declared type: a reference.
    Id(Name),
    /// An id in another app, qualified by the alias of its import (S-WORK-06).
    ForeignId(Name),
    /// A person, by an opaque id. It grants nothing by itself.
    User,
    /// Who a move runs as. Only the kernel builds one (`crate::kinds::principal`).
    Principal,
}

/*~ } ~*/

impl Type {
    /// The types directly inside this one.
    pub fn parts(&self) -> Vec<&Type> {
        match self {
            Type::Bool
            | Type::Int
            | Type::Text
            | Type::Time
            | Type::Milliseconds
            | Type::Blob
            | Type::Id(_)
            | Type::ForeignId(_)
            | Type::User
            | Type::Principal => Vec::new(),
            Type::Record(fields) => fields.values().collect(),
            Type::List(item) | Type::Set(item) => vec![item.as_ref()],
            Type::Map(key, value) => vec![key.as_ref(), value.as_ref()],
            Type::Sum(variants) => variants.values().flatten().collect(),
        }
    }

    /// This type and every type inside it.
    pub fn with_every_part(&self) -> Vec<&Type> {
        let mut found = vec![self];
        let mut next = 0;
        while let Some(current) = found.get(next).copied() {
            found.extend(current.parts());
            next = next.saturating_add(1);
        }
        found
    }

    /// The form a status or a region takes: at least one variant, and no payload on any.
    pub fn is_payload_free_sum(&self) -> bool {
        matches!(self, Type::Sum(variants) if !variants.is_empty() && variants.values().all(Option::is_none))
    }

    /// What an input key of this type holds when it is left out: `None`, if this is the library's
    /// optional type, exactly a payload-free `None` and a `Some` with a payload (S-IR-06). Any other
    /// key has to be given.
    pub fn left_out_value(&self) -> Option<Value> {
        let variants = match self {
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
        let mut in_order = variants.iter();
        let (none, some) = (in_order.next()?, in_order.next()?);
        let is_optional = in_order.next().is_none()
            && none.0.as_str() == "None"
            && none.1.is_none()
            && some.0.as_str() == "Some"
            && some.1.is_some();
        is_optional.then(|| Value::Sum {
            variant: none.0.clone(),
            payload: None,
        })
    }

    /// Can a value of this type be the library's erased value, as a personal field's must (S-LOG-08)?
    pub fn includes_erased_value(&self) -> bool {
        matches!(self, Type::Sum(variants)
            if variants.iter().any(|(name, payload)| name.as_str() == ERASED_VALUE && payload.is_none()))
    }

    /// Does a value of this type hold what no caller may give: stored bytes' hash and size, or a
    /// principal (S-IR-06)?
    pub fn holds_server_only_value(&self) -> bool {
        let is_server_only = |part: &&Type| matches!(part, Type::Blob | Type::Principal);
        self.with_every_part().iter().any(is_server_only)
    }
}

/*~ data { ~*/

/// A value of one of the closed types.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Value {
    Bool(bool),
    Int(Int),
    Text(String),
    Time(Time),
    Milliseconds(Int),
    Blob(Blob),
    Record(BTreeMap<Name, Value>),
    List(Vec<Value>),
    Set(BTreeSet<Value>),
    Map(BTreeMap<Value, Value>),
    Sum { variant: Name, payload: Option<Box<Value>> },
    Id { record: Name, id: OpaqueId },
    ForeignId { alias: Name, id: OpaqueId },
    User(OpaqueId),
    Principal(Principal),
}

/*~ } ~*/

impl Value {
    /// The values directly inside this one.
    pub fn parts(&self) -> Vec<&Value> {
        match self {
            Value::Bool(_)
            | Value::Int(_)
            | Value::Text(_)
            | Value::Time(_)
            | Value::Milliseconds(_)
            | Value::Blob(_)
            | Value::Id { .. }
            | Value::ForeignId { .. }
            | Value::User(_)
            | Value::Principal(_) => Vec::new(),
            Value::Record(fields) => fields.values().collect(),
            Value::List(items) => items.iter().collect(),
            Value::Set(items) => items.iter().collect(),
            Value::Map(entries) => entries.iter().flat_map(|(key, value)| [key, value]).collect(),
            Value::Sum { payload, .. } => payload.iter().map(Box::as_ref).collect(),
        }
    }

    /// Does this hold a value no spec may write, since only the kernel knows it: a principal, a user,
    /// stored bytes' hash and size, or an id in another app (S-IR-04, S-IR-06, S-WORK-06)?
    pub fn holds_kernel_value(&self) -> bool {
        let mut pending = vec![self];
        while let Some(current) = pending.pop() {
            let is_kernel_value = matches!(
                current,
                Value::Principal(_) | Value::User(_) | Value::Blob(_) | Value::ForeignId { .. }
            );
            if is_kernel_value {
                return true;
            }
            pending.extend(current.parts());
        }
        false
    }

    /// Is this a value of that type? Each value has one type, and a count of milliseconds below zero
    /// is of none. The value's own depth is what costs here, and the limit is what stops a deep one.
    pub fn conforms_to(&self, expected: &Type, depth: DepthLeft) -> Result<bool, LimitReached> {
        let below = depth.deeper()?;
        Ok(match expected {
            Type::Bool => matches!(self, Value::Bool(_)),
            Type::Int => matches!(self, Value::Int(_)),
            Type::Text => matches!(self, Value::Text(_)),
            Type::Time => matches!(self, Value::Time(_)),
            Type::Milliseconds => matches!(self, Value::Milliseconds(count) if !count.is_negative()),
            Type::Blob => matches!(self, Value::Blob(_)),
            Type::Id(record) => matches!(self, Value::Id { record: named, .. } if named == record),
            Type::ForeignId(alias) => matches!(self, Value::ForeignId { alias: named, .. } if named == alias),
            Type::User => matches!(self, Value::User(_)),
            Type::Principal => matches!(self, Value::Principal(_)),
            Type::Record(fields) => {
                let Value::Record(values) = self else {
                    return Ok(false);
                };
                if values.len() != fields.len() {
                    return Ok(false);
                }
                for (name, field_type) in fields {
                    let Some(value) = values.get(name) else {
                        return Ok(false);
                    };
                    if !value.conforms_to(field_type, below.child())? {
                        return Ok(false);
                    }
                }
                true
            }
            Type::List(item) => {
                let Value::List(values) = self else {
                    return Ok(false);
                };
                for value in values {
                    if !value.conforms_to(item, below.child())? {
                        return Ok(false);
                    }
                }
                true
            }
            Type::Set(item) => {
                let Value::Set(values) = self else {
                    return Ok(false);
                };
                for value in values {
                    if !value.conforms_to(item, below.child())? {
                        return Ok(false);
                    }
                }
                true
            }
            Type::Map(key_type, value_type) => {
                let Value::Map(entries) = self else {
                    return Ok(false);
                };
                for (key, value) in entries {
                    if !key.conforms_to(key_type, below.child())? || !value.conforms_to(value_type, below.child())? {
                        return Ok(false);
                    }
                }
                true
            }
            Type::Sum(variants) => {
                let Value::Sum { variant, payload } = self else {
                    return Ok(false);
                };
                match (variants.get(variant), payload) {
                    (Some(None), None) => true,
                    (Some(Some(payload_type)), Some(value)) => value.conforms_to(payload_type, below.child())?,
                    (None, _) | (Some(None), Some(_)) | (Some(Some(_)), None) => false,
                }
            }
        })
    }
}
