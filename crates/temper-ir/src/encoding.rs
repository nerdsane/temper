//! The IR's one canonical, versioned byte encoding (S-IR-03).
//!
//! A type joins the encoding by implementing `Canonical`. What each `//@` line says is proved by Verus
//! over this very file: `checks/47-ir-encoding-proof` makes those lines real and runs the verifier,
//! and a plain build reads them as comments, so the code that is proved is the code that ships.
//!
//! The forms: a `u8` is itself; a `u64` is eight bytes, highest first; bytes are their count as a `u64`,
//! then the bytes; and a kind's fields follow one another in the order its type declares them. Each
//! value has one form, and `from_ir_bytes` refuses any other.
//!
//! No impl here calls another through a type parameter, since a recursive function must take the typed
//! depth limit (C-03). A recursive value's impl keeps its recursion in a function of its own that does.

extern crate alloc;

use alloc::vec::Vec;

use crate::errors::InputError;
//@ use vstd::prelude::*;

//@ verus! {

//@ #[verifier::external_type_specification]
//@ pub struct ExInputError(InputError);
//@ #[verifier::external_type_specification]
//@ pub struct ExLimitReached(crate::errors::LimitReached);
//@ #[verifier::external_type_specification]
//@ pub struct ExUnit(crate::limits::Unit);

/// A version of this encoding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IrVersion(pub u64);

/// The version of this encoding, the first thing in every `IrBytes`, so inside every hash taken over
/// them. It also versions the Temper library for Quint that ships with the kernel, so that library
/// can't change outside a bundle's hash.
pub const IR_VERSION: IrVersion = IrVersion(1);

//@ /// `bytes` sit in `input` from `at` on, whatever comes after them.
//@ pub open spec fn holds_at(input: Seq<u8>, at: int, bytes: Seq<u8>) -> bool {
//@     at + bytes.len() <= input.len() && input.subrange(at, at + bytes.len()) == bytes
//@ }

//@ /// The form of a `u64`.
//@ pub open spec fn highest_first(value: u64) -> Seq<u8> {
//@     seq![
//@         (value >> 56u64) as u8, (value >> 48u64) as u8, (value >> 40u64) as u8, (value >> 32u64) as u8,
//@         (value >> 24u64) as u8, (value >> 16u64) as u8, (value >> 8u64) as u8, value as u8,
//@     ]
//@ }

//@ /// What holds at `at` as two parts in a row holds there part by part.
//@ pub proof fn lemma_holds_at_both(input: Seq<u8>, at: int, first: Seq<u8>, second: Seq<u8>)
//@     requires 0 <= at, holds_at(input, at, first + second),
//@     ensures holds_at(input, at, first), holds_at(input, at + first.len(), second),
//@ {
//@     let whole = input.subrange(at, at + first.len() + second.len());
//@     assert(whole == first + second);
//@     assert(input.subrange(at, at + first.len()) =~= whole.subrange(0, first.len() as int));
//@     assert((first + second).subrange(0, first.len() as int) =~= first);
//@     assert(input.subrange(at + first.len(), at + first.len() + second.len())
//@         =~= whole.subrange(first.len() as int, whole.len() as int));
//@     assert((first + second).subrange(first.len() as int, whole.len() as int) =~= second);
//@ }

//@ /// Two ranges in a row of `input` are the one range they make.
//@ pub proof fn lemma_subrange_join(input: Seq<u8>, from: int, middle: int, to: int)
//@     requires 0 <= from <= middle <= to <= input.len(),
//@     ensures input.subrange(from, to) == input.subrange(from, middle) + input.subrange(middle, to),
//@ {
//@     assert(input.subrange(from, to) =~= input.subrange(from, middle) + input.subrange(middle, to));
//@ }

/// A type with one canonical byte form.
pub trait Canonical: Sized {
    //@ /// The one form of this value.
    //@ spec fn encoded(&self) -> Seq<u8>;
    //@ /// What the type's own constructors can build. Nothing else is an IR value.
    //@ spec fn is_value(&self) -> bool;
    //@ /// These are one value: every field of the type is the same in both. This is not `==`, since
    //@ /// Verus can't prove that of two `Vec`s from what they hold.
    //@ spec fn same(&self, other: &Self) -> bool;

    /// Appends this value's one form.
    fn encode(&self, out: &mut Vec<u8>)
    //@ ensures final(out)@ == old(out)@ + self.encoded(),
    ;

    /// Reads the value whose form starts at `at`, and says where it ends.
    #[rustfmt::skip] // rustfmt would drop the comment that names the result.
    fn decode(input: &[u8], at: usize) -> /*@ (result: @*/ Result<(Self, usize), InputError> /*@ ) @*/
    //@ requires at <= input@.len() <= usize::MAX,
    //@ ensures
    //@     // What it accepts is a value, and the bytes it read are exactly that value's form.
    //@     result matches Ok((value, next)) ==> at < next <= input@.len() && value.is_value()
    //@         && input@.subrange(at as int, next as int) == value.encoded(),
    //@     // A value's form gives back that value, wherever it sits.
    //@     forall|value: Self| value.is_value() && #[trigger] holds_at(input@, at as int, value.encoded())
    //@         ==> (result matches Ok((found, next)) && found.same(&value) && next == at + value.encoded().len()),
    ;
}

/// The byte at `at`, and where the next one is.
#[rustfmt::skip] // rustfmt would drop the comment that names the result.
pub(crate) fn read_byte(input: &[u8], at: usize) -> /*@ (result: @*/ Result<(u8, usize), InputError> /*@ ) @*/
//@ requires input@.len() <= usize::MAX,
//@ ensures
//@     result matches Ok((byte, next)) ==> at < input@.len() && byte == input@[at as int] && next == at + 1,
//@     at < input@.len() ==> result is Ok,
{
    match (input.get(at), at.checked_add(1)) {
        (Some(byte), Some(next)) => Ok((*byte, next)),
        _ => Err(InputError::Malformed { reading: "a byte" }),
    }
}

/// A value's lowest byte, which is how the form of a `u64` is cut up.
#[rustfmt::skip] // rustfmt would drop the comment that names the result.
fn lowest_byte(value: u64) -> /*@ (result: @*/ u8 /*@ ) @*/
//@ ensures result == value as u8,
{
    //@ assert(value & 0xffu64 <= 0xffu64 && (value & 0xffu64) as u8 == value as u8) by (bit_vector);
    let Ok(byte) = u8::try_from(value & 0xff) else { return 0 };
    byte
}

impl Canonical for u8 {
    //@ open spec fn encoded(&self) -> Seq<u8> { seq![*self] }
    //@ open spec fn is_value(&self) -> bool { true }
    //@ open spec fn same(&self, other: &Self) -> bool { *self == *other }

    fn encode(&self, out: &mut Vec<u8>) {
        out.push(*self);
        //@ assert(final(out)@ =~= old(out)@ + self.encoded());
    }

    fn decode(input: &[u8], at: usize) -> Result<(Self, usize), InputError> {
        let (byte, next) = read_byte(input, at)?;
        //@ proof {
        //@     assert(input@.subrange(at as int, next as int) =~= seq![byte]);
        //@     assert forall|value: u8| #[trigger] holds_at(input@, at as int, value.encoded())
        //@         implies value == byte by {
        //@         assert(input@.subrange(at as int, next as int)[0] == value);
        //@     }
        //@ }
        Ok((byte, next))
    }
}

impl Canonical for u64 {
    //@ open spec fn encoded(&self) -> Seq<u8> { highest_first(*self) }
    //@ open spec fn is_value(&self) -> bool { true }
    //@ open spec fn same(&self, other: &Self) -> bool { *self == *other }

    fn encode(&self, out: &mut Vec<u8>) {
        let value = *self;
        out.push(lowest_byte(value >> 56));
        out.push(lowest_byte(value >> 48));
        out.push(lowest_byte(value >> 40));
        out.push(lowest_byte(value >> 32));
        out.push(lowest_byte(value >> 24));
        out.push(lowest_byte(value >> 16));
        out.push(lowest_byte(value >> 8));
        out.push(lowest_byte(value));
        //@ assert(final(out)@ =~= old(out)@ + self.encoded());
    }

    fn decode(input: &[u8], at: usize) -> Result<(Self, usize), InputError> {
        let (b0, next) = read_byte(input, at)?;
        let (b1, next) = read_byte(input, next)?;
        let (b2, next) = read_byte(input, next)?;
        let (b3, next) = read_byte(input, next)?;
        let (b4, next) = read_byte(input, next)?;
        let (b5, next) = read_byte(input, next)?;
        let (b6, next) = read_byte(input, next)?;
        let (b7, next) = read_byte(input, next)?;
        let value = (u64::from(b0) << 56)
            | (u64::from(b1) << 48)
            | (u64::from(b2) << 40)
            | (u64::from(b3) << 32)
            | (u64::from(b4) << 24)
            | (u64::from(b5) << 16)
            | (u64::from(b6) << 8)
            | u64::from(b7);
        //@ proof {
        //@     assert(highest_first(value) =~= seq![b0, b1, b2, b3, b4, b5, b6, b7]) by {
        //@         assert((value >> 56u64) as u8 == b0 && (value >> 48u64) as u8 == b1
        //@             && (value >> 40u64) as u8 == b2 && (value >> 32u64) as u8 == b3
        //@             && (value >> 24u64) as u8 == b4 && (value >> 16u64) as u8 == b5
        //@             && (value >> 8u64) as u8 == b6 && value as u8 == b7) by (bit_vector)
        //@             requires value == ((b0 as u64) << 56u64) | ((b1 as u64) << 48u64) | ((b2 as u64) << 40u64)
        //@                 | ((b3 as u64) << 32u64) | ((b4 as u64) << 24u64) | ((b5 as u64) << 16u64)
        //@                 | ((b6 as u64) << 8u64) | (b7 as u64);
        //@     }
        //@     assert forall|other: u64| #[trigger] holds_at(input@, at as int, other.encoded())
        //@         implies other == value by {
        //@         let form = input@.subrange(at as int, at + 8);
        //@         assert(form == highest_first(other));
        //@         assert(form =~= seq![b0, b1, b2, b3, b4, b5, b6, b7]);
        //@         let (c0, c1, c2, c3, c4, c5, c6, c7) = (form[0], form[1], form[2], form[3], form[4], form[5], form[6], form[7]);
        //@         assert(other == ((c0 as u64) << 56u64) | ((c1 as u64) << 48u64) | ((c2 as u64) << 40u64)
        //@             | ((c3 as u64) << 32u64) | ((c4 as u64) << 24u64) | ((c5 as u64) << 16u64)
        //@             | ((c6 as u64) << 8u64) | (c7 as u64)) by (bit_vector)
        //@             requires c0 == (other >> 56u64) as u8, c1 == (other >> 48u64) as u8,
        //@                 c2 == (other >> 40u64) as u8, c3 == (other >> 32u64) as u8,
        //@                 c4 == (other >> 24u64) as u8, c5 == (other >> 16u64) as u8,
        //@                 c6 == (other >> 8u64) as u8, c7 == other as u8;
        //@     }
        //@     assert(input@.subrange(at as int, next as int) =~= seq![b0, b1, b2, b3, b4, b5, b6, b7]);
        //@ }
        Ok((value, next))
    }
}

impl Canonical for Vec<u8> {
    //@ open spec fn encoded(&self) -> Seq<u8> { highest_first(self@.len() as u64) + self@ }
    //@ open spec fn is_value(&self) -> bool { true }
    //@ open spec fn same(&self, other: &Self) -> bool { self@ == other@ }

    fn encode(&self, out: &mut Vec<u8>) {
        // A `usize` is at most 64 bits on every target Rust has, so this `else` never runs: the proof says so.
        let Ok(count) = u64::try_from(self.len()) else { return };
        count.encode(out);
        out.extend_from_slice(self.as_slice());
        //@ assert(final(out)@ =~= old(out)@ + self.encoded());
    }

    fn decode(input: &[u8], at: usize) -> Result<(Self, usize), InputError> {
        //@ proof {
        //@     assert forall|value: Vec<u8>| #[trigger] holds_at(input@, at as int, value.encoded())
        //@         implies holds_at(input@, at as int, (value@.len() as u64).encoded()) by {
        //@         lemma_holds_at_both(input@, at as int, (value@.len() as u64).encoded(), value@);
        //@     }
        //@ }
        let (count, mut next) = u64::decode(input, at)?;
        //@ assert(highest_first(count).len() == 8);
        //@ let ghost start = next;
        let mut bytes = Vec::new();
        let mut done: u64 = 0;
        while done < count
        //@ invariant
        //@     at + 8 == start,
        //@     input@.len() <= usize::MAX,
        //@     done <= count,
        //@     next == start + done,
        //@     next <= input@.len(),
        //@     bytes@ == input@.subrange(start as int, next as int),
        //@     input@.subrange(at as int, start as int) == highest_first(count),
        //@     forall|value: Vec<u8>| #[trigger] holds_at(input@, at as int, value.encoded())
        //@         ==> value@.len() == count,
        //@ decreases count - done,
        {
            let (byte, after) = read_byte(input, next)?;
            //@ assert(input@.subrange(start as int, after as int)
            //@     =~= input@.subrange(start as int, next as int).push(byte));
            bytes.push(byte);
            next = after;
            done = done.saturating_add(1);
        }
        //@ proof {
        //@     lemma_subrange_join(input@, at as int, start as int, next as int);
        //@     assert forall|value: Vec<u8>| #[trigger] holds_at(input@, at as int, value.encoded())
        //@         implies bytes.same(&value) by {
        //@         lemma_holds_at_both(input@, at as int, (value@.len() as u64).encoded(), value@);
        //@         assert(value@ =~= bytes@);
        //@     }
        //@ }
        Ok((bytes, next))
    }
}

/// A value's whole canonical form: the version, then the value. What a content hash takes, so that the
/// version is inside every hash.
#[derive(Debug, PartialEq, Eq)]
pub struct IrBytes {
    bytes: Vec<u8>,
}

impl IrBytes {
    //@ pub closed spec fn view(&self) -> Seq<u8> { self.bytes@ }

    /// The bytes themselves.
    #[rustfmt::skip] // rustfmt would drop the comment that names the result.
    pub fn as_slice(&self) -> /*@ (result: @*/ &[u8] /*@ ) @*/
    //@ ensures result@ == self.view(),
    {
        self.bytes.as_slice()
    }
}

/// A value's whole canonical form.
#[rustfmt::skip] // rustfmt would drop the comment that names the result.
pub fn to_ir_bytes<T: Canonical>(value: &T) -> /*@ (result: @*/ IrBytes /*@ ) @*/
//@ ensures result.view() == highest_first(IR_VERSION.0) + value.encoded(),
{
    let mut bytes = Vec::new();
    IR_VERSION.0.encode(&mut bytes);
    value.encode(&mut bytes);
    //@ assert(bytes@ =~= highest_first(IR_VERSION.0) + value.encoded());
    IrBytes { bytes }
}

/// The value these bytes are the canonical form of, in this version. Any other bytes are refused:
/// another version, a form no value has, or anything left over after the value.
#[rustfmt::skip] // rustfmt would drop the comment that names the result.
pub fn from_ir_bytes<T: Canonical>(bytes: &[u8]) -> /*@ (result: @*/ Result<T, InputError> /*@ ) @*/
//@ ensures
//@     result matches Ok(value) ==> value.is_value() && bytes@ == highest_first(IR_VERSION.0) + value.encoded(),
//@     forall|value: T| value.is_value() && bytes@ == highest_first(IR_VERSION.0) + #[trigger] value.encoded()
//@         ==> (result matches Ok(found) && found.same(&value)),
{
    let length = bytes.len();
    //@ proof {
    //@     assert forall|value: T| bytes@ == highest_first(IR_VERSION.0) + #[trigger] value.encoded()
    //@         implies holds_at(bytes@, 0, IR_VERSION.0.encoded()) && holds_at(bytes@, 8, value.encoded()) by {
    //@         assert(bytes@.subrange(0, (highest_first(IR_VERSION.0) + value.encoded()).len() as int) =~= bytes@);
    //@         lemma_holds_at_both(bytes@, 0, highest_first(IR_VERSION.0), value.encoded());
    //@     }
    //@ }
    let (version, at) = u64::decode(bytes, 0)?;
    if version != IR_VERSION.0 {
        return Err(InputError::Malformed { reading: "the encoding's version" });
    }
    //@ assert(highest_first(version).len() == 8);
    let (value, next) = T::decode(bytes, at)?;
    if next != length {
        return Err(InputError::Malformed { reading: "bytes past the value" });
    }
    //@ proof {
    //@     lemma_subrange_join(bytes@, 0, at as int, next as int);
    //@     assert(bytes@.subrange(0, next as int) =~= bytes@);
    //@ }
    Ok(value)
}

//@ } // verus!
