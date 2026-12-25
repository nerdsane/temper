//! The IR's one canonical, versioned byte encoding (S-IR-03).
//!
//! A type joins the encoding by implementing `Canonical`. What each `//@` line says is proved by Verus
//! over this very file: `checks/47-ir-encoding-proof` turns those lines into code and runs the verifier,
//! and a plain build reads them as comments, so the code that is proved is the code that ships.
//!
//! The forms of version 1: a `u8` is itself, a `u16` two bytes and a `u64` eight, highest first; a bool
//! is 0 or 1; bytes and text are their count as a `u64`, then the bytes; a list is its count, then its
//! items; an option is 0, or 1 and its value; a map or a set holds its keys in ascending order of their
//! forms, each once; a kind's fields follow one another in the order its type declares them; and a sum
//! is its variant's tag, then that variant's fields. Each value has one form, and `from_ir_bytes` refuses
//! any other. `checks/47-ir-encoding-proof` states these forms again where no plant can reach them, so
//! changing one means changing `IR_VERSION`.
//!
//! Every recursive function in kernel code takes the typed depth limit (C-03), and a call through a type
//! parameter can reach every impl, so `encode` and `decode` take one and each kind spends a level. A
//! value nested past the levels it is given is no IR value: encoding it is a typed refusal, so it never
//! gets a hash. A recursive type can't go through `Vec<T>` or `Option<T>`, since Verus refuses that cycle,
//! so its own functions, which do, hold its lists and options.

extern crate alloc;

mod before;
pub(crate) mod expr;
pub(crate) mod fields;
mod kinds;
pub(crate) mod values;

use alloc::vec::Vec;

use crate::errors::{InputError, LimitReached};
use crate::kinds::App;
use crate::limits::{DepthLeft, IR_ENCODING_VERSION};
//@ use vstd::prelude::*;

//@ verus! {

/// A version of this encoding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IrVersion(pub u64);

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

//@ /// The form of some bytes: how many, then the bytes.
//@ pub open spec fn counted(bytes: Seq<u8>) -> Seq<u8> {
//@     highest_first(bytes.len() as u64) + bytes
//@ }

//@ /// The parts one after another.
//@ pub open spec fn joined(parts: Seq<Seq<u8>>) -> Seq<u8>
//@     decreases parts.len(),
//@ {
//@     if parts.len() == 0 { seq![] } else { joined(parts.drop_last()) + parts.last() }
//@ }

//@ /// Compares two forms from byte `from` on: the first byte that differs decides, and an end comes first.
//@ pub open spec fn less_from(one: Seq<u8>, two: Seq<u8>, from: int) -> bool
//@     decreases one.len() - from,
//@ {
//@     if from >= one.len() {
//@         from < two.len()
//@     } else if from >= two.len() {
//@         false
//@     } else if one[from] != two[from] {
//@         one[from] < two[from]
//@     } else {
//@         less_from(one, two, from + 1)
//@     }
//@ }

//@ /// The order a set's items and a map's keys keep: of their forms, so it needs nothing of their type.
//@ pub open spec fn form_less(one: Seq<u8>, two: Seq<u8>) -> bool {
//@     less_from(one, two, 0)
//@ }

//@ /// What holds at `at` as two parts in a row holds there part by part.
//@ pub broadcast proof fn lemma_holds_at_both(input: Seq<u8>, at: int, first: Seq<u8>, second: Seq<u8>)
//@     requires 0 <= at, #[trigger] holds_at(input, at, first + second),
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

//@ /// A one-byte form at `at` is the byte there.
//@ pub broadcast proof fn lemma_holds_at_tag(input: Seq<u8>, at: int, tag: u8)
//@     requires 0 <= at, #[trigger] holds_at(input, at, seq![tag]),
//@     ensures at < input.len(), input[at] == tag,
//@ {
//@     assert(input.subrange(at, at + 1)[0] == input[at]);
//@     assert(seq![tag][0] == tag);
//@ }

//@ /// Two ranges in a row of `input` are the one range they make.
//@ pub proof fn lemma_subrange_join(input: Seq<u8>, from: int, middle: int, to: int)
//@     requires 0 <= from <= middle <= to <= input.len(),
//@     ensures input.subrange(from, to) == input.subrange(from, middle) + input.subrange(middle, to),
//@ {
//@     assert(input.subrange(from, to) =~= input.subrange(from, middle) + input.subrange(middle, to));
//@ }

//@ /// The byte at `at` is the one-byte form there.
//@ pub proof fn lemma_byte_form(input: Seq<u8>, at: int)
//@     requires 0 <= at < input.len(),
//@     ensures input.subrange(at, at + 1) == seq![input[at]],
//@ {
//@     assert(input.subrange(at, at + 1) =~= seq![input[at]]);
//@ }

//@ /// A range of `input` that starts with a byte and goes on with `rest` is that byte, then `rest`.
//@ pub proof fn lemma_tagged(input: Seq<u8>, at: int, next: int, to: int, rest: Seq<u8>)
//@     requires 0 <= at, next == at + 1, next <= to <= input.len(), input.subrange(next, to) == rest,
//@     ensures input.subrange(at, to) == seq![input[at]] + rest,
//@ {
//@     lemma_subrange_join(input, at, next, to);
//@     lemma_byte_form(input, at);
//@ }

//@ /// The joined first `i + 1` parts are the joined first `i`, and then part `i`.
//@ pub proof fn lemma_joined_step(parts: Seq<Seq<u8>>, i: int)
//@     requires 0 <= i < parts.len(),
//@     ensures joined(parts.take(i + 1)) == joined(parts.take(i)) + parts[i],
//@ {
//@     assert(parts.take(i + 1).drop_last() =~= parts.take(i));
//@ }

//@ /// What is joined holds part by part, each after the parts before it.
//@ pub proof fn lemma_part_holds(input: Seq<u8>, at: int, parts: Seq<Seq<u8>>, i: int)
//@     requires 0 <= at, 0 <= i < parts.len(), holds_at(input, at, joined(parts)),
//@     ensures holds_at(input, at + joined(parts.take(i)).len(), parts[i]),
//@     decreases parts.len(),
//@ {
//@     lemma_holds_at_both(input, at, joined(parts.drop_last()), parts.last());
//@     if i == parts.len() - 1 {
//@         assert(parts.take(i) =~= parts.drop_last());
//@     } else {
//@         lemma_part_holds(input, at, parts.drop_last(), i);
//@         assert(parts.drop_last().take(i) =~= parts.take(i));
//@     }
//@ }

/// Says a refused level as the error `encode` and `decode` give.
pub(crate) fn spent<T>(reached: Result<T, LimitReached>) -> Result<T, InputError>
//@ ensures
//@     reached is Ok <==> result is Ok,
//@     reached matches Ok(found) ==> result matches Ok(given) && given == found,
{
    match reached {
        Ok(found) => Ok(found),
        Err(reached) => Err(InputError::Limit(reached)),
    }
}

/// A type with one canonical byte form.
pub trait Canonical: Sized {
    //@ /// The one form of this value.
    //@ spec fn encoded(&self) -> Seq<u8>;
    //@ /// What the type's own constructors can build, nested within `levels`. Nothing else is an IR value.
    //@ spec fn is_value(&self, levels: nat) -> bool;
    //@ /// These are one value: every field of the type is the same in both. This is not `==`, since
    //@ /// Verus can't prove that of two `Vec`s from what they hold.
    //@ spec fn same_as(&self, other: &Self) -> bool;

    /// Appends this value's one form, or refuses a value nested past `depth`.
    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError>
//@ ensures
    //@     self.is_value(depth.left()) ==> result is Ok,
    //@     result is Ok ==> final(out)@ == old(out)@ + self.encoded(),
    ;

    /// Reads the value whose form starts at `at`, and says where it ends.
    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError>
//@ requires at <= input@.len() <= usize::MAX,
    //@ ensures
    //@     // What it accepts is a value, and the bytes it read are exactly that value's form.
    //@     result matches Ok((value, next)) ==> at < next <= input@.len() && value.is_value(depth.left())
    //@         && input@.subrange(at as int, next as int) == value.encoded(),
    //@     // A value's form gives back that value, wherever it sits.
    //@     forall|value: Self| value.is_value(depth.left()) && #[trigger] holds_at(input@, at as int, value.encoded())
    //@         ==> (result matches Ok((found, next)) && found.same_as(&value) && next == at + value.encoded().len()),
    ;
}

/// The byte at `at`, and where the next one is.
pub(crate) fn read_byte(input: &[u8], at: usize) -> Result<(u8, usize), InputError>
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

/// An enum whose one form is one byte, the byte this says each variant writes as. [`FromTag`] reads it back, and
/// [`encode_tag`] and [`decode_tag`] are the one encoder every such enum's form goes through, as its one `Canonical`.
pub trait Tag: Sized + Copy {
    //@ /// The byte this variant writes as.
    //@ spec fn tag_of(self) -> u8;

    /// The byte this variant writes as.
    fn tag(self) -> u8
//@ ensures result == self.tag_of(),
    ;
}

/// An enum read back from the byte [`Tag`] says each variant writes as.
pub trait FromTag: Tag {
    /// What a byte no variant writes as is refused as a malformed reading of.
    const READING: &'static str;

    /// The variant this byte names, if one does.
    fn of_tag(tag: u8) -> Option<Self>
//@ ensures
    //@     result matches Some(value) ==> value.tag_of() == tag,
    //@     forall|value: Self| #[trigger] value.tag_of() == tag ==> result == Some(value),
    ;
}

/// Appends the one byte this value writes as.
pub(crate) fn encode_tag<T: Tag>(value: T, out: &mut Vec<u8>)
//@ ensures final(out)@ == old(out)@ + seq![value.tag_of()],
{
    out.push(value.tag());
    //@ assert(final(out)@ =~= old(out)@ + seq![value.tag_of()]);
}

/// Reads the value whose byte is at `at`, and says where it ends. A byte no variant writes as is refused as a malformed
/// `reading`.
pub(crate) fn decode_tag<T: FromTag>(input: &[u8], at: usize, reading: &'static str) -> Result<(T, usize), InputError>
//@ requires at <= input@.len() <= usize::MAX,
//@ ensures
//@     result matches Ok((value, next)) ==> next == at + 1 && next <= input@.len()
//@         && input@.subrange(at as int, next as int) == seq![value.tag_of()],
//@     forall|value: T| #[trigger] holds_at(input@, at as int, seq![value.tag_of()])
//@         ==> (result matches Ok((found, next)) && found == value && next == at + 1),
{
    //@ broadcast use lemma_holds_at_tag;
    let (tag, next) = read_byte(input, at)?;
    //@ proof { lemma_byte_form(input@, at as int); }
    match T::of_tag(tag) {
        Some(value) => Ok((value, next)),
        None => Err(InputError::Malformed { reading }),
    }
}

/// Appends a value's lowest byte, which is how the form of a `u64` is cut up.
fn push_lowest_byte(value: u64, out: &mut Vec<u8>)
//@ ensures final(out)@ == old(out)@.push(value as u8),
{
    //@ assert(value & 0xffu64 <= 0xffu64 && (value & 0xffu64) as u8 == value as u8) by (bit_vector);
    if let Ok(byte) = u8::try_from(value & 0xff) {
        out.push(byte);
    }
}

/// Appends a `u64`'s form.
pub fn write_u64(value: u64, out: &mut Vec<u8>)
//@ ensures final(out)@ == old(out)@ + highest_first(value),
{
    push_lowest_byte(value >> 56, out);
    push_lowest_byte(value >> 48, out);
    push_lowest_byte(value >> 40, out);
    push_lowest_byte(value >> 32, out);
    push_lowest_byte(value >> 24, out);
    push_lowest_byte(value >> 16, out);
    push_lowest_byte(value >> 8, out);
    push_lowest_byte(value, out);
    //@ assert(final(out)@ =~= old(out)@ + highest_first(value));
}

/// Appends a list's count. A `usize` is at most 64 bits on every target Rust has, so this does not skip it:
/// the proof says so.
pub(crate) fn write_count(length: usize, out: &mut Vec<u8>)
//@ ensures final(out)@ == old(out)@ + highest_first(length as u64),
{
    if let Ok(count) = u64::try_from(length) {
        write_u64(count, out);
    }
}

/// Reads a `u64`'s form.
pub(crate) fn read_u64(input: &[u8], at: usize) -> Result<(u64, usize), InputError>
//@ requires at <= input@.len() <= usize::MAX,
//@ ensures
//@     result matches Ok((value, next)) ==> next == at + 8 && next <= input@.len()
//@         && input@.subrange(at as int, next as int) == highest_first(value),
//@     forall|other: u64| #[trigger] holds_at(input@, at as int, highest_first(other))
//@         ==> (result matches Ok((found, next)) && found == other && next == at + 8),
{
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
    //@     assert forall|other: u64| #[trigger] holds_at(input@, at as int, highest_first(other))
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

/// Appends some bytes' form.
pub(crate) fn write_bytes(bytes: &[u8], out: &mut Vec<u8>)
//@ ensures final(out)@ == old(out)@ + counted(bytes@),
{
    write_count(bytes.len(), out);
    out.extend_from_slice(bytes);
    //@ assert(final(out)@ =~= old(out)@ + counted(bytes@));
}

/// Reads some bytes' form.
pub(crate) fn read_bytes(input: &[u8], at: usize) -> Result<(Vec<u8>, usize), InputError>
//@ requires at <= input@.len() <= usize::MAX,
//@ ensures
//@     result matches Ok((bytes, next)) ==> at < next <= input@.len()
//@         && input@.subrange(at as int, next as int) == counted(bytes@),
//@     forall|bytes: Seq<u8>| #[trigger] holds_at(input@, at as int, counted(bytes))
//@         ==> (result matches Ok((found, next)) && found@ == bytes && next == at + counted(bytes).len()),
{
    let (taken, next) = read_byte_slice(input, at)?;
    let mut bytes = Vec::new();
    bytes.extend_from_slice(taken);
    Ok((bytes, next))
}

/// Reads some bytes' form, as the part of the input that holds them, so a reader that keeps them its own way copies
/// them once.
pub(crate) fn read_byte_slice(input: &[u8], at: usize) -> Result<(&[u8], usize), InputError>
//@ requires at <= input@.len() <= usize::MAX,
//@ ensures
//@     result matches Ok((bytes, next)) ==> at < next <= input@.len()
//@         && input@.subrange(at as int, next as int) == counted(bytes@),
//@     forall|bytes: Seq<u8>| #[trigger] holds_at(input@, at as int, counted(bytes))
//@         ==> (result matches Ok((found, next)) && found@ == bytes && next == at + counted(bytes).len()),
{
    //@ proof {
    //@     assert forall|bytes: Seq<u8>| #[trigger] holds_at(input@, at as int, counted(bytes))
    //@         implies holds_at(input@, at as int, highest_first(bytes.len() as u64)) by {
    //@         lemma_holds_at_both(input@, at as int, highest_first(bytes.len() as u64), bytes);
    //@     }
    //@ }
    let (count, start) = read_u64(input, at)?;
    // The bytes are taken in one go, once the input is known to hold them all, so a count past the end allocates
    // nothing: it is refused as running out of bytes, as reading them one at a time refused it.
    let found = match (input.split_at_checked(start), usize::try_from(count)) {
        (Some((_, rest)), Ok(size)) => match (rest.split_at_checked(size), start.checked_add(size)) {
            (Some((taken, _)), Some(next)) => Some((taken, next)),
            _ => None,
        },
        _ => None,
    };
    let (taken, next) = match found {
        Some(found) => found,
        None => return Err(InputError::Malformed { reading: "a byte" }),
    };
    //@ proof {
    //@     lemma_subrange_join(input@, at as int, start as int, next as int);
    //@     assert forall|other: Seq<u8>| #[trigger] holds_at(input@, at as int, counted(other))
    //@         implies taken@ == other by {
    //@         lemma_holds_at_both(input@, at as int, highest_first(other.len() as u64), other);
    //@         assert(other =~= taken@);
    //@     }
    //@ }
    Ok((taken, next))
}

/// An empty list with room for `count` items, as far as the input left after `next` could hold that many: every item's
/// form takes a byte at least, so a count past the end reserves no more items than there are bytes left, and a list
/// read whole grows once instead of doubling through every size below its own.
pub(crate) fn reserved<T>(count: u64, input: &[u8], next: usize) -> Vec<T>
//@ ensures result@.len() == 0,
{
    let left = match input.split_at_checked(next) {
        Some((_, rest)) => rest.len(),
        None => 0,
    };
    let room = match usize::try_from(count) {
        Ok(count) if count < left => count,
        _ => left,
    };
    Vec::with_capacity(room)
}

/// Refuses a key whose form does not come after the last one's.
pub(crate) fn key_follows(
    input: &[u8],
    (key_from, key_to): (usize, usize),
    (next, after_key): (usize, usize),
    done: u64,
    reading: &'static str,
) -> Result<(), InputError>
//@ requires key_from <= key_to <= input@.len(), next <= after_key <= input@.len(), input@.len() <= usize::MAX,
//@ ensures
//@     result is Ok <==> (done > 0 ==> form_less(input@.subrange(key_from as int, key_to as int),
//@         input@.subrange(next as int, after_key as int))),
{
    if done > 0 && !forms_ascend(input, key_from, key_to, next, after_key) {
        return Err(InputError::Malformed { reading });
    }
    Ok(())
}

/// Is `one`'s form before `two`'s, in the order a set's items and a map's keys keep?
pub(crate) fn forms_ascend(input: &[u8], one_from: usize, one_to: usize, two_from: usize, two_to: usize) -> bool
//@ requires one_from <= one_to <= input@.len(), two_from <= two_to <= input@.len(), input@.len() <= usize::MAX,
//@ ensures
//@     result == form_less(input@.subrange(one_from as int, one_to as int),
//@         input@.subrange(two_from as int, two_to as int)),
{
    //@ let ghost one = input@.subrange(one_from as int, one_to as int);
    //@ let ghost two = input@.subrange(two_from as int, two_to as int);
    let (mut one_at, mut two_at) = (one_from, two_from);
    loop
    //@ invariant
    //@     one_from <= one_at <= one_to <= input@.len(), two_from <= two_at <= two_to <= input@.len(),
    //@     one == input@.subrange(one_from as int, one_to as int),
    //@     two == input@.subrange(two_from as int, two_to as int),
    //@     one_at - one_from == two_at - two_from,
    //@     input@.len() <= usize::MAX,
    //@     form_less(one, two) == less_from(one, two, one_at - one_from),
    //@ decreases one_to - one_at,
    {
        if one_at == one_to {
            return two_at != two_to;
        }
        if two_at == two_to {
            return false;
        }
        match (input.get(one_at), input.get(two_at)) {
            (Some(first), Some(second)) => {
                if *first != *second {
                    return *first < *second;
                }
            }
            _ => return false,
        }
        one_at = one_at.saturating_add(1);
        two_at = two_at.saturating_add(1);
    }
}

/*~ verus! { ~*/

// What is text, for the core's proof (checks/49-core-proofs), in the same words as the encoding's own proof above:
// each `/*~` clause here says what the `//@` one beside it says.

//@ /// May this byte go on a character?
//@ pub open spec fn goes_on(byte: u8) -> bool {
//@     0x80 <= byte <= 0xbf
//@ }

//@ /// How long the UTF-8 character at `at` is, or 0 if none starts there (RFC 3629, section 4).
//@ pub open spec fn character_at(text: Seq<u8>, at: int) -> int {
//@     let left = text.len() - at;
//@     if left <= 0 {
//@         0
//@     } else {
//@         let first = text[at];
//@         if first <= 0x7f {
//@             1
//@         } else if 0xc2 <= first <= 0xdf {
//@             if left >= 2 && goes_on(text[at + 1]) { 2 } else { 0 }
//@         } else if 0xe0 <= first <= 0xef {
//@             let (low, high) = if first == 0xe0 { (0xa0u8, 0xbfu8) } else if first == 0xed { (0x80u8, 0x9fu8) } else { (0x80u8, 0xbfu8) };
//@             if left >= 3 && low <= text[at + 1] <= high && goes_on(text[at + 2]) { 3 } else { 0 }
//@         } else if 0xf0 <= first <= 0xf4 {
//@             let (low, high) = if first == 0xf0 { (0x90u8, 0xbfu8) } else if first == 0xf4 { (0x80u8, 0x8fu8) } else { (0x80u8, 0xbfu8) };
//@             if left >= 4 && low <= text[at + 1] <= high && goes_on(text[at + 2]) && goes_on(text[at + 3]) { 4 } else { 0 }
//@         } else {
//@             0
//@         }
//@     }
//@ }

//@ /// Is `text` UTF-8 from `at` on?
//@ pub open spec fn utf8_from(text: Seq<u8>, at: int) -> bool
//@     decreases text.len() - at,
//@ {
//@     if at >= text.len() {
//@         true
//@     } else {
//@         let length = character_at(text, at);
//@         length > 0 && utf8_from(text, at + length)
//@     }
//@ }

//@ /// Is this text?
//@ pub open spec fn is_utf8(text: Seq<u8>) -> bool {
//@     utf8_from(text, 0)
//@ }

/*~
/// May this byte go on a character?
pub open spec fn goes_on(byte: u8) -> bool {
    0x80 <= byte <= 0xbf
}

/// How long the UTF-8 character at `at` is, or 0 if none starts there (RFC 3629, section 4).
pub open spec fn character_at(text: Seq<u8>, at: int) -> int {
    let left = text.len() - at;
    if left <= 0 {
        0
    } else {
        let first = text[at];
        if first <= 0x7f {
            1
        } else if 0xc2 <= first <= 0xdf {
            if left >= 2 && goes_on(text[at + 1]) { 2 } else { 0 }
        } else if 0xe0 <= first <= 0xef {
            let (low, high) = if first == 0xe0 { (0xa0u8, 0xbfu8) } else if first == 0xed { (0x80u8, 0x9fu8) } else { (0x80u8, 0xbfu8) };
            if left >= 3 && low <= text[at + 1] <= high && goes_on(text[at + 2]) { 3 } else { 0 }
        } else if 0xf0 <= first <= 0xf4 {
            let (low, high) = if first == 0xf0 { (0x90u8, 0xbfu8) } else if first == 0xf4 { (0x80u8, 0x8fu8) } else { (0x80u8, 0xbfu8) };
            if left >= 4 && low <= text[at + 1] <= high && goes_on(text[at + 2]) && goes_on(text[at + 3]) { 4 } else { 0 }
        } else {
            0
        }
    }
}

/// Is `text` UTF-8 from `at` on?
pub open spec fn utf8_from(text: Seq<u8>, at: int) -> bool
    decreases text.len() - at,
{
    if at >= text.len() {
        true
    } else {
        let length = character_at(text, at);
        length > 0 && utf8_from(text, at + length)
    }
}

/// Is this text?
pub open spec fn is_utf8(text: Seq<u8>) -> bool {
    utf8_from(text, 0)
}
~*/

/// Where the next byte is, if the one at `at` is from `low` to `high`.
fn past_byte(text: &[u8], at: usize, low: u8, high: u8) -> Option<usize> /*~ named past ~*/
//@ requires text@.len() <= usize::MAX,
//@ ensures
//@     result matches Some(next) ==> at < text@.len() && low <= text@[at as int] <= high && next == at + 1,
//@     at < text@.len() && low <= text@[at as int] <= high ==> result is Some,
/*~
    requires
        text@.len() <= usize::MAX,
    ensures
        past matches Some(next) ==> at < text@.len() && low <= text@[at as int] <= high && next == at + 1,
        at < text@.len() && low <= text@[at as int] <= high ==> past is Some,
~*/
{
    match (text.get(at), at.checked_add(1)) {
        (Some(byte), Some(next)) if low <= *byte && *byte <= high => Some(next),
        _ => None,
    }
}

/// Where the next character is, past its second byte and one more.
fn past_two(text: &[u8], at: usize, low: u8, high: u8) -> Option<usize> /*~ named past ~*/
//@ requires text@.len() <= usize::MAX,
//@ ensures
//@     result matches Some(next) ==> at + 1 < text@.len() && low <= text@[at as int] <= high
//@         && goes_on(text@[at + 1]) && next == at + 2,
//@     at + 1 < text@.len() && low <= text@[at as int] <= high && goes_on(text@[at + 1]) ==> result is Some,
/*~
    requires
        text@.len() <= usize::MAX,
    ensures
        past matches Some(next) ==> at + 1 < text@.len() && low <= text@[at as int] <= high
            && goes_on(text@[at + 1]) && next == at + 2,
        at + 1 < text@.len() && low <= text@[at as int] <= high && goes_on(text@[at + 1]) ==> past is Some,
~*/
{
    let after = past_byte(text, at, low, high)?;
    past_byte(text, after, b'\x80', b'\xbf')
}

/// Where the next character is, past its second byte and two more.
fn past_three(text: &[u8], at: usize, low: u8, high: u8) -> Option<usize> /*~ named past ~*/
//@ requires text@.len() <= usize::MAX,
//@ ensures
//@     result matches Some(next) ==> at + 2 < text@.len() && low <= text@[at as int] <= high
//@         && goes_on(text@[at + 1]) && goes_on(text@[at + 2]) && next == at + 3,
//@     at + 2 < text@.len() && low <= text@[at as int] <= high && goes_on(text@[at + 1]) && goes_on(text@[at + 2])
//@         ==> result is Some,
/*~
    requires
        text@.len() <= usize::MAX,
    ensures
        past matches Some(next) ==> at + 2 < text@.len() && low <= text@[at as int] <= high
            && goes_on(text@[at + 1]) && goes_on(text@[at + 2]) && next == at + 3,
        at + 2 < text@.len() && low <= text@[at as int] <= high && goes_on(text@[at + 1]) && goes_on(text@[at + 2])
            ==> past is Some,
~*/
{
    let after = past_two(text, at, low, high)?;
    past_byte(text, after, b'\x80', b'\xbf')
}

/// Where the next character is, if one starts at `at`.
fn past_character(text: &[u8], at: usize) -> Option<usize> /*~ named past ~*/
//@ requires at < text@.len() <= usize::MAX,
//@ ensures
//@     result matches Some(next) ==> next == at + character_at(text@, at as int) && character_at(text@, at as int) > 0,
//@     character_at(text@, at as int) > 0 ==> result is Some,
/*~
    requires
        at < text@.len() <= usize::MAX,
    ensures
        past matches Some(next) ==> next == at + character_at(text@, at as int) && character_at(text@, at as int) > 0,
        character_at(text@, at as int) > 0 ==> past is Some,
~*/
{
    let first = *text.get(at)?;
    let next = at.checked_add(1)?;
    match first {
        0x00..=0x7f => Some(next),
        0xc2..=0xdf => past_byte(text, next, b'\x80', b'\xbf'),
        0xe0 => past_two(text, next, b'\xa0', b'\xbf'),
        0xed => past_two(text, next, b'\x80', b'\x9f'),
        0xe1..=0xef => past_two(text, next, b'\x80', b'\xbf'),
        0xf0 => past_three(text, next, b'\x90', b'\xbf'),
        0xf4 => past_three(text, next, b'\x80', b'\x8f'),
        0xf1..=0xf3 => past_three(text, next, b'\x80', b'\xbf'),
        _ => None,
    }
}

/// Is this text?
pub(crate) fn utf8(text: &[u8]) -> bool /*~ named holds ~*/
//@ ensures result == is_utf8(text@),
/*~ ensures holds == is_utf8(text@), ~*/
{
    let length = text.len();
    let mut at: usize = 0;
    while at < length
    //@ invariant
    //@     length == text@.len(),
    //@     at <= text@.len(),
    //@     is_utf8(text@) == utf8_from(text@, at as int),
    //@ decreases text@.len() - at,
    /*~
        invariant
            length == text@.len(),
            at <= text@.len(),
            is_utf8(text@) == utf8_from(text@, at as int),
        decreases text@.len() - at,
    ~*/
    {
        at = match past_character(text, at) {
            Some(next) => next,
            None => return false,
        };
    }
    true
}

/*~ } ~*/

impl Canonical for u8 {
    //@ open spec fn encoded(&self) -> Seq<u8> { seq![*self] }
    //@ open spec fn is_value(&self, levels: nat) -> bool { true }
    //@ open spec fn same_as(&self, other: &Self) -> bool { *self == *other }

    fn encode(&self, out: &mut Vec<u8>, _depth: DepthLeft) -> Result<(), InputError> {
        out.push(*self);
        //@ assert(final(out)@ =~= old(out)@ + self.encoded());
        Ok(())
    }

    fn decode(input: &[u8], at: usize, _depth: DepthLeft) -> Result<(Self, usize), InputError> {
        //@ broadcast use lemma_holds_at_tag;
        let (byte, next) = read_byte(input, at)?;
        //@ proof { lemma_byte_form(input@, at as int); }
        Ok((byte, next))
    }
}

impl Canonical for bool {
    //@ open spec fn encoded(&self) -> Seq<u8> { if *self { seq![1u8] } else { seq![0u8] } }
    //@ open spec fn is_value(&self, levels: nat) -> bool { true }
    //@ open spec fn same_as(&self, other: &Self) -> bool { *self == *other }

    fn encode(&self, out: &mut Vec<u8>, _depth: DepthLeft) -> Result<(), InputError> {
        out.push(if *self { 1 } else { 0 });
        //@ assert(final(out)@ =~= old(out)@ + self.encoded());
        Ok(())
    }

    fn decode(input: &[u8], at: usize, _depth: DepthLeft) -> Result<(Self, usize), InputError> {
        //@ broadcast use lemma_holds_at_tag;
        let (byte, next) = read_byte(input, at)?;
        //@ proof { lemma_byte_form(input@, at as int); }
        match byte {
            0 => Ok((false, next)),
            1 => Ok((true, next)),
            _ => Err(InputError::Malformed { reading: "a bool" }),
        }
    }
}

impl Canonical for u16 {
    //@ open spec fn encoded(&self) -> Seq<u8> { seq![(*self >> 8u16) as u8, *self as u8] }
    //@ open spec fn is_value(&self, levels: nat) -> bool { true }
    //@ open spec fn same_as(&self, other: &Self) -> bool { *self == *other }

    fn encode(&self, out: &mut Vec<u8>, _depth: DepthLeft) -> Result<(), InputError> {
        let value = u64::from(*self);
        //@ let ghost held = *self;
        //@ assert((value >> 8u64) as u8 == (held >> 8u16) as u8 && value as u8 == held as u8) by (bit_vector)
        //@     requires value == held as u64;
        push_lowest_byte(value >> 8, out);
        push_lowest_byte(value, out);
        //@ assert(final(out)@ =~= old(out)@ + self.encoded());
        Ok(())
    }

    fn decode(input: &[u8], at: usize, _depth: DepthLeft) -> Result<(Self, usize), InputError> {
        let (b0, next) = read_byte(input, at)?;
        let (b1, next) = read_byte(input, next)?;
        let value = (u16::from(b0) << 8) | u16::from(b1);
        //@ proof {
        //@     assert((value >> 8u16) as u8 == b0 && value as u8 == b1) by (bit_vector)
        //@         requires value == ((b0 as u16) << 8u16) | (b1 as u16);
        //@     assert forall|other: u16| #[trigger] holds_at(input@, at as int, other.encoded())
        //@         implies other == value by {
        //@         let form = input@.subrange(at as int, at + 2);
        //@         assert(form == other.encoded());
        //@         let (c0, c1) = (form[0], form[1]);
        //@         assert(c0 == b0 && c1 == b1);
        //@         assert(other == ((c0 as u16) << 8u16) | (c1 as u16)) by (bit_vector)
        //@             requires c0 == (other >> 8u16) as u8, c1 == other as u8;
        //@     }
        //@     assert(input@.subrange(at as int, next as int) =~= value.encoded());
        //@ }
        Ok((value, next))
    }
}

impl Canonical for u64 {
    //@ open spec fn encoded(&self) -> Seq<u8> { highest_first(*self) }
    //@ open spec fn is_value(&self, levels: nat) -> bool { true }
    //@ open spec fn same_as(&self, other: &Self) -> bool { *self == *other }

    fn encode(&self, out: &mut Vec<u8>, _depth: DepthLeft) -> Result<(), InputError> {
        write_u64(*self, out);
        Ok(())
    }

    fn decode(input: &[u8], at: usize, _depth: DepthLeft) -> Result<(Self, usize), InputError> {
        read_u64(input, at)
    }
}

//@ /// The forms of a list's items.
//@ pub open spec fn item_forms<T: Canonical>(items: Seq<T>) -> Seq<Seq<u8>> {
//@     Seq::new(items.len(), |i: int| items[i].encoded())
//@ }

impl<T: Canonical> Canonical for Vec<T> {
    //@ open spec fn encoded(&self) -> Seq<u8> { highest_first(self@.len() as u64) + joined(item_forms(self@)) }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 0 && forall|i: int| 0 <= i < self@.len() ==> #[trigger] self@[i].is_value((levels - 1) as nat)
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool {
    //@     self@.len() == other@.len() && forall|i: int| 0 <= i < self@.len() ==> #[trigger] self@[i].same_as(&other@[i])
    //@ }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        //@ let ghost levels = depth.left();
        let below = spent(depth.deeper())?;
        write_count(self.len(), out);
        //@ let ghost head = out@;
        let mut done: usize = 0;
        while done < self.len()
        //@ invariant
        //@     done <= self@.len(),
        //@     levels == depth.left(),
        //@     levels == below.left() + 1,
        //@     self.is_value(levels) ==> forall|i: int| 0 <= i < self@.len() ==> #[trigger] self@[i].is_value((levels - 1) as nat),
        //@     out@ == head + joined(item_forms(self@.take(done as int))),
        //@     head == old(out)@ + highest_first(self@.len() as u64),
        //@ decreases self@.len() - done,
        {
            //@ proof {
            //@     if self.is_value(levels) {
            //@         assert(self@[done as int].is_value((levels - 1) as nat));
            //@     }
            //@ }
            match self.as_slice().get(done) {
                Some(item) => item.encode(out, below.child())?,
                None => {
                    return Err(InputError::Malformed { reading: "a list" });
                }
            }
            //@ proof {
            //@     assert(item_forms(self@.take(done + 1)).drop_last() =~= item_forms(self@.take(done as int)));
            //@     assert(item_forms(self@.take(done + 1)).last() == self@[done as int].encoded());
            //@ }
            done = done.saturating_add(1);
        }
        //@ assert(self@.take(done as int) =~= self@);
        //@ assert(final(out)@ =~= old(out)@ + self.encoded());
        Ok(())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        //@ let ghost levels = depth.left();
        let below = spent(depth.deeper())?;
        //@ proof {
        //@     assert forall|value: Vec<T>| #[trigger] holds_at(input@, at as int, value.encoded())
        //@         implies holds_at(input@, at as int, highest_first(value@.len() as u64))
        //@             && holds_at(input@, at + 8, joined(item_forms(value@))) by {
        //@         lemma_holds_at_both(input@, at as int, highest_first(value@.len() as u64), joined(item_forms(value@)));
        //@     }
        //@ }
        let (count, mut next) = read_u64(input, at)?;
        //@ let ghost start = next;
        let mut items: Vec<T> = reserved(count, input, next);
        let mut done: u64 = 0;
        //@ proof {
        //@     assert(input@.subrange(start as int, next as int) =~= seq![]);
        //@     assert(item_forms(items@) =~= Seq::<Seq<u8>>::empty());
        //@     assert forall|value: Vec<T>| value.is_value(levels) && #[trigger] holds_at(input@, at as int, value.encoded())
        //@         implies value@.len() == count && next == start + joined(item_forms(value@).take(done as int)).len() by {
        //@         assert(value.len() <= usize::MAX);
        //@         assert(item_forms(value@).take(0) =~= Seq::<Seq<u8>>::empty());
        //@     }
        //@ }
        while done < count
        //@ invariant
        //@     at + 8 == start,
        //@     input@.len() <= usize::MAX,
        //@     done <= count,
        //@     levels == depth.left(),
        //@     levels == below.left() + 1,
        //@     items@.len() == done,
        //@     start <= next <= input@.len(),
        //@     forall|i: int| 0 <= i < items@.len() ==> #[trigger] items@[i].is_value(below.left()),
        //@     input@.subrange(at as int, start as int) == highest_first(count),
        //@     input@.subrange(start as int, next as int) == joined(item_forms(items@)),
        //@     forall|value: Vec<T>| #[trigger] holds_at(input@, at as int, value.encoded())
        //@         ==> holds_at(input@, at + 8, joined(item_forms(value@))),
        //@     forall|value: Vec<T>| value.is_value(levels) && #[trigger] holds_at(input@, at as int, value.encoded())
        //@         ==> value@.len() == count
        //@             && next == start + joined(item_forms(value@).take(done as int)).len()
        //@             && forall|i: int| 0 <= i < done ==> #[trigger] items@[i].same_as(&value@[i]),
        //@ decreases count - done,
        {
            //@ proof {
            //@     assert forall|value: Vec<T>| value.is_value(levels) && #[trigger] holds_at(input@, at as int, value.encoded())
            //@         implies holds_at(input@, next as int, value@[done as int].encoded()) && value@[done as int].is_value(below.left()) by {
            //@         lemma_part_holds(input@, start as int, item_forms(value@), done as int);
            //@         assert(item_forms(value@)[done as int] == value@[done as int].encoded());
            //@         assert(value@[done as int].is_value((levels - 1) as nat));
            //@         assert(((levels - 1) as nat) == below.left());
            //@     }
            //@ }
            let (item, after) = T::decode(input, next, below.child())?;
            //@ proof {
            //@     lemma_subrange_join(input@, start as int, next as int, after as int);
            //@     assert(item_forms(items@.push(item)).drop_last() =~= item_forms(items@));
            //@     assert(item_forms(items@.push(item)).last() == item.encoded());
            //@     assert forall|value: Vec<T>| value.is_value(levels) && #[trigger] holds_at(input@, at as int, value.encoded())
            //@         implies after == start + joined(item_forms(value@).take(done + 1)).len() by {
            //@         lemma_joined_step(item_forms(value@), done as int);
            //@         assert(item_forms(value@)[done as int] == value@[done as int].encoded());
            //@     }
            //@ }
            //@ let ghost before = items@;
            items.push(item);
            next = after;
            done = done.saturating_add(1);
            //@ proof {
            //@     assert forall|value: Vec<T>, i: int| value.is_value(levels) && #[trigger] holds_at(input@, at as int, value.encoded()) && 0 <= i < done
            //@         implies #[trigger] items@[i].same_as(&value@[i]) by {
            //@         if i < done - 1 {
            //@             assert(items@[i] == before[i]);
            //@         }
            //@     }
            //@ }
        }
        //@ proof {
        //@     lemma_subrange_join(input@, at as int, start as int, next as int);
        //@     assert forall|value: Vec<T>| value.is_value(levels) && #[trigger] holds_at(input@, at as int, value.encoded())
        //@         implies items.same_as(&value) && next == at + value.encoded().len() by {
        //@         assert(item_forms(value@).take(done as int) =~= item_forms(value@));
        //@     }
        //@ }
        Ok((items, next))
    }
}

impl<T: Canonical> Canonical for Option<T> {
    //@ open spec fn encoded(&self) -> Seq<u8> {
    //@     match self {
    //@         None => seq![0u8],
    //@         Some(item) => seq![1u8] + item.encoded(),
    //@     }
    //@ }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 0 && match self {
    //@         None => true,
    //@         Some(item) => item.is_value((levels - 1) as nat),
    //@     }
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool {
    //@     match (self, other) {
    //@         (None, None) => true,
    //@         (Some(one), Some(two)) => one.same_as(two),
    //@         _ => false,
    //@     }
    //@ }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        let below = spent(depth.deeper())?;
        match self {
            None => out.push(0),
            Some(item) => {
                out.push(1);
                item.encode(out, below.child())?;
            }
        }
        //@ assert(final(out)@ =~= old(out)@ + self.encoded());
        Ok(())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        //@ broadcast use lemma_holds_at_both, lemma_holds_at_tag;
        let below = spent(depth.deeper())?;
        let (tag, next) = read_byte(input, at)?;
        //@ proof { lemma_byte_form(input@, at as int); }
        match tag {
            0 => Ok((None, next)),
            1 => {
                let (item, next) = T::decode(input, next, below.child())?;
                //@ proof { lemma_tagged(input@, at as int, at + 1, next as int, item.encoded()); }
                Ok((Some(item), next))
            }
            _ => Err(InputError::Malformed { reading: "an option" }),
        }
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
    pub fn as_slice(&self) -> &[u8]
//@ ensures result@ == self.view(),
    {
        self.bytes.as_slice()
    }
}

/// Refuses what was written from `from` to the end, unless it is the form of one value. A value's type can be
/// built by code no proof reads (`Int::from_i128`, `SortedMap::insert`), so a writer takes no one's word that what
/// it was given is a value: what passes here has the form of a value, and it decodes.
pub fn read_back<T: Canonical>(written: &[u8], from: usize, check: DepthLeft) -> Result<(), InputError>
//@ requires from <= written@.len(),
//@ ensures
//@     forall|value: T| value.is_value(check.left()) && #[trigger] value.encoded() == written@.subrange(from as int, written@.len() as int)
//@         ==> result is Ok,
//@     result is Ok ==> exists|found: T| found.is_value(check.left()) && #[trigger] found.encoded() == written@.subrange(from as int, written@.len() as int),
{
    let end = written.len();
    //@ let ghost levels = check.left();
    //@ proof {
    //@     assert forall|value: T| value.is_value(levels) && #[trigger] value.encoded() == written@.subrange(from as int, end as int)
    //@         implies holds_at(written@, from as int, value.encoded()) by {
    //@         assert(from + value.encoded().len() == end);
    //@     }
    //@ }
    let (_found, next) = T::decode(written, from, check)?;
    if next != end {
        return Err(InputError::Malformed {
            reading: "a value's form",
        });
    }
    //@ assert(_found.is_value(levels) && _found.encoded() == written@.subrange(from as int, end as int));
    Ok(())
}

/// Appends a value's form, once the form has read back as a value (`read_back`), or refuses it. `depth` writes
/// it, and `check` reads it back.
pub fn write_read_back<T: Canonical>(
    value: &T,
    out: &mut Vec<u8>,
    depth: DepthLeft,
    check: DepthLeft,
) -> Result<(), InputError>
//@ requires check.left() == depth.left(),
//@ ensures
//@     value.is_value(depth.left()) ==> result is Ok,
//@     result is Ok ==> final(out)@ == old(out)@ + value.encoded(),
//@     result is Ok ==> exists|found: T| found.is_value(depth.left()) && #[trigger] found.encoded() == value.encoded(),
{
    //@ let ghost before = out@;
    let from = out.len();
    value.encode(out, depth)?;
    //@ assert(out@ == before + value.encoded());
    let written = out.as_slice();
    //@ assert(written@.subrange(from as int, written@.len() as int) =~= value.encoded());
    read_back::<T>(written, from, check)?;
    Ok(())
}

/// A value's whole canonical form under a version, or the refusal of what has none: a value nested past `depth`,
/// or one that does not read back (`write_read_back`).
pub fn value_bytes_under<T: Canonical>(
    version: IrVersion,
    value: &T,
    depth: DepthLeft,
    check: DepthLeft,
) -> Result<IrBytes, InputError>
//@ requires check.left() == depth.left(),
//@ ensures
//@     value.is_value(depth.left()) ==> result is Ok,
//@     result matches Ok(bytes) ==> bytes.view() == highest_first(version.0) + value.encoded(),
//@     result is Ok ==> exists|found: T| found.is_value(depth.left()) && #[trigger] found.encoded() == value.encoded(),
{
    let mut bytes = Vec::new();
    write_u64(version.0, &mut bytes);
    write_read_back(value, &mut bytes, depth, check)?;
    //@ assert(bytes@ =~= highest_first(version.0) + value.encoded());
    Ok(IrBytes { bytes })
}

/// The whole canonical form of some bytes under a version: the version, how many, then the bytes. Over a
/// bundle's own bytes this is what its hash takes, and it can't be refused.
pub fn bytes_under(version: IrVersion, value: &Vec<u8>) -> IrBytes
//@ ensures result.view() == highest_first(version.0) + counted(value@),
{
    let mut bytes = Vec::new();
    write_u64(version.0, &mut bytes);
    write_bytes(value.as_slice(), &mut bytes);
    //@ assert(bytes@ =~= highest_first(version.0) + counted(value@));
    IrBytes { bytes }
}

/// The value these bytes are the canonical form of, in this version. Any other bytes are refused:
/// another version, a form no value has, or anything left over after the value.
pub fn read_under<T: Canonical>(version: IrVersion, bytes: &[u8], depth: DepthLeft) -> Result<T, InputError>
//@ ensures
//@     result matches Ok(value) ==> value.is_value(depth.left()) && bytes@ == highest_first(version.0) + value.encoded(),
//@     forall|value: T| value.is_value(depth.left()) && bytes@ == highest_first(version.0) + #[trigger] value.encoded()
//@         ==> (result matches Ok(found) && found.same_as(&value)),
{
    let length = bytes.len();
    //@ proof {
    //@     assert forall|value: T| bytes@ == highest_first(version.0) + #[trigger] value.encoded()
    //@         implies holds_at(bytes@, 0, highest_first(version.0)) && holds_at(bytes@, 8, value.encoded()) by {
    //@         assert(bytes@.subrange(0, (highest_first(version.0) + value.encoded()).len() as int) =~= bytes@);
    //@         lemma_holds_at_both(bytes@, 0, highest_first(version.0), value.encoded());
    //@     }
    //@ }
    let (found, at) = read_u64(bytes, 0)?;
    if found != version.0 {
        return Err(InputError::Malformed {
            reading: "the encoding's version",
        });
    }
    let (value, next) = T::decode(bytes, at, depth)?;
    if next != length {
        return Err(InputError::Malformed {
            reading: "bytes past the value",
        });
    }
    //@ proof {
    //@     lemma_subrange_join(bytes@, 0, at as int, next as int);
    //@     assert(bytes@.subrange(0, next as int) =~= bytes@);
    //@ }
    Ok(value)
}

//@ } // verus!

/// The version of this encoding, the first thing in every `IrBytes`, so inside every hash taken over them. It also
/// versions the Temper library for Quint that ships with the kernel, so that library can't change outside a
/// bundle's hash. Its number is a limit, and no proof can read a limit, so the theorems hold of every version, and
/// `checks/47-ir-encoding-proof` holds this number to the forms it states and to the library's digest.
pub const IR_VERSION: IrVersion = IrVersion(IR_ENCODING_VERSION.value().0);

/// A value's whole canonical form in this version, or the refusal of what has none.
pub fn value_to_ir_bytes<T: Canonical>(value: &T, depth: DepthLeft, check: DepthLeft) -> Result<IrBytes, InputError> {
    value_bytes_under(IR_VERSION, value, depth, check)
}

/// The whole canonical form of some bytes in this version.
pub fn to_ir_bytes(value: &Vec<u8>) -> IrBytes {
    bytes_under(IR_VERSION, value)
}

/// The value these bytes are the canonical form of, in this version.
pub fn from_ir_bytes<T: Canonical>(bytes: &[u8], depth: DepthLeft) -> Result<T, InputError> {
    read_under(IR_VERSION, bytes, depth)
}

/// The versions a node reads a stored app at: this release's and the release before's, so a cluster upgraded in place
/// serves what the release before admitted (S-EVOLVE-04). Any other is refused by its number. A release that moves
/// `IR_VERSION` on writes the reader of the one it leaves behind (`before`), or does not build.
pub const READS: &[IrVersion] = &[IR_VERSION, IrVersion(before::VERSION)];
const _: [(); 1] = [(); if before::VERSION + 1 == IR_VERSION.0 { 1 } else { 0 }];

/// Why stored bytes were not read as an app.
#[derive(Debug)]
pub enum StoredUnread {
    /// They say they are written at this version, which is not one this release reads (`READS`).
    Version(u64),
    /// They are no app's form at the version they name.
    Malformed(InputError),
}

/// The app these stored bytes are, at any version this release reads (`READS`): what every reader of a stored
/// bundle reads it by.
pub fn read_stored(bytes: &[u8], depth: DepthLeft) -> Result<App, StoredUnread> {
    let (version, at) = read_u64(bytes, 0).map_err(StoredUnread::Malformed)?;
    if !READS.contains(&IrVersion(version)) {
        return Err(StoredUnread::Version(version));
    }
    if version == IR_VERSION.0 {
        return read_under(IR_VERSION, bytes, depth).map_err(StoredUnread::Malformed);
    }
    let (app, next) = before::app(bytes, at, depth).map_err(StoredUnread::Malformed)?;
    if next != bytes.len() {
        return Err(StoredUnread::Malformed(InputError::Malformed {
            reading: "bytes past the value",
        }));
    }
    Ok(app)
}
