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
use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;
use core::cmp::Ordering;
use core::fmt;
use core::ops::Deref;

//@ use crate::encoding::{counted, is_utf8};
use crate::encoding::{Canonical, read_byte, read_byte_slice, read_bytes, utf8, write_bytes};
use crate::errors::{InputError, LimitReached};
use crate::ids::{id_text, name_text};
//@ use crate::ids::{is_id_text, is_name_text, starts_a_name};
/*~ use crate::ids::is_id_text; ~*/
use crate::kinds::principal::Principal;
use crate::limits::{Bytes, Count, DECIMAL_DIGITS, DepthLeft};
use crate::sorted::{SortedMap, SortedSet};
//@ use vstd::prelude::*;
/*~ use vstd::std_specs::iter::IteratorSpec; ~*/

/// The library's erased value: what a personal field holds once its owner is erased (S-LOG-08). A
/// personal field's type has this payload-free variant, and the loader refuses one that does not.
pub const ERASED_VALUE: &str = "ErasedValue";

//@ verus! {

/*~ verus! { ~*/

/// Text, as its UTF-8 bytes. `Text::new` takes it from a `&str`, and the decoder checks it.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub struct Text {
    utf8: Arc<Vec<u8>>,
}

impl Clone for Text {
    fn clone(&self) -> Self /*~ named copy ~*/
    /*~ ensures copy@ == self@, ~*/ {
        let utf8 = self.utf8.clone();
        /*~ proof { assert(utf8@ =~= self.utf8@); } ~*/
        Self { utf8 }
    }
}

/*~
impl View for Text {
    type V = Seq<u8>;

    closed spec fn view(&self) -> Seq<u8> {
        self.utf8@
    }
}
~*/

/*~ } ~*/

impl Text {
    //@ pub closed spec fn view(&self) -> Seq<u8> { self.utf8@ }
}

impl Canonical for Text {
    //@ open spec fn encoded(&self) -> Seq<u8> { counted(self@) }
    //@ open spec fn is_value(&self, levels: nat) -> bool { is_utf8(self@) }
    //@ open spec fn same_as(&self, other: &Self) -> bool { self@ == other@ }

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
        let (read, next) = read_bytes(input, at)?;
        if !utf8(read.as_slice()) {
            return Err(InputError::Malformed { reading: "text" });
        }
        Ok((Self { utf8: Arc::new(read) }, next))
    }
}

/*~ verus! { ~*/

/// A bare name an app declares, parsed once where it enters v2 (S-IR-05). The kernel qualifies it with
/// its tenant and app (S-TENANT-02). Names compare exactly, case included.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Name(Arc<String>);

impl Clone for Name {
    fn clone(&self) -> Self /*~ named copy ~*/
    /*~ ensures copy == *self, copy@ == self@, ~*/ {
        Self(self.0.clone())
    }
}

impl Name {
    /// Does this name read as this text?
    pub fn reads_as(&self, text: &String) -> bool /*~ named same ~*/
    /*~ ensures same == (self@ == text@), ~*/ {
        (*self.0).eq(text)
    }

    pub fn as_str(&self) -> &str /*~ named text ~*/
    /*~ ensures text@ == self@, ~*/ {
        self.0.as_str()
    }

    /// Are these one name? The same as `==`, said so a proof can read it.
    pub fn same(&self, other: &Self) -> bool /*~ named same ~*/
    /*~ ensures same == (self@ == other@), ~*/ {
        (*self.0).eq(&*other.0)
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

//@ /// A byte for each of these characters, which says all of them once they are ASCII.
//@ pub open spec fn one_byte_each(text: Seq<char>) -> Seq<u8> {
//@     Seq::new(text.len(), |i: int| text[i] as u8)
//@ }

impl Name {
    //@ pub closed spec fn view(&self) -> Seq<u8> { one_byte_each(self.0@) }
    //@ pub closed spec fn is_ascii(&self) -> bool { self.0.is_ascii() }
}

impl Canonical for Name {
    //@ open spec fn encoded(&self) -> Seq<u8> { counted(self@) }
    //@ open spec fn is_value(&self, levels: nat) -> bool { self.is_ascii() && is_name_text(self@) }
    //@ open spec fn same_as(&self, other: &Self) -> bool { self@ == other@ }

    fn encode(&self, out: &mut Vec<u8>, _depth: DepthLeft) -> Result<(), InputError> {
        let text = self.0.as_str();
        if !text.is_ascii() {
            return Err(InputError::Malformed {
                reading: "a declared name",
            });
        }
        //@ assert(text@ == self.0@);
        write_bytes(text.as_bytes(), out);
        Ok(())
    }

    fn decode(input: &[u8], at: usize, _depth: DepthLeft) -> Result<(Self, usize), InputError> {
        let (bytes, next) = read_bytes(input, at)?;
        let text = name_text(bytes.as_slice(), "a declared name")?;
        let found = Self(Arc::new(name_string(text.as_slice())));
        //@ assert(found@ == bytes@);
        //@ assert(found.is_ascii());
        Ok((found, next))
    }
}

/// The character of a byte a name holds. A byte is one character there, and the proof reads no other way from
/// a byte to a character that kernel code may write, so the list is written out.
fn name_character(byte: u8) -> char
//@ requires starts_a_name(byte) || (b'0' <= byte <= b'9'),
//@ ensures result as u32 == byte as u32,
{
    match byte {
        b'0' => '0',
        b'1' => '1',
        b'2' => '2',
        b'3' => '3',
        b'4' => '4',
        b'5' => '5',
        b'6' => '6',
        b'7' => '7',
        b'8' => '8',
        b'9' => '9',
        b'a' => 'a',
        b'b' => 'b',
        b'c' => 'c',
        b'd' => 'd',
        b'e' => 'e',
        b'f' => 'f',
        b'g' => 'g',
        b'h' => 'h',
        b'i' => 'i',
        b'j' => 'j',
        b'k' => 'k',
        b'l' => 'l',
        b'm' => 'm',
        b'n' => 'n',
        b'o' => 'o',
        b'p' => 'p',
        b'q' => 'q',
        b'r' => 'r',
        b's' => 's',
        b't' => 't',
        b'u' => 'u',
        b'v' => 'v',
        b'w' => 'w',
        b'x' => 'x',
        b'y' => 'y',
        b'z' => 'z',
        b'A' => 'A',
        b'B' => 'B',
        b'C' => 'C',
        b'D' => 'D',
        b'E' => 'E',
        b'F' => 'F',
        b'G' => 'G',
        b'H' => 'H',
        b'I' => 'I',
        b'J' => 'J',
        b'K' => 'K',
        b'L' => 'L',
        b'M' => 'M',
        b'N' => 'N',
        b'O' => 'O',
        b'P' => 'P',
        b'Q' => 'Q',
        b'R' => 'R',
        b'S' => 'S',
        b'T' => 'T',
        b'U' => 'U',
        b'V' => 'V',
        b'W' => 'W',
        b'X' => 'X',
        b'Y' => 'Y',
        b'Z' => 'Z',
        _ => '_',
    }
}

/// The characters of a name's bytes.
fn name_string(bytes: &[u8]) -> String
//@ requires is_name_text(bytes@),
//@ ensures one_byte_each(result@) == bytes@, result.is_ascii(),
{
    let mut text = String::new();
    let mut done: usize = 0;
    while done < bytes.len()
    //@ invariant
    //@     done <= bytes@.len(),
    //@     is_name_text(bytes@),
    //@     text@.len() == done,
    //@     forall|i: int| #![trigger text@[i]] 0 <= i < done ==> text@[i] as u32 == bytes@[i] as u32,
    //@     forall|i: int| #![trigger text@[i]] 0 <= i < done ==> (text@[i] as u32) < 128,
    //@ decreases bytes@.len() - done,
    {
        if let Some(byte) = bytes.get(done) {
            //@ assert(starts_a_name(bytes@[done as int]) || (b'0' <= bytes@[done as int] <= b'9'));
            text.push(name_character(*byte));
        }
        done = done.saturating_add(1);
    }
    //@ assert(one_byte_each(text@) =~= bytes@);
    text
}

/*~ data { ~*/

/// An id no code reads into: it can be stored, compared for equality and sent, and nothing else. It is one
/// typed value, parsed once where it enters v2 (S-IR-05): `OpaqueId::parse` and the decoder share one rule,
/// `crate::ids::id_text`, and a child's id is built only by `OpaqueId::child`. It gives out no text but its
/// `Display`, so no code can take one apart. Beside its text it holds where its last child part stands, read once
/// by `last_child_part` as it is made, which goes on no wire: all a request's id says of its parent is known by then.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct OpaqueId(Text, usize);

/// A list of bytes with none in it yet.
fn no_bytes() -> Vec<u8> /*~ named none ~*/
//@ ensures result@ == Seq::<u8>::empty(),
/*~ ensures none@ == Seq::<u8>::empty(), ~*/
{
    Vec::new()
}

/*~ } ~*/

/*~ verus! { ~*/

/*~
impl View for OpaqueId {
    type V = Seq<u8>;

    /// Its text's bytes, as the core's proof reads an id (S-IR-05).
    closed spec fn view(&self) -> Seq<u8> {
        self.0@
    }
}
~*/

/// Where the last child part of an id's text stands: the `.` between a parent's id and a child's own part (S-COMMIT-04),
/// read from the right, so a root's id may hold one and an own part may not. An id with none says its length, where no
/// part can stand, and in no more room than that, since every value and expression can hold an id.
fn last_child_part(text: &[u8]) -> usize {
    let mut at = text.len();
    while at > 0
    //@ invariant at <= text@.len(),
    //@ decreases at,
    /*~
        invariant
            at <= text@.len(),
        decreases at,
    ~*/
    {
        at = at.saturating_sub(1);
        if matches!(text.get(at), Some(b'.')) {
            return at;
        }
    }
    text.len()
}

impl OpaqueId {
    //@ pub closed spec fn view(&self) -> Seq<u8> { self.0@ }

    /// What `parse` reads, and the theorem says what it takes: exactly the text of an id, as it came.
    pub fn parse_bytes(text: &[u8]) -> Result<Self, InputError> /*~ named parsed ~*/
//@ ensures
    //@     result is Ok <==> is_id_text(text@),
    //@     result matches Ok(id) ==> id@ == text@,
    /*~
        ensures
            parsed is Ok <==> is_id_text(text@),
            parsed matches Ok(id) ==> id@ == text@,
    ~*/ {
        if !id_text(text) {
            return Err(InputError::Malformed { reading: "an id" });
        }
        let mut built = no_bytes();
        let mut done: usize = 0;
        while done < text.len()
        //@ invariant
        //@     done <= text@.len(),
        //@     built@ == text@.take(done as int),
        //@ decreases text@.len() - done,
        /*~
            invariant
                done <= text@.len(),
                built@ == text@.take(done as int),
            decreases text@.len() - done,
        ~*/
        {
            if let Some(byte) = text.get(done) {
                built.push(*byte);
            }
            //@ assert(built@ =~= text@.take(done + 1));
            /*~ proof { assert(built@ =~= text@.take(done + 1)); } ~*/
            done = done.saturating_add(1);
        }
        //@ assert(built@ =~= text@);
        /*~ proof { assert(built@ =~= text@); } ~*/
        let found = Self(Text { utf8: Arc::new(built) }, last_child_part(text));
        //@ assert(found@ == text@);
        /*~ proof { assert(found@ == text@); } ~*/
        Ok(found)
    }
}

/*~ } ~*/

impl Canonical for OpaqueId {
    //@ open spec fn encoded(&self) -> Seq<u8> { counted(self@) }
    //@ open spec fn is_value(&self, levels: nat) -> bool { is_id_text(self@) }
    //@ open spec fn same_as(&self, other: &Self) -> bool { self@ == other@ }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        //@ assert(self@ == self.0@);
        //@ assert(self.0@ == self.0.utf8@);
        if !id_text(self.0.utf8.as_slice()) {
            return Err(InputError::Malformed { reading: "an id" });
        }
        //@ proof { reveal(is_id_text); }
        self.0.encode(out, depth)
    }

    fn decode(input: &[u8], at: usize, _depth: DepthLeft) -> Result<(Self, usize), InputError> {
        let (read, next) = read_bytes(input, at)?;
        if !id_text(read.as_slice()) {
            return Err(InputError::Malformed { reading: "an id" });
        }
        let part = last_child_part(read.as_slice());
        let found = Self(Text { utf8: Arc::new(read) }, part);
        //@ assert(found@ == read@);
        Ok((found, next))
    }
}

/*~ data { ~*/

/// An unbounded integer, as sign and magnitude. The magnitude's bytes run most significant first with
/// no leading zero byte, and zero has no bytes and is not negative, so each number has one form.
#[derive(Clone)]
pub struct Int {
    held: Held,
}

/// The most magnitude bytes an integer holds in place, an `i128`'s.
const SMALL: usize = 16;

/// Where an integer keeps its sign and magnitude: up to `SMALL` bytes in place, the bytes past them zero, and more on
/// the heap. So reading a number allocates only for a long one, and each number is held one way.
#[derive(Clone)]
enum Held {
    Small {
        negative: bool,
        len: u8,
        bytes: [u8; SMALL],
    },
    Large {
        negative: bool,
        magnitude: Vec<u8>,
    },
}

/*~ } ~*/

/*~ verus! { ~*/

impl Int {
    //@ /// Is this below zero?
    //@ pub closed spec fn is_below_zero(&self) -> bool {
    //@     match self.held { Held::Small { negative, .. } => negative, Held::Large { negative, .. } => negative }
    //@ }
    //@ /// The magnitude's bytes.
    //@ pub closed spec fn magnitude_bytes(&self) -> Seq<u8> {
    //@     match self.held {
    //@         Held::Small { len, bytes, .. } => if len as int <= SMALL as int { bytes@.take(len as int) } else { bytes@ },
    //@         Held::Large { magnitude, .. } => magnitude@,
    //@     }
    //@ }

    /// The number of this sign and these bytes, held the one way they are held.
    fn of_bytes(negative: bool, magnitude: &[u8]) -> Self /*~ named made ~*/
    //@ ensures result.is_below_zero() == negative, result.magnitude_bytes() == magnitude@,
    /*~ ensures made.below_zero() == negative, made.magnitude_is() == magnitude@, made.held_one_way(), ~*/ {
        if magnitude.len() > SMALL {
            let mut long = Vec::new();
            long.extend_from_slice(magnitude);
            return Self {
                held: Held::Large {
                    negative,
                    magnitude: long,
                },
            };
        }
        let len = u8::try_from(magnitude.len()).ok().unwrap_or(0);
        let mut bytes = [0u8; SMALL];
        let mut at: usize = 0;
        while at < magnitude.len()
        //@ invariant
        //@     magnitude@.len() <= SMALL,
        //@     at <= magnitude@.len(),
        //@     bytes@.take(at as int) == magnitude@.take(at as int),
        //@ decreases magnitude@.len() - at,
        /*~
            invariant
                magnitude@.len() <= SMALL,
                at <= magnitude@.len(),
                bytes@.take(at as int) == magnitude@.take(at as int),
                forall|past: int| at <= past < SMALL ==> bytes@[past] == 0,
            decreases magnitude@.len() - at,
        ~*/
        {
            bytes[at] = magnitude.get(at).copied().unwrap_or(0);
            at = at.wrapping_add(1);
            //@ assert(bytes@.take(at as int) =~= magnitude@.take(at as int));
            /*~ proof { assert(bytes@.take(at as int) =~= magnitude@.take(at as int)); } ~*/
        }
        //@ assert(magnitude@.take(at as int) =~= magnitude@);
        /*~ proof { assert(magnitude@.take(at as int) =~= magnitude@); } ~*/
        Self {
            held: Held::Small { negative, len, bytes },
        }
    }

    pub fn is_negative(&self) -> bool /*~ named below ~*/
    //@ ensures result == self.is_below_zero(),
    /*~ ensures below == self.below_zero(), ~*/ {
        match &self.held {
            Held::Small { negative, .. } | Held::Large { negative, .. } => *negative,
        }
    }

    pub fn magnitude(&self) -> &[u8] /*~ named bytes ~*/
    //@ ensures result@ == self.magnitude_bytes(),
    /*~ ensures bytes@ == self.magnitude_is(), ~*/ {
        match &self.held {
            Held::Small { len, bytes, .. } => {
                let all = bytes.as_slice();
                match all.split_at_checked(usize::from(*len)) {
                    Some((held, _)) => held,
                    None => all,
                }
            }
            Held::Large { magnitude, .. } => magnitude.as_slice(),
        }
    }
}

/*~ } ~*/

impl Canonical for Int {
    //@ open spec fn encoded(&self) -> Seq<u8> { self.is_below_zero().encoded() + counted(self.magnitude_bytes()) }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     (self.magnitude_bytes().len() == 0 ==> !self.is_below_zero())
    //@         && (self.magnitude_bytes().len() > 0 ==> self.magnitude_bytes()[0] != 0)
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool {
    //@     self.is_below_zero() == other.is_below_zero() && self.magnitude_bytes() == other.magnitude_bytes()
    //@ }

    fn encode(&self, out: &mut Vec<u8>, _depth: DepthLeft) -> Result<(), InputError> {
        let refused = InputError::Malformed { reading: "an integer" };
        let (negative, magnitude) = (self.is_negative(), self.magnitude());
        match magnitude.first() {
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
        out.push(if negative { 1 } else { 0 });
        write_bytes(magnitude, out);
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
        let (magnitude, n1) = read_byte_slice(input, n0)?;
        match magnitude.first() {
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
        Ok((Self::of_bytes(negative, magnitude), n1))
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

/*~ } ~*/

//@ #[verifier::external_type_specification]
//@ pub struct ExType(Type);

//@ #[verifier::external_type_specification]
//@ pub struct ExValue(Value);

//@ } // verus!

/*~ data { ~*/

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
    /// Bytes as they are, which need not be text: what an HTTP body or a key holds as it crosses into a module.
    Bytes,
}

/*~ } ~*/

/*~ data { ~*/

/// A value of one of the closed types. `Id` is the one case that holds a record's id: walks over a value's parts
/// read it so (temper-admission's `names_a_record` and `ids_held`), so a new case that holds one must be named there.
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
    Bytes(Vec<u8>),
}

/*~ } ~*/

impl Text {
    pub fn new(text: &str) -> Self {
        Self {
            utf8: Arc::new(text.as_bytes().to_vec()),
        }
    }

    /// The text. Every `Text` is UTF-8, as it came from a `&str` or through the decoder's check.
    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.utf8).unwrap_or_default()
    }

    /// Whether this text holds `part`, with case folded on both sides, as a list's `contains` filter reads a text field.
    #[must_use]
    pub fn holds_folded(&self, part: &str) -> bool {
        let held = self.as_str();
        held.to_lowercase().contains(&part.to_lowercase())
    }

    /// Whether this text starts with `part`, with case folded on both sides, as a list's `startswith` filter reads a
    /// text field.
    #[must_use]
    pub fn starts_folded(&self, part: &str) -> bool {
        let held = self.as_str();
        held.to_lowercase().starts_with(&part.to_lowercase())
    }
}

/*~ verus! { ~*/

impl Text {
    /// Its bytes, the UTF-8 `as_str` reads, with no second check: for what writes them out as they are.
    pub fn as_bytes(&self) -> &[u8] /*~ named bytes ~*/
    /*~ ensures bytes@ == self@, ~*/ {
        self.utf8.as_slice()
    }
}

/*~ } ~*/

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
            utf8: Arc::new(text.into_bytes()),
        }
    }
}

impl fmt::Display for Text {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(self.as_str())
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
        name_text(text.as_bytes(), "a declared name")?;
        Ok(Self(Arc::new(String::from(text))))
    }

    /// A name the library gives, written where it is called, so never one an app chose.
    pub(crate) fn of_the_library(text: &str) -> Self {
        Self(Arc::new(String::from(text)))
    }
}

/// A name reads the same as the text it was parsed from.
impl PartialEq<str> for Name {
    fn eq(&self, text: &str) -> bool {
        self.0.as_str() == text
    }
}

/// What stands between a parent's id and a child's own part.
const CHILD_PART: char = '.';

impl OpaqueId {
    /// A child's id: its parent's, then its own part, as a request names it (S-COMMIT-04). This and the next are the
    /// wire's one form of a child's id, and the only reading of an id.
    pub fn of_child(parent: &Self, own: &str) -> Self {
        let mut text = String::from(parent.0.as_str());
        text.push(CHILD_PART);
        text.push_str(own);
        Self::new(text)
    }

    /// The id of the parent this child's id names, read from the right, so a root's id may hold what stands between
    /// the parts and an own part may not. An id with no parts names none.
    pub fn parent_of_child(&self) -> Option<Self> {
        if self.1 >= self.0.utf8.len() {
            return None;
        }
        let parent = self.0.as_str().get(..self.1)?;
        Some(Self::new(String::from(parent)))
    }

    /// The own part this child's id ends in, read as `parent_of_child` reads it. An id with no parts has none.
    pub fn own_part(&self) -> Option<&str> {
        self.0.as_str().get(self.1.checked_add(1)?..)
    }

    /// An id with no rule read, for a scenario's own fixed ids and for one the kernel makes from parts it holds. Text
    /// from outside becomes an id through `parse` or a decoder, which `checks/48-typed-ids` runs, and an invalid one
    /// built here gets no bytes.
    pub fn new(id: String) -> Self {
        let part = last_child_part(id.as_bytes());
        Self(Text::from(id), part)
    }

    /// Its text. `checks/48-typed-ids` refuses a string operation called on it in kernel code.
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }

    /// Its text's bytes, as `as_str` has them, for what writes an id out as it is.
    pub fn as_bytes(&self) -> &[u8] {
        self.0.as_bytes()
    }

    /// The one way in from text: not empty, within `crate::limits::RECORD_ID`, and with no control character.
    /// Anything else is opaque and stays as it came, `café 日本語`, `customer:one/two` and `a'b` among it.
    pub fn parse(text: &str) -> Result<Self, InputError> {
        Self::parse_bytes(text.as_bytes())
    }

    /// A child's id as a move makes one (S-COMMIT-04): the wire's one form, of its parent's id and an own part with something
    /// in it and nothing that stands between parts, so read from the right no two pairs of a parent and a part give one id,
    /// and the whole is held to the one rule of an id.
    pub fn child(&self, own: &str) -> Result<Self, InputError> {
        let whole = Self::of_child(self, own);
        if own.is_empty() || own.contains(CHILD_PART) || !id_text(whole.0.as_str().as_bytes()) {
            return Err(InputError::Malformed {
                reading: "a child's id",
            });
        }
        Ok(whole)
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

/*~ verus! { ~*/

/*~
/// The number these bytes say, the first the most significant.
pub open spec fn magnitude_of(bytes: Seq<u8>) -> nat
    decreases bytes.len(),
{
    if bytes.len() == 0 {
        0
    } else {
        (magnitude_of(bytes.drop_last()) * 256 + bytes.last()) as nat
    }
}

/// No byte in front says nothing.
pub open spec fn has_no_leading_zero(bytes: Seq<u8>) -> bool {
    bytes.len() == 0 || bytes[0] != 0
}

/// What this many bytes hold, the first being the least significant byte.
pub open spec fn digits_say(digits: Seq<u8>) -> nat
    decreases digits.len(),
{
    if digits.len() == 0 {
        0
    } else {
        (digits[0] + 256 * digits_say(digits.drop_first())) as nat
    }
}

/// What the place of this byte, counted from the least significant, is worth.
pub open spec fn place(at: nat) -> nat
    decreases at,
{
    if at == 0 {
        1
    } else {
        (256 * place((at - 1) as nat)) as nat
    }
}

/// One more digit at the far end.
pub proof fn lemma_digits_grow(digits: Seq<u8>, digit: u8)
    ensures
        digits_say(digits.push(digit)) == digits_say(digits) + digit * place(digits.len()),
    decreases digits.len(),
{
    assert(place(0) == 1);
    if digits.len() == 0 {
        assert(digits.push(digit).drop_first() =~= Seq::<u8>::empty());
        assert(digits_say(Seq::<u8>::empty()) == 0);
        assert(digits.push(digit)[0] == digit);
        assert(digits_say(digits.push(digit)) == digit + 256 * digits_say(digits.push(digit).drop_first()));
    } else {
        let rest = digits.drop_first();
        assert(digits.push(digit).drop_first() =~= rest.push(digit));
        assert(digits.push(digit)[0] == digits[0]);
        lemma_digits_grow(rest, digit);
        assert(256 * (digit * place(rest.len())) == digit * place(digits.len())) by (nonlinear_arith)
            requires place(digits.len() as nat) == 256 * place(rest.len() as nat);
    }
}

/// How large bytes with no leading zero are: they fill their length, and no more.
pub proof fn lemma_magnitude_bounds(bytes: Seq<u8>)
    ensures
        magnitude_of(bytes) < place(bytes.len()),
        bytes.len() > 0 && bytes[0] != 0 ==> magnitude_of(bytes) >= place((bytes.len() - 1) as nat),
    decreases bytes.len(),
{
    if bytes.len() > 0 {
        let shorter = bytes.drop_last();
        lemma_magnitude_bounds(shorter);
        let (low, last, whole) = (magnitude_of(shorter), bytes.last() as nat, magnitude_of(bytes));
        assert(whole < place(bytes.len())) by (nonlinear_arith)
            requires whole == low * 256 + last, last <= 255, low < place(shorter.len() as nat),
                place(bytes.len() as nat) == 256 * place(shorter.len() as nat);
        if bytes.len() == 1 {
            assert(magnitude_of(shorter) == 0);
            assert(place(0) == 1);
            assert(bytes[0] == bytes.last());
        } else if bytes[0] != 0 {
            assert(shorter[0] == bytes[0]);
            assert(whole >= place((bytes.len() - 1) as nat)) by (nonlinear_arith)
                requires whole == low * 256 + last, low >= place((shorter.len() - 1) as nat),
                    place((bytes.len() - 1) as nat) == 256 * place((shorter.len() - 1) as nat);
        }
    }
}

/// Bytes with no zero in front say more than nothing, if there are any.
pub proof fn lemma_a_number_of_bytes_is_not_zero(bytes: Seq<u8>)
    requires
        has_no_leading_zero(bytes),
        bytes.len() > 0,
    ensures
        magnitude_of(bytes) > 0,
{
    lemma_magnitude_bounds(bytes);
    lemma_place_is_positive((bytes.len() - 1) as nat);
}

/// A place is worth something.
pub proof fn lemma_place_is_positive(at: nat)
    ensures
        place(at) >= 1,
    decreases at,
{
    if at > 0 {
        lemma_place_is_positive((at - 1) as nat);
    }
}

/// Of two lists of one length with one prefix, the first byte after it decides.
pub proof fn lemma_first_difference_decides(one: Seq<u8>, other: Seq<u8>, at: int)
    requires
        one.len() == other.len(),
        0 <= at < one.len(),
        forall|before: int| 0 <= before < at ==> one[before] == other[before],
        one[at] < other[at],
    ensures
        magnitude_of(one) < magnitude_of(other),
    decreases one.len(),
{
    let (short_one, short_other) = (one.drop_last(), other.drop_last());
    if at == one.len() - 1 {
        assert(short_one =~= short_other);
    } else {
        lemma_first_difference_decides(short_one, short_other, at);
        let (low, high) = (magnitude_of(short_one), magnitude_of(short_other));
        assert(low * 256 + one.last() < high * 256 + other.last()) by (nonlinear_arith)
            requires low < high, one.last() <= 255;
    }
}
pub proof fn lemma_place_grows(from: nat, to: nat)
    requires
        from <= to,
    ensures
        place(from) <= place(to),
    decreases to - from,
{
    if from < to {
        lemma_place_grows(from, (to - 1) as nat);
    }
}
~*/

/// These, with no zero in front.
pub fn without_leading_zeros(magnitude: &[u8]) -> Vec<u8> /*~ named kept ~*/
/*~
    ensures
        magnitude_of(kept@) == magnitude_of(magnitude@),
        has_no_leading_zero(kept@),
~*/
{
    let mut kept = Vec::new();
    for byte in /*~ it: ~*/ magnitude.iter()
    /*~
        invariant
            has_no_leading_zero(kept@),
            magnitude_of(kept@) == magnitude_of(magnitude@.take(it.index@ as int)),
    ~*/
    {
        /*~ let ghost at = it.index@ as int; ~*/
        /*~ let ghost before = kept@; ~*/
        /*~ proof { assert(magnitude@[at] == *byte); } ~*/
        if *byte != 0 || !kept.is_empty() {
            kept.push(*byte);
            /*~
            proof {
                let upto = magnitude@.take(at + 1);
                assert(upto.drop_last() =~= magnitude@.take(at));
                assert(kept@.drop_last() =~= before);
                assert(kept@[0] != 0);
            }
            ~*/
        } else {
            /*~
            proof {
                let upto = magnitude@.take(at + 1);
                assert(upto.drop_last() =~= magnitude@.take(at));
                assert(upto.last() == 0);
                assert(magnitude_of(upto) == magnitude_of(upto.drop_last()) * 256);
                assert(magnitude_of(upto.drop_last()) == 0);
            }
            ~*/
        }
    }
    /*~ proof { assert(magnitude@.take(magnitude@.len() as int) =~= magnitude@); } ~*/
    kept
}

/// Digits, the first the least significant, as big-endian bytes.
pub fn most_significant_first(digits: &[u8]) -> Vec<u8> /*~ named bytes ~*/
/*~ ensures magnitude_of(bytes@) == digits_say(digits@), ~*/
{
    let mut bytes = Vec::new();
    let mut left = digits.len();
    /*~ proof { assert(digits@.subrange(left as int, digits@.len() as int) =~= Seq::<u8>::empty()); } ~*/
    while left > 0
    /*~
        invariant
            left <= digits@.len(),
            magnitude_of(bytes@) == digits_say(digits@.subrange(left as int, digits@.len() as int)),
        decreases left,
    ~*/
    {
        left = left.wrapping_sub(1);
        let byte = digits.get(left).copied().unwrap_or(0);
        /*~ let ghost before = bytes@; ~*/
        bytes.push(byte);
        /*~
        proof {
            let from = left as int;
            let rest = digits@.subrange(from, digits@.len() as int);
            assert(rest.drop_first() =~= digits@.subrange(from + 1, digits@.len() as int));
            assert(rest[0] == byte);
            assert(bytes@.drop_last() =~= before);
        }
        ~*/
    }
    /*~ proof { assert(digits@.subrange(0, digits@.len() as int) =~= digits@); } ~*/
    bytes
}

pub fn compare_magnitudes(one: &[u8], two: &[u8]) -> Ordering /*~ named order ~*/
/*~
    requires
        has_no_leading_zero(one@),
        has_no_leading_zero(two@),
    ensures
        order is Less <==> magnitude_of(one@) < magnitude_of(two@),
        order is Equal <==> magnitude_of(one@) == magnitude_of(two@),
        order is Greater <==> magnitude_of(one@) > magnitude_of(two@),
~*/
{
    /*~ proof { lemma_magnitude_bounds(one@); lemma_magnitude_bounds(two@); } ~*/
    if one.len() < two.len() {
        /*~ proof { lemma_place_grows(one@.len() as nat, (two@.len() - 1) as nat); } ~*/
        return Ordering::Less;
    }
    if one.len() > two.len() {
        /*~ proof { lemma_place_grows(two@.len() as nat, (one@.len() - 1) as nat); } ~*/
        return Ordering::Greater;
    }
    for at in 0..one.len()
    /*~
        invariant
            one@.len() == two@.len(),
            forall|before: int| 0 <= before < at ==> one@[before] == two@[before],
    ~*/
    {
        if let (Some(ours), Some(theirs)) = (one.get(at), two.get(at)) {
            if *ours < *theirs {
                /*~ proof { lemma_first_difference_decides(one@, two@, at as int); } ~*/
                return Ordering::Less;
            }
            if *ours > *theirs {
                /*~ proof { lemma_first_difference_decides(two@, one@, at as int); } ~*/
                return Ordering::Greater;
            }
        }
    }
    /*~ proof { assert(one@ =~= two@); } ~*/
    Ordering::Equal
}

/*~
/// What the first bytes of a magnitude hold, one byte further on: what they held, a byte's worth up, and that byte.
proof fn lemma_magnitude_reads_one_more(bytes: Seq<u8>, at: int)
    requires
        0 <= at < bytes.len(),
    ensures
        magnitude_of(bytes.subrange(0, at + 1)) == magnitude_of(bytes.subrange(0, at)) * 256 + bytes[at],
{
    let longer = bytes.subrange(0, at + 1);
    assert(longer.drop_last() =~= bytes.subrange(0, at));
    assert(longer.last() == bytes[at]);
}
~*/

/*~
/// One more byte in front of a magnitude: it is worth its place past the bytes after it.
proof fn lemma_magnitude_one_more_in_front(digit: u8, bytes: Seq<u8>)
    ensures
        magnitude_of(seq![digit] + bytes) == digit * place(bytes.len()) + magnitude_of(bytes),
    decreases bytes.len(),
{
    let whole = seq![digit] + bytes;
    assert(place(0) == 1);
    if bytes.len() == 0 {
        assert(whole.drop_last() =~= Seq::<u8>::empty());
        assert(whole.last() == digit);
        assert(magnitude_of(Seq::<u8>::empty()) == 0);
    } else {
        let shorter = bytes.drop_last();
        assert(whole.drop_last() =~= seq![digit] + shorter);
        assert(whole.last() == bytes.last());
        lemma_magnitude_one_more_in_front(digit, shorter);
        let worth = place(shorter.len());
        assert(place(bytes.len()) == 256 * worth);
        assert((digit * worth + magnitude_of(shorter)) * 256 == digit * (256 * worth) + magnitude_of(shorter) * 256)
            by (nonlinear_arith);
    }
}
~*/

impl Int {
    /*~
    /// Is this below zero?
    pub closed spec fn below_zero(&self) -> bool {
        match self.held {
            Held::Small { negative, .. } => negative,
            Held::Large { negative, .. } => negative,
        }
    }

    /// Its magnitude's bytes.
    pub closed spec fn magnitude_is(&self) -> Seq<u8> {
        match self.held {
            Held::Small { len, bytes, .. } => if len as int <= SMALL as int { bytes@.take(len as int) } else { bytes@ },
            Held::Large { magnitude, .. } => magnitude@,
        }
    }

    /// Held the one way it is: up to `SMALL` bytes in place with the bytes past them zero, more on the heap.
    pub closed spec fn held_one_way(&self) -> bool {
        match self.held {
            Held::Small { len, bytes, .. } => len as int <= SMALL as int
                && forall|past: int| len as int <= past < SMALL as int ==> bytes@[past] == 0,
            Held::Large { magnitude, .. } => magnitude@.len() > SMALL as int,
        }
    }

    /// The one form each number has: no zero byte in front, and zero is not below zero. It is held one way too.
    pub closed spec fn is_well(&self) -> bool {
        &&& has_no_leading_zero(self.magnitude_is())
        &&& self.below_zero() ==> self.magnitude_is().len() > 0
        &&& self.held_one_way()
    }

    /// The number this is.
    pub closed spec fn number(&self) -> int {
        if self.below_zero() { -(magnitude_of(self.magnitude_is()) as int) } else { magnitude_of(self.magnitude_is()) as int }
    }

    pub proof fn sign_and_magnitude_say_the_number_of_any(&self)
        ensures
            self.number() == (if self.below_zero() { -(magnitude_of(self.magnitude_is()) as int) } else { magnitude_of(self.magnitude_is()) as int }),
    {
    }

    pub proof fn sign_and_magnitude_say_the_number(&self)
        requires
            self.is_well(),
        ensures
            has_no_leading_zero(self.magnitude_is()),
            self.below_zero() ==> self.magnitude_is().len() > 0,
            self.number() == (if self.below_zero() { -(magnitude_of(self.magnitude_is()) as int) } else { magnitude_of(self.magnitude_is()) as int }),
    {
    }
    ~*/

    /// The same number.
    pub fn copied(&self) -> Self /*~ named copy ~*/
    /*~
        ensures
            copy.number() == self.number(),
            self.is_well() ==> copy.is_well(),
    ~*/ {
        Self::of_bytes(self.is_negative(), self.magnitude())
    }

    /// The number this count is.
    pub fn of_count(value: u64) -> Self /*~ named made ~*/
    /*~
        ensures
            made.is_well(),
            made.number() == value as int,
    ~*/ {
        // The count's bytes, filled in from the least significant: what is read so far is from `start` on.
        let mut bytes = [0u8; 8];
        let mut start: usize = 8;
        let mut rest = value;
        /*~
        proof {
            assert(place(0) == 1);
            assert(place(1) == 0x100);
            assert(place(2) == 0x1_0000);
            assert(place(3) == 0x100_0000);
            assert(place(4) == 0x1_0000_0000);
            assert(place(5) == 0x100_0000_0000);
            assert(place(6) == 0x1_0000_0000_0000);
            assert(place(7) == 0x100_0000_0000_0000);
            assert(place(8) == 0x1_0000_0000_0000_0000);
            assert(bytes@.subrange(8, 8) =~= Seq::<u8>::empty());
            assert(rest * 1 == rest) by (nonlinear_arith);
        }
        ~*/
        while rest != 0
        /*~
            invariant
                start <= 8,
                rest < place(start as nat),
                magnitude_of(bytes@.subrange(start as int, 8)) + rest * place((8 - start) as nat) == value as int,
                start < 8 && rest == 0 ==> bytes@[start as int] != 0,
            decreases rest,
        ~*/
        {
            /*~ let ghost before = bytes@.subrange(start as int, 8); ~*/
            /*~ let ghost was = rest; ~*/
            let above = rest >> u8::BITS;
            let low = rest.wrapping_sub(above << u8::BITS);
            /*~
            proof {
                assert(u8::BITS == 8);
                assert(above == rest / 256) by (bit_vector) requires above == rest >> 8u64;
                assert(above << 8u64 <= rest) by (bit_vector) requires above == rest >> 8u64;
                assert(low == rest % 256) by (bit_vector)
                    requires above == rest >> 8u64, low == rest - (above << 8u64), above << 8u64 <= rest;
            }
            ~*/
            let digit = u8::try_from(low).ok().unwrap_or(0);
            /*~ proof { assert(start > 0) by { if start == 0 { assert(place(0) == 1); } } } ~*/
            start = start.wrapping_sub(1);
            bytes[start] = digit;
            rest = above;
            /*~
            proof {
                assert(bytes@.subrange(start as int, 8) =~= seq![digit] + before);
                lemma_magnitude_one_more_in_front(digit, before);
                let worth = place(before.len());
                assert(digit as int == was as int % 256);
                assert(was as int == rest as int * 256 + digit as int);
                assert(place((8 - start) as nat) == 256 * worth);
                assert(was as int * worth == digit as int * worth + rest as int * (256 * worth)) by (nonlinear_arith)
                    requires was as int == rest as int * 256 + digit as int;
                let below = place(start as nat);
                assert(place((start + 1) as nat) == 256 * below);
                assert(rest < below) by (nonlinear_arith)
                    requires was as int == rest as int * 256 + digit as int, was < 256 * below, 0 <= digit;
                if rest == 0 {
                    assert(digit as int == was as int);
                }
            }
            ~*/
        }
        let magnitude = match bytes.as_slice().split_at_checked(start) {
            Some((_, kept)) => kept,
            None => bytes.as_slice(),
        };
        /*~
        proof {
            assert(magnitude@ =~= bytes@.subrange(start as int, 8));
            assert(0 * place((8 - start) as nat) == 0) by (nonlinear_arith);
        }
        ~*/
        Self::of_bytes(false, magnitude)
    }

    /// Which of two numbers is the larger.
    pub fn compared(&self, other: &Self) -> Ordering /*~ named order ~*/
    /*~
        requires
            self.is_well(),
            other.is_well(),
        ensures
            order is Less <==> self.number() < other.number(),
            order is Equal <==> self.number() == other.number(),
            order is Greater <==> self.number() > other.number(),
    ~*/ {
        /*~
        proof {
            lemma_magnitude_bounds(self.magnitude_is());
            lemma_magnitude_bounds(other.magnitude_is());
            if self.below_zero() {
                lemma_a_number_of_bytes_is_not_zero(self.magnitude_is());
            }
            if other.below_zero() {
                lemma_a_number_of_bytes_is_not_zero(other.magnitude_is());
            }
        }
        ~*/
        match (self.is_negative(), other.is_negative()) {
            (false, true) => Ordering::Greater,
            (true, false) => Ordering::Less,
            (false, false) => compare_magnitudes(self.magnitude(), other.magnitude()),
            (true, true) => compare_magnitudes(other.magnitude(), self.magnitude()),
        }
    }

    /// The number of this sign and these bytes, in its one form: a zero is never below zero.
    pub fn of_sign_and_magnitude(negative: bool, magnitude: Vec<u8>) -> Self /*~ named made ~*/
    /*~
        requires
            has_no_leading_zero(magnitude@),
        ensures
            made.is_well(),
            made.number() == (if negative { -(magnitude_of(magnitude@) as int) } else { magnitude_of(magnitude@) as int }),
    ~*/ {
        let negative = negative && !magnitude.is_empty();
        if magnitude.len() > SMALL {
            return Self {
                held: Held::Large { negative, magnitude },
            };
        }
        Self::of_bytes(negative, magnitude.as_slice())
    }

    /// Whether it is in the one form each number has, which is how a number is made and read back.
    pub fn in_its_one_form(&self) -> bool /*~ named well ~*/
    /*~ ensures well == self.is_well(), ~*/ {
        let magnitude = self.magnitude();
        let leading = magnitude.first();
        let no_zero_in_front = match leading {
            Some(byte) => *byte != 0,
            None => true,
        };
        no_zero_in_front && (!self.is_negative() || !magnitude.is_empty()) && self.is_held_one_way()
    }

    /// Whether it is held the one way it is, which is how a number is made.
    fn is_held_one_way(&self) -> bool /*~ named one ~*/
    /*~ ensures one == self.held_one_way(), ~*/ {
        match &self.held {
            Held::Small { len, bytes, .. } => {
                let mut at = usize::from(*len);
                if at > SMALL {
                    return false;
                }
                while at < SMALL
                /*~
                    invariant
                        self.held_one_way() <==> forall|past: int| *len as int <= past < SMALL as int ==> bytes@[past] == 0,
                        *len as int <= at <= SMALL,
                        forall|past: int| *len as int <= past < at ==> bytes@[past] == 0,
                    decreases SMALL - at,
                ~*/
                {
                    if bytes[at] != 0 {
                        /*~ proof { assert(bytes@[at as int] != 0); } ~*/
                        return false;
                    }
                    at = at.wrapping_add(1);
                }
                true
            }
            Held::Large { magnitude, .. } => magnitude.len() > SMALL,
        }
    }

    /// The number, if an `i128` holds it and it isn't zero below zero: what a question writes as one word, or one
    /// under a minus.
    pub fn small(&self) -> Option<i128> /*~ named small ~*/
    /*~ ensures small matches Some(number) ==> number as int == self.number(), ~*/ {
        let bytes = self.magnitude();
        let mut magnitude: i128 = 0;
        let mut at: usize = 0;
        while at < bytes.len()
        /*~
            invariant
                bytes@ == self.magnitude_is(),
                at <= bytes@.len(),
                0 <= magnitude,
                magnitude as int == magnitude_of(bytes@.subrange(0, at as int)) as int,
            decreases bytes@.len() - at,
        ~*/
        {
            let byte = *bytes.get(at)?;
            /*~ proof { lemma_magnitude_reads_one_more(bytes@, at as int); } ~*/
            magnitude = magnitude.checked_mul(256)?.checked_add(i128::from(byte))?;
            at = at.checked_add(1)?;
        }
        /*~ proof { assert(bytes@.subrange(0, at as int) =~= bytes@); } ~*/
        if !self.is_negative() {
            return Some(magnitude);
        }
        if magnitude == 0 {
            return None;
        }
        0_i128.checked_sub(magnitude)
    }
}

/*~ } ~*/

impl Int {
    pub fn from_i128(value: i128) -> Self {
        let bytes = value.unsigned_abs().to_be_bytes();
        let zeros = bytes.iter().take_while(|byte| **byte == 0).count();
        Self::of_bytes(value < 0, bytes.get(zeros..).unwrap_or_default())
    }

    /// The one store encoding (S-IR-04): a sign byte, 0 for zero and above and 1 below zero, then the
    /// magnitude's bytes.
    pub fn to_store_bytes(&self) -> Vec<u8> {
        let mut bytes = vec![u8::from(self.is_negative())];
        bytes.extend_from_slice(self.magnitude());
        bytes
    }

    /// The number in decimal digits, a minus before them if it is below zero.
    pub fn to_decimal(&self) -> String {
        let base = decimal_base();
        let mut digits = Vec::new();
        let mut left = self.magnitude().to_vec();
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
        if self.is_negative() {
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
        Ok(Self::of_sign_and_magnitude(negative, magnitude))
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
        Ok(Self::of_bytes(negative, magnitude))
    }
}

/// Ten, for decimal digits, said in what a digit is, since it is no limit.
fn decimal_base() -> u16 {
    u16::from(b'9'.wrapping_sub(b'0').wrapping_add(1))
}

/// The same number: the same sign and the same bytes, however they are held.
impl PartialEq for Int {
    fn eq(&self, other: &Self) -> bool {
        self.is_negative() == other.is_negative() && self.magnitude() == other.magnitude()
    }
}

impl Eq for Int {}

/// Its sign and its bytes, as it printed when it held them in a list.
impl fmt::Debug for Int {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Int")
            .field("negative", &self.is_negative())
            .field("magnitude", &self.magnitude())
            .finish()
    }
}

/// By the numbers' order, so that a set or a map of integers keeps it.
impl Ord for Int {
    fn cmp(&self, other: &Self) -> Ordering {
        self.compared(other)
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
            | Type::Bytes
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
            | Type::Bytes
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

    /// If this type is `Opt[T]` (`Sum { None, Some(T) }`), returns `Some((none_variant, some_variant, &T))`.
    fn optional_parts(&self) -> Option<(&Name, &Name, &Type)> {
        self.left_out_value()?;
        let variants = match self {
            Type::Sum(variants) => variants,
            Type::Bool
            | Type::Int
            | Type::Text
            | Type::Time
            | Type::Milliseconds
            | Type::Blob
            | Type::Bytes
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
        some.1.as_ref().map(|inner| (none.0, some.0, inner))
    }

    /// If this type is `Opt[T]` (`Sum { None, Some(T) }`), returns `Some(&T)`.
    #[must_use]
    pub fn optional_inner(&self) -> Option<&Type> {
        self.optional_parts().map(|(_, _, inner)| inner)
    }

    /// If this type is `Opt[T]` (`Sum { None, Some(T) }`), returns the `Some` variant's [`Name`].
    #[must_use]
    pub fn optional_some_variant(&self) -> Option<Name> {
        self.optional_parts().map(|(_, some, _)| some.clone())
    }

    /// Type-directed unwrapping of an `Opt[T]` value:
    /// - Returns `None` when `self` is not `Opt[T]` (or `value` is not a valid `None`/`Some` variant of it),
    /// - `Some(None)` when `self` is `Opt[T]` and `value` is `None`,
    /// - `Some(Some(inner))` when `self` is `Opt[T]` and `value` is `Some(inner)`.
    #[must_use]
    pub fn unwrap_optional_value<'a>(&self, value: &'a Value) -> Option<Option<&'a Value>> {
        let (none_name, some_name, _) = self.optional_parts()?;
        match value {
            Value::Sum { variant, payload: None } if variant == none_name => Some(None),
            Value::Sum {
                variant,
                payload: Some(inner),
            } if variant == some_name => Some(Some(inner.as_ref())),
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
            | Value::Principal(_)
            | Value::Bytes(_) => None,
        }
    }

    /// Whether this type is a payload-free sum (enum with no variant payloads).
    #[must_use]
    pub fn is_unit_sum(&self) -> bool {
        match self {
            Type::Sum(variants) => !variants.is_empty() && variants.iter().all(|(_, payload)| payload.is_none()),
            Type::Bool
            | Type::Int
            | Type::Text
            | Type::Time
            | Type::Milliseconds
            | Type::Blob
            | Type::Bytes
            | Type::Record(_)
            | Type::List(_)
            | Type::Set(_)
            | Type::Map(..)
            | Type::Id(_)
            | Type::ForeignId(_)
            | Type::User
            | Type::Principal => false,
        }
    }

    /// Whether a bare (non-optional) type is an automatically indexed scalar.
    fn is_bare_scalar(&self) -> bool {
        match self {
            Type::Bool
            | Type::Int
            | Type::Text
            | Type::Time
            | Type::Milliseconds
            | Type::Id(_)
            | Type::ForeignId(_)
            | Type::User => true,
            Type::Sum(_) => self.is_unit_sum(),
            Type::Blob
            | Type::Bytes
            | Type::Record(_)
            | Type::List(_)
            | Type::Set(_)
            | Type::Map(..)
            | Type::Principal => false,
        }
    }

    /// Whether a field of this type is automatically scalar-indexed for `$filter` and `$orderby` (S-READ-04):
    /// `Bool`, `Int`, `Time`, `Milliseconds`, `Text`, `Id`, `ForeignId`, `User`, payload-free `Sum` enums, and
    /// `Opt[T]` wrapping any of those scalar types.
    #[must_use]
    pub fn is_indexable_scalar(&self) -> bool {
        self.is_bare_scalar() || self.optional_inner().is_some_and(Self::is_bare_scalar)
    }

    /// Whether a bare (non-optional) type is `Text`.
    fn is_bare_text(&self) -> bool {
        match self {
            Type::Text => true,
            Type::Bool
            | Type::Int
            | Type::Time
            | Type::Milliseconds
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
            | Type::Principal => false,
        }
    }

    /// Whether a field of this type holds text searchable by `contains` / `startswith` (`Text` or `Opt[Text]`).
    #[must_use]
    pub fn is_text_searchable(&self) -> bool {
        self.is_bare_text() || self.optional_inner().is_some_and(Self::is_bare_text)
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
            | Value::Bytes(_)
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
}

/*~ verus! { ~*/

/*~
/// Maps and sets of values walk in a lawful order, and the derived order of what they hold is rustc's, in C-12's
/// trusted base.
pub open spec fn values_are_ordered() -> bool {
    &&& vstd::std_specs::btree::key_obeys_cmp_spec::<Name>()
    &&& vstd::std_specs::btree::key_obeys_cmp_spec::<Value>()
}

/// This place holds the first entry under this name, which is the one a lookup reads. What a map holds is sorted with
/// each key once, and its view doesn't say so, so what's read is the first.
pub open spec fn first_under<V>(entries: Seq<(Name, V)>, name: Name, place: int) -> bool {
    &&& 0 <= place < entries.len()
    &&& entries[place].0@ == name@
    &&& forall|before: int| 0 <= before < place ==> (#[trigger] entries[before]).0@ != name@
}

/// These fields hold a value of this field's type under its name.
pub open spec fn field_is_held(values: Seq<(Name, Value)>, field: (Name, Type), below: nat) -> bool
    decreases below + 1, 0nat,
{
    exists|place: int| #[trigger] first_under(values, field.0, place) && has_type(values[place].1, field.1, below)
}

/// This value is of this type, as `Value::conforms_to` reads it with this many levels.
pub open spec fn has_type(value: Value, expected: Type, levels: nat) -> bool
    decreases levels, 1nat,
{
    levels > 0 && {
        let below = (levels - 1) as nat;
        match expected {
            Type::Bool => value is Bool,
            Type::Int => value is Int,
            Type::Text => value is Text,
            Type::Time => value is Time,
            Type::Milliseconds => value matches Value::Milliseconds(count) && !count.below_zero(),
            Type::Blob => value is Blob,
            Type::Bytes => value is Bytes,
            Type::Id(record) => value matches Value::Id { record: named, .. } && named@ == record@,
            Type::ForeignId(alias) => value matches Value::ForeignId { alias: named, .. } && named@ == alias@,
            Type::User => value is User,
            Type::Principal => value is Principal,
            Type::Record(fields) => value matches Value::Record(values) && {
                &&& values@.len() == fields@.len()
                &&& forall|at: int| 0 <= at < fields@.len() ==> field_is_held(values@, #[trigger] fields@[at], below)
            },
            Type::List(item) => value matches Value::List(values) && forall|at: int|
                0 <= at < values@.len() ==> has_type(#[trigger] values@[at], *item, below),
            Type::Set(item) => value matches Value::Set(values) && forall|at: int|
                0 <= at < values@.len() ==> has_type(#[trigger] values@[at], *item, below),
            Type::Map(key_type, value_type) => value matches Value::Map(entries) && forall|at: int|
                0 <= at < entries@.len() ==> {
                    &&& has_type((#[trigger] entries@[at]).0, *key_type, below)
                    &&& has_type(entries@[at].1, *value_type, below)
                },
            Type::Sum(variants) => value matches Value::Sum { variant, payload } && exists|place: int| {
                &&& #[trigger] first_under(variants@, variant, place)
                &&& match (variants@[place].1, payload) {
                    (None, None) => true,
                    (Some(payload_type), Some(held)) => has_type(*held, payload_type, below),
                    _ => false,
                }
            },
        }
    }
}
~*/

/*~
proof fn lemma_one_first_place<V>(entries: Seq<(Name, V)>, name: Name, one: int, other: int)
    requires
        first_under(entries, name, one),
        first_under(entries, name, other),
    ensures
        one == other,
{
    if one < other {
        assert(entries[one].0@ == name@);
    } else if other < one {
        assert(entries[other].0@ == name@);
    }
}

proof fn lemma_a_record_holds_its_fields(value: Value, expected: Type, levels: nat, at: int)
    requires
        has_type(value, expected, levels),
        value is Record,
        expected is Record,
        0 <= at < expected->Record_0@.len(),
    ensures
        field_is_held(value->Record_0@, expected->Record_0@[at], (levels - 1) as nat),
{
}

proof fn lemma_a_list_holds_its_type(value: Value, expected: Type, levels: nat, at: int)
    requires
        has_type(value, expected, levels),
        value is List,
        expected is List,
        0 <= at < value->List_0@.len(),
    ensures
        has_type(value->List_0@[at], *(expected->List_0), (levels - 1) as nat),
{
}

proof fn lemma_a_set_holds_its_type(value: Value, expected: Type, levels: nat, at: int)
    requires
        has_type(value, expected, levels),
        value is Set,
        expected is Set,
        0 <= at < value->Set_0@.len(),
    ensures
        has_type(value->Set_0@[at], *(expected->Set_0), (levels - 1) as nat),
{
}

proof fn lemma_a_map_holds_its_type(value: Value, expected: Type, levels: nat, at: int)
    requires
        has_type(value, expected, levels),
        value is Map,
        expected is Map,
        0 <= at < value->Map_0@.len(),
    ensures
        has_type(value->Map_0@[at].0, *(expected->Map_0), (levels - 1) as nat),
        has_type(value->Map_0@[at].1, *(expected->Map_1), (levels - 1) as nat),
{
}

/// A sum is of its type by what the one place of its variant says, and in no other way.
proof fn lemma_a_variant_has_one_place(
    variant: Name,
    payload: Option<Box<Value>>,
    variants: SortedMap<Name, Option<Type>>,
    levels: nat,
    place: int,
)
    requires
        levels > 0,
        first_under(variants@, variant, place),
    ensures
        has_type(Value::Sum { variant, payload }, Type::Sum(variants), levels) == match (variants@[place].1, payload) {
            (None, None) => true,
            (Some(payload_type), Some(held)) => has_type(*held, payload_type, (levels - 1) as nat),
            _ => false,
        },
{
    let below = (levels - 1) as nat;
    let says = match (variants@[place].1, payload) {
        (None, None) => true,
        (Some(payload_type), Some(held)) => has_type(*held, payload_type, below),
        _ => false,
    };
    if has_type(Value::Sum { variant, payload }, Type::Sum(variants), levels) {
        let other = choose|other: int| {
            &&& #[trigger] first_under(variants@, variant, other)
            &&& match (variants@[other].1, payload) {
                (None, None) => true,
                (Some(payload_type), Some(held)) => has_type(*held, payload_type, below),
                _ => false,
            }
        };
        lemma_one_first_place(variants@, variant, other, place);
        assert(says);
    }
    if says {
        let value = Value::Sum { variant, payload };
        let expected = Type::Sum(variants);
        assert(first_under(expected->Sum_0@, value->variant, place));
        assert(has_type(value, expected, levels));
    }
}
~*/

/// What this map holds at this name, if it holds anything there.
fn named_in<'a, V>(map: &'a SortedMap<Name, V>, name: &Name) -> Option<&'a V> /*~ named found ~*/
/*~
    ensures
        found matches Some(value) ==> exists|place: int| #[trigger] first_under(map@, *name, place) && map@[place].1 == *value,
        found is None ==> forall|place: int| !#[trigger] first_under(map@, *name, place),
~*/
{
    let entries = map.entries();
    for entry in /*~ it: ~*/ entries.iter()
    /*~
        invariant
            entries@ == map@,
            forall|before: int| 0 <= before < it.index@ ==> (#[trigger] map@[before]).0@ != name@,
    ~*/
    {
        /*~ proof { assert(map@[it.index@ as int] == *entry); } ~*/
        if entry.0.same(name) {
            /*~ proof { assert(first_under(map@, *name, it.index@ as int)); } ~*/
            return Some(&entry.1);
        }
    }
    /*~
    proof {
        assert forall|place: int| !#[trigger] first_under(map@, *name, place) by {
            if first_under(map@, *name, place) {
                assert(map@[place].0@ == name@);
            }
        }
    }
    ~*/
    None
}

impl Value {
    /// Is this a value of that type? Each value has one type, and a count of milliseconds below zero
    /// is of none. The value's own depth is what costs here, and the limit is what stops a deep one.
    pub fn conforms_to(&self, expected: &Type, depth: DepthLeft) -> Result<bool, LimitReached> /*~ named fits ~*/
    /*~
        requires
            values_are_ordered(),
        ensures
            fits == Ok::<bool, LimitReached>(true) ==> has_type(*self, *expected, depth.levels()),
            fits == Ok::<bool, LimitReached>(false) ==> !has_type(*self, *expected, depth.levels()),
        decreases
            depth.levels(),
    ~*/ {
        /*~ let ghost levels = depth.levels(); ~*/
        let below = depth.deeper()?;
        match expected {
            Type::Bool => Ok(matches!(self, Value::Bool(_))),
            Type::Int => Ok(matches!(self, Value::Int(_))),
            Type::Text => Ok(matches!(self, Value::Text(_))),
            Type::Time => Ok(matches!(self, Value::Time(_))),
            Type::Milliseconds => {
                if let Value::Milliseconds(count) = self {
                    Ok(!count.is_negative())
                } else {
                    Ok(false)
                }
            }
            Type::Blob => Ok(matches!(self, Value::Blob(_))),
            Type::Bytes => Ok(matches!(self, Value::Bytes(_))),
            Type::Id(record) => {
                if let Value::Id { record: named, .. } = self {
                    Ok(named.same(record))
                } else {
                    Ok(false)
                }
            }
            Type::ForeignId(alias) => {
                if let Value::ForeignId { alias: named, .. } = self {
                    Ok(named.same(alias))
                } else {
                    Ok(false)
                }
            }
            Type::User => Ok(matches!(self, Value::User(_))),
            Type::Principal => Ok(matches!(self, Value::Principal(_))),
            Type::Record(fields) => {
                let Value::Record(values) = self else {
                    return Ok(false);
                };
                if values.entries().len() != fields.entries().len() {
                    return Ok(false);
                }
                let entries = fields.entries();
                for entry in /*~ it: ~*/ entries.iter()
                /*~
                    invariant
                        *self == Value::Record(*values),
                        *expected == Type::Record(*fields),
                        values@.len() == fields@.len(),
                        values_are_ordered(),
                        below.levels() + 1 == levels,
                        levels == depth.levels(),
                        entries@ == fields@,
                        forall|at: int| 0 <= at < it.index@ ==> field_is_held(values@, #[trigger] fields@[at], below.levels()),
                ~*/
                {
                    /*~ proof { assert(fields@[it.index@ as int] == *entry); } ~*/
                    let Some(value) = named_in(values, &entry.0) else {
                        /*~
                        proof {
                            if has_type(*self, *expected, levels) {
                                lemma_a_record_holds_its_fields(*self, *expected, levels, it.index@ as int);
                                let place = choose|place: int| {
                                    &&& #[trigger] first_under(values@, entry.0, place)
                                    &&& has_type(values@[place].1, entry.1, (levels - 1) as nat)
                                };
                                assert(first_under(values@, entry.0, place));
                            }
                        }
                        ~*/
                        return Ok(false);
                    };
                    /*~
                    let ghost place = choose|place: int| {
                        &&& #[trigger] first_under(values@, entry.0, place)
                        &&& values@[place].1 == *value
                    };
                    ~*/
                    if !value.conforms_to(&entry.1, below.child())? {
                        /*~
                        proof {
                            if has_type(*self, *expected, levels) {
                                lemma_a_record_holds_its_fields(*self, *expected, levels, it.index@ as int);
                                let other = choose|other: int| {
                                    &&& #[trigger] first_under(values@, entry.0, other)
                                    &&& has_type(values@[other].1, entry.1, (levels - 1) as nat)
                                };
                                lemma_one_first_place(values@, entry.0, other, place);
                            }
                        }
                        ~*/
                        return Ok(false);
                    }
                    /*~
                    proof {
                        assert(first_under(values@, fields@[it.index@ as int].0, place));
                        assert(field_is_held(values@, fields@[it.index@ as int], below.levels()));
                    }
                    ~*/
                }
                /*~
                proof {
                    assert(below.levels() == (levels - 1) as nat);
                    assert(values@.len() == fields@.len());
                    assert forall|at: int| 0 <= at < fields@.len() implies field_is_held(values@, #[trigger] fields@[at], (levels - 1) as nat) by {
                        assert(field_is_held(values@, fields@[at], below.levels()));
                    }
                    assert(has_type(*self, *expected, levels));
                }
                ~*/
                Ok(true)
            }
            Type::List(item) => {
                let Value::List(values) = self else {
                    return Ok(false);
                };
                for value in /*~ it: ~*/ values.iter()
                /*~
                    invariant
                        *self is List,
                        self->List_0 == *values,
                        *expected is List,
                        expected->List_0 == *item,
                        values_are_ordered(),
                        below.levels() + 1 == levels,
                        levels == depth.levels(),
                        forall|at: int| 0 <= at < it.index@ ==> has_type(#[trigger] values@[at], **item, below.levels()),
                ~*/
                {
                    /*~ proof { assert(values@[it.index@ as int] == *value); } ~*/
                    if !value.conforms_to(item, below.child())? {
                        /*~
                        proof {
                            if has_type(*self, *expected, levels) {
                                lemma_a_list_holds_its_type(*self, *expected, levels, it.index@ as int);
                            }
                        }
                        ~*/
                        return Ok(false);
                    }
                }
                /*~ proof { assert(has_type(*self, *expected, levels)); } ~*/
                Ok(true)
            }
            Type::Set(item) => {
                let Value::Set(values) = self else {
                    return Ok(false);
                };
                let items = values.items();
                for value in /*~ it: ~*/ items.iter()
                /*~
                    invariant
                        *self is Set,
                        self->Set_0 == *values,
                        *expected is Set,
                        expected->Set_0 == *item,
                        values_are_ordered(),
                        below.levels() + 1 == levels,
                        levels == depth.levels(),
                        items@ == values@,
                        forall|at: int| 0 <= at < it.index@ ==> has_type(#[trigger] values@[at], **item, below.levels()),
                ~*/
                {
                    /*~ proof { assert(values@[it.index@ as int] == *value); } ~*/
                    if !value.conforms_to(item, below.child())? {
                        /*~
                        proof {
                            if has_type(*self, *expected, levels) {
                                lemma_a_set_holds_its_type(*self, *expected, levels, it.index@ as int);
                            }
                        }
                        ~*/
                        return Ok(false);
                    }
                }
                /*~ proof { assert(has_type(*self, *expected, levels)); } ~*/
                Ok(true)
            }
            Type::Map(key_type, value_type) => {
                let Value::Map(entries) = self else {
                    return Ok(false);
                };
                let held = entries.entries();
                for entry in /*~ it: ~*/ held.iter()
                /*~
                    invariant
                        *self is Map,
                        self->Map_0 == *entries,
                        *expected is Map,
                        expected->Map_0 == *key_type,
                        expected->Map_1 == *value_type,
                        values_are_ordered(),
                        below.levels() + 1 == levels,
                        levels == depth.levels(),
                        held@ == entries@,
                        forall|at: int| 0 <= at < it.index@ ==> {
                            &&& has_type((#[trigger] entries@[at]).0, **key_type, below.levels())
                            &&& has_type(entries@[at].1, **value_type, below.levels())
                        },
                ~*/
                {
                    /*~ proof { assert(entries@[it.index@ as int] == *entry); } ~*/
                    if !entry.0.conforms_to(key_type, below.child())?
                        || !entry.1.conforms_to(value_type, below.child())?
                    {
                        /*~
                        proof {
                            if has_type(*self, *expected, levels) {
                                lemma_a_map_holds_its_type(*self, *expected, levels, it.index@ as int);
                            }
                        }
                        ~*/
                        return Ok(false);
                    }
                }
                /*~ proof { assert(has_type(*self, *expected, levels)); } ~*/
                Ok(true)
            }
            Type::Sum(variants) => {
                let Value::Sum { variant, payload } = self else {
                    return Ok(false);
                };
                let found = named_in(variants, variant);
                /*~
                let ghost place = if let Some(held) = found {
                    choose|place: int| {
                        &&& #[trigger] first_under(variants@, *variant, place)
                        &&& variants@[place].1 == *held
                    }
                } else {
                    0int
                };
                proof {
                    if found is Some {
                        lemma_a_variant_has_one_place(*variant, *payload, *variants, levels, place);
                    } else if has_type(*self, *expected, levels) {
                        let other = choose|other: int| #[trigger] first_under(variants@, *variant, other);
                        assert(first_under(variants@, *variant, other));
                    }
                }
                ~*/
                match (found, payload) {
                    (Some(None), None) => Ok(true),
                    (Some(Some(payload_type)), Some(value)) => value.conforms_to(payload_type, below.child()),
                    (None, _) | (Some(None), Some(_)) | (Some(Some(_)), None) => Ok(false),
                }
            }
        }
    }
}

/*~ } ~*/
