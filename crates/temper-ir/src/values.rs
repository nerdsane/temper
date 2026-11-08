//! The IR's closed value types and the values of those types (S-IR-04).
//!
//! A value type is added only by a SPEC change, and `checks/49-ir-vocabulary` holds this list to the
//! one SPEC gives. Integers are unbounded, to match Quint and the solvers. A blob field holds the hash
//! and size of its bytes, and never the bytes. Past SPEC's named list, three types carry what its entries
//! already say a value can be: an id of a record (a reference), an alias-qualified foreign id (S-WORK-06)
//! and a user, the field a personal field names as its owner; a fourth is the principal, which only the
//! kernel builds.
//!
//! Text is held as its UTF-8 bytes, and maps and sets as sorted lists (`crate::sorted`), since the proof
//! of the encoding (S-IR-03) can read those and can't build a `String`, or read a `BTreeMap` of values
//! whose order it does not know.

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::cmp::Ordering;
use core::fmt;
use core::ops::Deref;

//@ use crate::encoding::{counted, is_utf8};
use crate::encoding::{Canonical, read_byte, read_bytes, utf8, write_bytes};
use crate::errors::{InputError, LimitReached};
use crate::ids::{id_text, name_text};
//@ use crate::ids::{is_id_text, is_name_text};
use crate::kinds::principal::Principal;
use crate::limits::{Bytes, DepthLeft};
use crate::sorted::{SortedMap, SortedSet};
//@ use vstd::prelude::*;

//@ verus! {

/// Text, as its UTF-8 bytes. `Text::new` takes it from a `&str`, and the decoder checks it.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Text {
    utf8: Vec<u8>,
}

impl Text {
    //@ pub closed spec fn view(&self) -> Seq<u8> { self.utf8@ }
}

impl Canonical for Text {
    //@ open spec fn encoded(&self) -> Seq<u8> { counted(self@) }
    //@ open spec fn is_value(&self, levels: nat) -> bool { is_utf8(self@) }
    //@ open spec fn same(&self, other: &Self) -> bool { self@ == other@ }

    fn encode(&self, out: &mut Vec<u8>, _depth: DepthLeft) -> Result<(), InputError> {
        let holds = utf8(self.utf8.as_slice());
        //@ assert(self@ == self.utf8@);
        //@ assert(holds == self.is_value(_depth.left()));
        if !holds {
            return Err(InputError::Malformed { reading: "text" });
        }
        write_bytes(self.utf8.as_slice(), out);
        Ok(())
    }

    fn decode(input: &[u8], at: usize, _depth: DepthLeft) -> Result<(Self, usize), InputError> {
        let (bytes, next) = read_bytes(input, at)?;
        if !utf8(bytes.as_slice()) {
            return Err(InputError::Malformed { reading: "text" });
        }
        Ok((Self { utf8: bytes }, next))
    }
}

/// A bare name an app declares, parsed once where it enters v2 (S-IR-05). The kernel qualifies it with
/// its tenant and app (S-TENANT-02). Names compare exactly, case included. An action's name is no `Name`
/// but a `crate::ids::ActionName`.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Name {
    text: Vec<u8>,
}

impl Name {
    //@ pub closed spec fn view(&self) -> Seq<u8> { self.text@ }
}

impl Canonical for Name {
    //@ open spec fn encoded(&self) -> Seq<u8> { counted(self@) }
    //@ open spec fn is_value(&self, levels: nat) -> bool { is_name_text(self@) }
    //@ open spec fn same(&self, other: &Self) -> bool { self@ == other@ }

    fn encode(&self, out: &mut Vec<u8>, _depth: DepthLeft) -> Result<(), InputError> {
        name_text(self.text.as_slice(), "a declared name")?;
        write_bytes(self.text.as_slice(), out);
        Ok(())
    }

    fn decode(input: &[u8], at: usize, _depth: DepthLeft) -> Result<(Self, usize), InputError> {
        let (bytes, next) = read_bytes(input, at)?;
        let text = name_text(bytes.as_slice(), "a declared name")?;
        Ok((Self { text }, next))
    }
}

/// An id no code reads into: it can be stored, compared for equality and sent, and nothing else. It is one
/// typed value, parsed once where it enters v2 (S-IR-05): `OpaqueId::parse` and the decoder share one rule,
/// `crate::ids::id_text`, and a child's id is built only by `OpaqueId::child`. It gives out no text but its
/// `Display`, so no code can take one apart.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct OpaqueId(Text);

impl OpaqueId {
    //@ pub closed spec fn view(&self) -> Seq<u8> { self.0@ }
}

impl Canonical for OpaqueId {
    //@ open spec fn encoded(&self) -> Seq<u8> { counted(self@) }
    //@ open spec fn is_value(&self, levels: nat) -> bool { is_id_text(self@) }
    //@ open spec fn same(&self, other: &Self) -> bool { self@ == other@ }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        //@ assert(self@ == self.0@);
        //@ assert(self.0@ == self.0.utf8@);
        if !id_text(self.0.utf8.as_slice()) {
            return Err(InputError::Malformed { reading: "an id" });
        }
        self.0.encode(out, depth)
    }

    fn decode(input: &[u8], at: usize, _depth: DepthLeft) -> Result<(Self, usize), InputError> {
        let (bytes, next) = read_bytes(input, at)?;
        if !id_text(bytes.as_slice()) {
            return Err(InputError::Malformed { reading: "an id" });
        }
        let found = Self(Text { utf8: bytes });
        //@ assert(found@ == bytes@);
        Ok((found, next))
    }
}

/// An unbounded integer, as sign and magnitude. The magnitude's bytes run most significant first with
/// no leading zero byte, and zero has no bytes and is not negative, so each number has one form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Int {
    negative: bool,
    magnitude: Vec<u8>,
}

impl Int {
    //@ /// Is this below zero?
    //@ pub closed spec fn is_below_zero(&self) -> bool { self.negative }
    //@ /// The magnitude's bytes.
    //@ pub closed spec fn magnitude_bytes(&self) -> Seq<u8> { self.magnitude@ }
}

impl Canonical for Int {
    //@ open spec fn encoded(&self) -> Seq<u8> { self.is_below_zero().encoded() + counted(self.magnitude_bytes()) }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     (self.magnitude_bytes().len() == 0 ==> !self.is_below_zero())
    //@         && (self.magnitude_bytes().len() > 0 ==> self.magnitude_bytes()[0] != 0)
    //@ }
    //@ open spec fn same(&self, other: &Self) -> bool {
    //@     self.is_below_zero() == other.is_below_zero() && self.magnitude_bytes() == other.magnitude_bytes()
    //@ }

    fn encode(&self, out: &mut Vec<u8>, _depth: DepthLeft) -> Result<(), InputError> {
        let refused = InputError::Malformed { reading: "an integer" };
        match self.magnitude.as_slice().first() {
            Some(first) => {
                if *first == 0 {
                    return Err(refused);
                }
            }
            None => {
                if self.negative {
                    return Err(refused);
                }
            }
        }
        out.push(if self.negative { 1 } else { 0 });
        write_bytes(self.magnitude.as_slice(), out);
        //@ assert(final(out)@ =~= old(out)@ + self.encoded());
        Ok(())
    }

    fn decode(input: &[u8], at: usize, _depth: DepthLeft) -> Result<(Self, usize), InputError> {
        //@ broadcast use crate::encoding::lemma_holds_at_both, crate::encoding::lemma_holds_at_tag;
        let refused = InputError::Malformed { reading: "an integer" };
        let (sign, n0) = read_byte(input, at)?;
        //@ proof { crate::encoding::lemma_byte_form(input@, at as int); }
        let negative = match sign {
            0 => false,
            1 => true,
            _ => return Err(refused),
        };
        let (magnitude, n1) = read_bytes(input, n0)?;
        match magnitude.as_slice().first() {
            Some(first) => {
                if *first == 0 {
                    return Err(refused);
                }
            }
            None => {
                if negative {
                    return Err(refused);
                }
            }
        }
        //@ proof { crate::encoding::lemma_subrange_join(input@, at as int, n0 as int, n1 as int); }
        Ok((Self { negative, magnitude }, n1))
    }
}

/// A moment, as milliseconds since the Unix epoch. The commit's time is "now" for guards and effects.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Time(pub Int);

/// What a blob field holds, both computed by the kernel from the stored bytes (S-IR-06).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Blob {
    pub hash: Vec<u8>,
    pub size: Bytes,
}

//@ #[verifier::external_type_specification]
//@ pub struct ExType(Type);

//@ #[verifier::external_type_specification]
//@ pub struct ExValue(Value);

//@ } // verus!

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
    Record(SortedMap<Name, Type>),
    List(Box<Type>),
    Set(Box<Type>),
    Map(Box<Type>, Box<Type>),
    /// Each variant with its payload's type, or none for a payload-free one.
    Sum(SortedMap<Name, Option<Type>>),
    /// The id of a record of this declared type: a reference.
    Id(Name),
    /// An id in another app, qualified by the alias of its import (S-WORK-06).
    ForeignId(Name),
    /// A person, by an opaque id. It grants nothing by itself.
    User,
    /// Who a move runs as. Only the kernel builds one (`crate::kinds::principal`).
    Principal,
}

/// A value of one of the closed types.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Value {
    Bool(bool),
    Int(Int),
    Text(Text),
    Time(Time),
    Milliseconds(Int),
    Blob(Blob),
    Record(SortedMap<Name, Value>),
    List(Vec<Value>),
    Set(SortedSet<Value>),
    Map(SortedMap<Value, Value>),
    Sum { variant: Name, payload: Option<Box<Value>> },
    Id { record: Name, id: OpaqueId },
    ForeignId { alias: Name, id: OpaqueId },
    User(OpaqueId),
    Principal(Principal),
}

impl Text {
    pub fn new(text: &str) -> Self {
        Self {
            utf8: text.as_bytes().to_vec(),
        }
    }

    /// The text. Every `Text` is UTF-8, as it came from a `&str` or through the decoder's check.
    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.utf8).unwrap_or_default()
    }
}

impl Deref for Text {
    type Target = str;

    fn deref(&self) -> &str {
        self.as_str()
    }
}

impl From<&str> for Text {
    fn from(text: &str) -> Self {
        Self::new(text)
    }
}

impl From<String> for Text {
    fn from(text: String) -> Self {
        Self {
            utf8: text.into_bytes(),
        }
    }
}

impl fmt::Debug for Text {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(self.as_str())
    }
}

impl Name {
    /// A name is a letter or an underscore, then letters, digits and underscores. A skin's own form of
    /// a qualified name is lowered to this before it reaches the IR.
    pub fn parse(text: &str) -> Result<Self, InputError> {
        Ok(Self {
            text: name_text(text.as_bytes(), "a declared name")?,
        })
    }

    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.text).unwrap_or_default()
    }
}

/// A name reads the same as the text it was parsed from.
impl PartialEq<str> for Name {
    fn eq(&self, text: &str) -> bool {
        self.as_str() == text
    }
}

impl From<&crate::ids::ActionName> for Name {
    /// An action named where any declaration can be, as in a loader's refusal. Both hold the same bytes
    /// by the same rule, and no text goes through a string operation on the way.
    fn from(action: &crate::ids::ActionName) -> Self {
        Self {
            text: action.text_bytes().to_vec(),
        }
    }
}

impl fmt::Debug for Name {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(self.as_str())
    }
}

impl OpaqueId {
    /// The one way in from text: not empty, within `crate::limits::RECORD_ID`, and with no control character.
    /// Anything else is opaque and stays as it came, `café 日本語`, `customer:one/two` and `a'b` among it.
    pub fn parse(text: &str) -> Result<Self, InputError> {
        if !id_text(text.as_bytes()) {
            return Err(InputError::Malformed { reading: "an id" });
        }
        Ok(Self(Text::new(text)))
    }

    /// A child's id (S-COMMIT-04): `<parent>.<own>`. Its own part holds no `.` and is not empty, so that no
    /// two pairs of a parent and a part give one id, and the whole is held to the one rule of an id.
    pub fn child(&self, own: &str) -> Result<Self, InputError> {
        if own.is_empty() || own.contains('.') {
            return Err(InputError::Malformed { reading: "a child's part" });
        }
        let mut whole = self.0.utf8.clone();
        whole.push(b'.');
        whole.extend_from_slice(own.as_bytes());
        if !id_text(&whole) {
            return Err(InputError::Malformed { reading: "a child's id" });
        }
        Ok(Self(Text { utf8: whole }))
    }

    /// How many bytes it holds, which is what copying it costs.
    pub fn byte_length(&self) -> usize {
        self.0.utf8.len()
    }
}

/// The text of an id, its only way out as text.
impl fmt::Display for OpaqueId {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(self.0.as_str())
    }
}

impl Int {
    pub fn from_i128(value: i128) -> Self {
        let bytes = value.unsigned_abs().to_be_bytes();
        let magnitude: Vec<u8> = bytes.iter().copied().skip_while(|byte| *byte == 0).collect();
        Self {
            negative: value < 0,
            magnitude,
        }
    }

    pub fn is_negative(&self) -> bool {
        self.negative
    }

    pub fn magnitude(&self) -> &[u8] {
        &self.magnitude
    }

    /// The one store encoding (S-IR-04): a sign byte, 0 for zero and above and 1 below zero, then the
    /// magnitude's bytes.
    pub fn to_store_bytes(&self) -> Vec<u8> {
        let mut bytes = vec![u8::from(self.negative)];
        bytes.extend_from_slice(&self.magnitude);
        bytes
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
        let Type::Sum(variants) = self else {
            return None;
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

    /// Does a value of this type hold what no caller may give: stored bytes' hash and size, or a
    /// principal (S-IR-06)?
    pub fn holds_server_only_value(&self) -> bool {
        let is_server_only = |part: &&Type| matches!(part, Type::Blob | Type::Principal);
        self.with_every_part().iter().any(is_server_only)
    }
}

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
