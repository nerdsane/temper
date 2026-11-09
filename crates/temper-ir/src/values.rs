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
/*~ use vstd::std_specs::iter::IteratorSpec; ~*/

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
    /// Does this name read as this text?
    pub fn reads_as(&self, text: &String) -> bool /*~ named same ~*/
    /*~ ensures same == (self@ == text@), ~*/ {
        self.0.eq(text)
    }

    pub fn as_str(&self) -> &str /*~ named text ~*/
    /*~ ensures text@ == self@, ~*/ {
        self.0.as_str()
    }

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

impl Int {
    /*~
    /// Is this below zero?
    pub closed spec fn below_zero(&self) -> bool {
        self.negative
    }

    /// Its magnitude's bytes.
    pub closed spec fn magnitude_is(&self) -> Seq<u8> {
        self.magnitude@
    }

    /// The one form each number has: no zero byte in front, and zero is not below zero.
    pub closed spec fn is_well(&self) -> bool {
        &&& has_no_leading_zero(self.magnitude@)
        &&& self.negative ==> self.magnitude@.len() > 0
    }

    /// The number this is.
    pub closed spec fn number(&self) -> int {
        if self.negative { -(magnitude_of(self.magnitude@) as int) } else { magnitude_of(self.magnitude@) as int }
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
        let copy = Self {
            negative: self.negative,
            magnitude: self.magnitude.clone(),
        };
        /*~ proof { assert(copy.magnitude@ =~= self.magnitude@); } ~*/
        copy
    }

    /// The number this count is.
    pub fn of_count(value: u64) -> Self /*~ named made ~*/
    /*~
        ensures
            made.is_well(),
            made.number() == value as int,
    ~*/ {
        let mut digits = Vec::new();
        let mut rest = value;
        /*~ proof { assert(place(0) == 1); assert(digits_say(digits@) == 0); assert(rest * 1 == rest) by (nonlinear_arith); } ~*/
        while rest != 0
        /*~
            invariant
                digits_say(digits@) + rest * place(digits@.len() as nat) == value as int,
            decreases rest,
        ~*/
        {
            /*~ let ghost before = digits@; ~*/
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
            digits.push(digit);
            rest = above;
            /*~
            proof {
                lemma_digits_grow(before, digit);
                let worth = place(before.len() as nat);
                assert(digit as int == was as int % 256);
                assert(was as int == rest as int * 256 + digit as int);
                assert(place(digits@.len() as nat) == 256 * worth);
                assert(was as int * worth == digit as int * worth + rest as int * (256 * worth)) by (nonlinear_arith)
                    requires was as int == rest as int * 256 + digit as int;
            }
            ~*/
        }
        /*~ proof { assert(0 * place(digits@.len() as nat) == 0) by (nonlinear_arith); } ~*/
        let bytes = most_significant_first(digits.as_slice());
        Self::of_sign_and_magnitude(false, without_leading_zeros(bytes.as_slice()))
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
            lemma_magnitude_bounds(self.magnitude@);
            lemma_magnitude_bounds(other.magnitude@);
            if self.negative {
                lemma_a_number_of_bytes_is_not_zero(self.magnitude@);
            }
            if other.negative {
                lemma_a_number_of_bytes_is_not_zero(other.magnitude@);
            }
        }
        ~*/
        match (self.negative, other.negative) {
            (false, true) => Ordering::Greater,
            (true, false) => Ordering::Less,
            (false, false) => compare_magnitudes(self.magnitude.as_slice(), other.magnitude.as_slice()),
            (true, true) => compare_magnitudes(other.magnitude.as_slice(), self.magnitude.as_slice()),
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
        Self { negative, magnitude }
    }

    pub fn is_negative(&self) -> bool /*~ named below ~*/
    /*~ ensures below == self.below_zero(), ~*/ {
        self.negative
    }

    pub fn magnitude(&self) -> &[u8] /*~ named bytes ~*/
    /*~ ensures bytes@ == self.magnitude_is(), ~*/ {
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
        self.compared(other)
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
}

/*~ verus! { ~*/

/*~
/// Maps and sets of values walk in a lawful order, and the derived order of what they hold is rustc's, in C-12's
/// trusted base.
pub open spec fn values_are_ordered() -> bool {
    &&& vstd::std_specs::btree::key_obeys_cmp_spec::<Name>()
    &&& vstd::std_specs::btree::key_obeys_cmp_spec::<Value>()
}

/// This value is of this type, as `Value::conforms_to` reads it with this many levels.
pub open spec fn has_type(value: Value, expected: Type, levels: nat) -> bool
    decreases levels,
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
            Type::Id(record) => value matches Value::Id { record: named, .. } && named@ == record@,
            Type::ForeignId(alias) => value matches Value::ForeignId { alias: named, .. } && named@ == alias@,
            Type::User => value is User,
            Type::Principal => value is Principal,
            Type::Record(fields) => value matches Value::Record(values) && {
                &&& values@.len() == fields@.len()
                &&& forall|name: Name| #[trigger] fields@.contains_key(name) ==> {
                    &&& values@.contains_key(name)
                    &&& has_type(values@[name], fields@[name], below)
                }
            },
            Type::List(item) => value matches Value::List(values) && {
                forall|at: int| 0 <= at < values@.len() ==> has_type(#[trigger] values@[at], *item, below)
            },
            Type::Set(item) => value matches Value::Set(values) && {
                forall|one: Value| #[trigger] values@.contains(one) ==> has_type(one, *item, below)
            },
            Type::Map(key_type, value_type) => value matches Value::Map(entries) && {
                forall|key: Value| #[trigger] entries@.contains_key(key) ==> {
                    &&& has_type(key, *key_type, below)
                    &&& has_type(entries@[key], *value_type, below)
                }
            },
            Type::Sum(variants) => value matches Value::Sum { variant, payload } && {
                &&& variants@.contains_key(variant)
                &&& match (variants@[variant], payload) {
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

proof fn lemma_a_set_holds_its_type(value: Value, expected: Type, levels: nat, one: Value)
    requires
        has_type(value, expected, levels),
        value is Set,
        expected is Set,
        value->Set_0@.contains(one),
    ensures
        has_type(one, *(expected->Set_0), (levels - 1) as nat),
{
}

proof fn lemma_a_map_holds_its_type(value: Value, expected: Type, levels: nat, key: Value)
    requires
        has_type(value, expected, levels),
        value is Map,
        expected is Map,
        value->Map_0@.contains_key(key),
    ensures
        has_type(key, *(expected->Map_0), (levels - 1) as nat),
        has_type(value->Map_0@[key], *(expected->Map_1), (levels - 1) as nat),
{
}
~*/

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
                if values.len() != fields.len() {
                    return Ok(false);
                }
                let walk = fields.iter();
                /*~ let ghost all = walk.remaining(); ~*/
                for (name, field_type) in /*~ it: ~*/ walk
                /*~
                    invariant
                        *self == Value::Record(*values),
                        *expected == Type::Record(*fields),
                        values@.len() == fields@.len(),
                        values_are_ordered(),
                        below.levels() + 1 == levels,
                        levels == depth.levels(),
                        it.seq() == all,
                        forall|at: int| 0 <= at < all.len()
                            ==> fields@.contains_key(*all[at].0) && fields@[*all[at].0] == *all[at].1,
                        forall|name: Name| #[trigger] fields@.contains_key(name) ==> all.contains((&name, &fields@[name])),
                        forall|at: int| 0 <= at < it.index@ ==> {
                            &&& values@.contains_key(*all[at].0)
                            &&& has_type(values@[*all[at].0], fields@[*all[at].0], below.levels())
                        },
                ~*/
                {
                    /*~ proof { assert(*all[it.index@ as int].0 == *name && *all[it.index@ as int].1 == *field_type); } ~*/
                    let Some(value) = values.get(name) else {
                        /*~
                        proof {
                            assert(fields@.contains_key(*name));
                            assert(!values@.contains_key(*name));
                        }
                        ~*/
                        return Ok(false);
                    };
                    if !value.conforms_to(field_type, below.child())? {
                        /*~
                        proof {
                            assert(fields@.contains_key(*name));
                            assert(!has_type(values@[*name], fields@[*name], (levels - 1) as nat));
                        }
                        ~*/
                        return Ok(false);
                    }
                }
                /*~
                proof {
                    assert forall|name: Name| #[trigger] fields@.contains_key(name) implies {
                        &&& values@.contains_key(name)
                        &&& has_type(values@[name], fields@[name], below.levels())
                    } by {
                        let at = choose|at: int| 0 <= at < all.len() && all[at] == (&name, &fields@[name]);
                        assert(*all[at].0 == name);
                    }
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
                            let at = it.index@ as int;
                            assert(!has_type(values@[at], **item, (levels - 1) as nat));
                            assert(0 <= at < values@.len());
                            if has_type(*self, *expected, levels) {
                                lemma_a_list_holds_its_type(*self, *expected, levels, at);
                            }
                        }
                        ~*/
                        return Ok(false);
                    }
                }
                Ok(true)
            }
            Type::Set(item) => {
                let Value::Set(values) = self else {
                    return Ok(false);
                };
                let walk = values.iter();
                /*~ let ghost all = walk.remaining(); ~*/
                for value in /*~ it: ~*/ walk
                /*~
                    invariant
                        *self is Set,
                        self->Set_0 == *values,
                        *expected is Set,
                        expected->Set_0 == *item,
                        values_are_ordered(),
                        below.levels() + 1 == levels,
                        levels == depth.levels(),
                        it.seq() == all,
                        all.unref().to_set() == values@,
                        forall|at: int| 0 <= at < it.index@ ==> has_type(*all[at], **item, below.levels()),
                ~*/
                {
                    /*~ proof { assert(*all[it.index@ as int] == *value); } ~*/
                    if !value.conforms_to(item, below.child())? {
                        /*~ proof { assert(all.unref()[it.index@ as int] == *value); assert(all.unref().contains(*value)); assert(all.unref().to_set().contains(*value)); } ~*/
                        /*~
                        proof {
                            assert(all.unref().to_set().contains(*value));
                            assert(values@.contains(*value));
                            assert(!has_type(*value, **item, (levels - 1) as nat));
                            if has_type(*self, *expected, levels) {
                                lemma_a_set_holds_its_type(*self, *expected, levels, *value);
                            }
                        }
                        ~*/
                        return Ok(false);
                    }
                }
                /*~
                proof {
                    assert forall|one: Value| #[trigger] values@.contains(one) implies has_type(one, **item, below.levels()) by {
                        assert(all.unref().to_set().contains(one));
                        assert(all.unref().contains(one));
                        let at = choose|at: int| 0 <= at < all.unref().len() && all.unref()[at] == one;
                        assert(*all[at] == one);
                    }
                }
                ~*/
                Ok(true)
            }
            Type::Map(key_type, value_type) => {
                let Value::Map(entries) = self else {
                    return Ok(false);
                };
                let walk = entries.iter();
                /*~ let ghost all = walk.remaining(); ~*/
                for (key, value) in /*~ it: ~*/ walk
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
                        it.seq() == all,
                        forall|at: int| 0 <= at < all.len()
                            ==> entries@.contains_key(*all[at].0) && entries@[*all[at].0] == *all[at].1,
                        forall|key: Value| #[trigger] entries@.contains_key(key) ==> all.contains((&key, &entries@[key])),
                        forall|at: int| 0 <= at < it.index@ ==> {
                            &&& has_type(*all[at].0, **key_type, below.levels())
                            &&& has_type(*all[at].1, **value_type, below.levels())
                        },
                ~*/
                {
                    /*~ proof { assert(*all[it.index@ as int].0 == *key && *all[it.index@ as int].1 == *value); } ~*/
                    if !key.conforms_to(key_type, below.child())? || !value.conforms_to(value_type, below.child())? {
                        /*~
                        proof {
                            assert(entries@.contains_key(*key));
                            assert(entries@[*key] == *value);
                            assert(!has_type(*key, **key_type, (levels - 1) as nat) || !has_type(*value, **value_type, (levels - 1) as nat));
                            if has_type(*self, *expected, levels) {
                                lemma_a_map_holds_its_type(*self, *expected, levels, *key);
                            }
                        }
                        ~*/
                        return Ok(false);
                    }
                }
                /*~
                proof {
                    assert forall|key: Value| #[trigger] entries@.contains_key(key) implies {
                        &&& has_type(key, **key_type, below.levels())
                        &&& has_type(entries@[key], **value_type, below.levels())
                    } by {
                        let at = choose|at: int| 0 <= at < all.len() && all[at] == (&key, &entries@[key]);
                        assert(*all[at].0 == key);
                    }
                }
                ~*/
                Ok(true)
            }
            Type::Sum(variants) => {
                let Value::Sum { variant, payload } = self else {
                    return Ok(false);
                };
                match (variants.get(variant), payload) {
                    (Some(None), None) => Ok(true),
                    (Some(Some(payload_type)), Some(value)) => value.conforms_to(payload_type, below.child()),
                    (None, _) | (Some(None), Some(_)) | (Some(Some(_)), None) => Ok(false),
                }
            }
        }
    }
}

/*~ } ~*/
