//! Unbounded integers, as the IR keeps them: a sign and big-endian magnitude bytes with no leading zero
//! byte (S-IR-04). Division truncates towards zero and a remainder takes its dividend's sign, as the
//! integers of Quint's TypeScript backend do, which S-VERIFY-05's comparison runs against.

use alloc::string::String;
use alloc::vec::Vec;
use core::cmp::Ordering;

use temper_ir::errors::InputError;
use temper_ir::values::Int;
/*@ use temper_ir::values::{has_no_leading_zero, magnitude_of}; @*/

/*@ verus! { @*/

/*@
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

/// What the last `count` bytes of these say.
pub open spec fn low_part(bytes: Seq<u8>, count: nat) -> nat
    decreases count,
{
    if count == 0 || bytes.len() == 0 {
        0
    } else {
        (bytes.last() + 256 * low_part(bytes.drop_last(), (count - 1) as nat)) as nat
    }
}

/// The byte this far from the least significant, or none past the end.
pub open spec fn byte_from_the_end(bytes: Seq<u8>, at: nat) -> nat {
    if at < bytes.len() {
        bytes[bytes.len() - 1 - at] as nat
    } else {
        0
    }
}

proof fn lemma_place_is_positive(at: nat)
    ensures
        place(at) >= 1,
    decreases at,
{
    if at > 0 {
        lemma_place_is_positive((at - 1) as nat);
    }
}

proof fn lemma_low_part_is_all_of_it(bytes: Seq<u8>, count: nat)
    requires
        count >= bytes.len(),
    ensures
        low_part(bytes, count) == magnitude_of(bytes),
    decreases bytes.len(),
{
    if bytes.len() > 0 {
        lemma_low_part_is_all_of_it(bytes.drop_last(), (count - 1) as nat);
    }
}

/// One byte more of the low part.
proof fn lemma_low_part_grows(bytes: Seq<u8>, count: nat)
    ensures
        low_part(bytes, count + 1) == low_part(bytes, count) + byte_from_the_end(bytes, count) * place(count),
    decreases count,
{
    assert(place(0) == 1);
    if bytes.len() == 0 {
        assert(low_part(bytes, count + 1) == 0);
        assert(low_part(bytes, count) == 0);
        assert(byte_from_the_end(bytes, count) == 0);
        assert(0 * place(count) == 0);
    } else if count == 0 {
        assert(low_part(bytes.drop_last(), 0) == 0);
        assert(byte_from_the_end(bytes, 0) == bytes.last());
        assert(low_part(bytes, 1) == bytes.last() + 256 * low_part(bytes.drop_last(), 0));
        assert(low_part(bytes, 0) == 0);
    } else {
        let shorter = bytes.drop_last();
        lemma_low_part_grows(shorter, (count - 1) as nat);
        let at = (count - 1) as nat;
        assert(low_part(bytes, count + 1) == bytes.last() + 256 * low_part(shorter, count));
        assert(low_part(bytes, count) == bytes.last() + 256 * low_part(shorter, at));
        assert(low_part(shorter, at + 1) == low_part(shorter, count));
        assert(byte_from_the_end(shorter, at) == byte_from_the_end(bytes, count)) by {
            if count < bytes.len() {
                assert(shorter[shorter.len() - 1 - at] == bytes[bytes.len() - 1 - count]);
            }
        }
        assert(256 * (byte_from_the_end(bytes, count) * place(at)) == byte_from_the_end(bytes, count) * place(count)) by (nonlinear_arith)
            requires place(count) == 256 * place(at);
    }
}

/// One more digit at the far end.
proof fn lemma_digits_grow(digits: Seq<u8>, digit: u8)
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

/// What these digits say is less than the place past them.
proof fn lemma_digits_are_below_their_place(digits: Seq<u8>)
    ensures
        digits_say(digits) < place(digits.len()),
    decreases digits.len(),
{
    if digits.len() > 0 {
        let rest = digits.drop_first();
        lemma_digits_are_below_their_place(rest);
        assert(digits[0] + 256 * digits_say(rest) < 256 * place(rest.len())) by (nonlinear_arith)
            requires digits_say(rest) < place(rest.len()), digits[0] <= 255;
    }
}

/// A leading zero says nothing.
proof fn lemma_a_leading_zero_says_nothing(bytes: Seq<u8>)
    requires
        bytes.len() > 0,
        bytes[0] == 0,
    ensures
        magnitude_of(bytes) == magnitude_of(bytes.drop_first()),
    decreases bytes.len(),
{
    if bytes.len() > 1 {
        let shorter = bytes.drop_last();
        assert(shorter[0] == 0);
        lemma_a_leading_zero_says_nothing(shorter);
        assert(bytes.drop_first().drop_last() =~= shorter.drop_first());
        assert(bytes.drop_first().last() == bytes.last());
    } else {
        assert(bytes.drop_last() =~= Seq::<u8>::empty());
        assert(bytes.drop_first() =~= Seq::<u8>::empty());
    }
}

/// How large bytes with no leading zero are: they fill their length, and no more.
proof fn lemma_magnitude_bounds(bytes: Seq<u8>)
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

/// Of two lists of one length with one prefix, the first byte after it decides.
proof fn lemma_first_difference_decides(one: Seq<u8>, other: Seq<u8>, at: int)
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
@*/

/// The byte this far from the end of these, or a zero past the front of them.
fn byte_at_from_the_end(bytes: &[u8], at: usize) -> u8 /*@ named byte @*/
/*@ ensures byte as nat == byte_from_the_end(bytes@, at as nat), @*/
{
    if at >= bytes.len() {
        return 0;
    }
    let place_of_it = bytes.len().wrapping_sub(at).wrapping_sub(1);
    match bytes.get(place_of_it) {
        Some(byte) => *byte,
        None => 0,
    }
}

fn low_byte(value: u16) -> u8 /*@ named low @*/
/*@ ensures low as int == value as int % 256, @*/
{
    let masked = value & u16::from(u8::MAX);
    /*@
    proof {
        assert(u8::MAX == 255);
        assert(masked == value % 256) by (bit_vector) requires masked == value & 255u16;
    }
    @*/
    match u8::try_from(masked) {
        Ok(low) => low,
        Err(_) => 0,
    }
}

fn high_byte(value: u16) -> u8 /*@ named high @*/
/*@ ensures high as int == value as int / 256, @*/
{
    let shifted = value >> u8::BITS;
    /*@
    proof {
        assert(u8::BITS == 8);
        assert(shifted == value / 256) by (bit_vector) requires shifted == value >> 8u16;
    }
    @*/
    match u8::try_from(shifted) {
        Ok(high) => high,
        Err(_) => 0,
    }
}

/// These, with no zero in front.
fn without_leading_zeros(magnitude: &[u8]) -> Vec<u8> /*@ named kept @*/
/*@
    ensures
        magnitude_of(kept@) == magnitude_of(magnitude@),
        has_no_leading_zero(kept@),
@*/
{
    let mut kept = Vec::new();
    for byte in /*@ it: @*/ magnitude.iter()
    /*@
        invariant
            has_no_leading_zero(kept@),
            magnitude_of(kept@) == magnitude_of(magnitude@.take(it.index@ as int)),
    @*/
    {
        /*@ let ghost at = it.index@ as int; @*/
        /*@ let ghost before = kept@; @*/
        /*@ proof { assert(magnitude@[at] == *byte); } @*/
        if *byte != 0 || !kept.is_empty() {
            kept.push(*byte);
            /*@
            proof {
                let upto = magnitude@.take(at + 1);
                assert(upto.drop_last() =~= magnitude@.take(at));
                assert(kept@.drop_last() =~= before);
                assert(kept@[0] != 0);
            }
            @*/
        } else {
            /*@
            proof {
                let upto = magnitude@.take(at + 1);
                assert(upto.drop_last() =~= magnitude@.take(at));
                assert(upto.last() == 0);
                assert(magnitude_of(upto) == magnitude_of(upto.drop_last()) * 256);
                assert(magnitude_of(upto.drop_last()) == 0);
            }
            @*/
        }
    }
    /*@ proof { assert(magnitude@.take(magnitude@.len() as int) =~= magnitude@); } @*/
    kept
}

/// Digits, the first the least significant, as big-endian bytes.
fn most_significant_first(digits: &[u8]) -> Vec<u8> /*@ named bytes @*/
/*@ ensures magnitude_of(bytes@) == digits_say(digits@), @*/
{
    let mut bytes = Vec::new();
    let mut left = digits.len();
    /*@ proof { assert(digits@.subrange(left as int, digits@.len() as int) =~= Seq::<u8>::empty()); } @*/
    while left > 0
    /*@
        invariant
            left <= digits@.len(),
            magnitude_of(bytes@) == digits_say(digits@.subrange(left as int, digits@.len() as int)),
        decreases left,
    @*/
    {
        left = left.wrapping_sub(1);
        let byte = match digits.get(left) {
            Some(byte) => *byte,
            None => 0,
        };
        /*@ let ghost before = bytes@; @*/
        bytes.push(byte);
        /*@
        proof {
            let from = left as int;
            let rest = digits@.subrange(from, digits@.len() as int);
            assert(rest.drop_first() =~= digits@.subrange(from + 1, digits@.len() as int));
            assert(rest[0] == byte);
            assert(bytes@.drop_last() =~= before);
        }
        @*/
    }
    /*@ proof { assert(digits@.subrange(0, digits@.len() as int) =~= digits@); } @*/
    bytes
}

fn compare_magnitudes(one: &[u8], two: &[u8]) -> Ordering /*@ named order @*/
/*@
    requires
        has_no_leading_zero(one@),
        has_no_leading_zero(two@),
    ensures
        order is Less <==> magnitude_of(one@) < magnitude_of(two@),
        order is Equal <==> magnitude_of(one@) == magnitude_of(two@),
        order is Greater <==> magnitude_of(one@) > magnitude_of(two@),
@*/
{
    /*@ proof { lemma_magnitude_bounds(one@); lemma_magnitude_bounds(two@); } @*/
    if one.len() < two.len() {
        /*@ proof { lemma_place_grows(one@.len() as nat, (two@.len() - 1) as nat); } @*/
        return Ordering::Less;
    }
    if one.len() > two.len() {
        /*@ proof { lemma_place_grows(two@.len() as nat, (one@.len() - 1) as nat); } @*/
        return Ordering::Greater;
    }
    for at in 0..one.len()
    /*@
        invariant
            one@.len() == two@.len(),
            forall|before: int| 0 <= before < at ==> one@[before] == two@[before],
    @*/
    {
        if let (Some(ours), Some(theirs)) = (one.get(at), two.get(at)) {
            if *ours < *theirs {
                /*@ proof { lemma_first_difference_decides(one@, two@, at as int); } @*/
                return Ordering::Less;
            }
            if *ours > *theirs {
                /*@ proof { lemma_first_difference_decides(two@, one@, at as int); } @*/
                return Ordering::Greater;
            }
        }
    }
    /*@ proof { assert(one@ =~= two@); } @*/
    Ordering::Equal
}

/*@
proof fn lemma_place_grows(from: nat, to: nat)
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

/// What a sum of two bytes and a carry leaves, at this place.
proof fn lemma_one_more_sum(sum: nat, low: nat, high: nat, at_place: nat)
    requires
        low == sum % 256,
        high == sum / 256,
    ensures
        low * at_place + high * (256 * at_place) == sum * at_place,
{
    assert(sum == high * 256 + low);
    assert(sum * at_place == (high * 256 + low) * at_place);
    assert((high * 256 + low) * at_place == low * at_place + high * (256 * at_place)) by (nonlinear_arith);
}
@*/

fn add_magnitudes(one: &[u8], two: &[u8]) -> Vec<u8> /*@ named sum @*/
/*@
    ensures
        magnitude_of(sum@) == magnitude_of(one@) + magnitude_of(two@),
        has_no_leading_zero(sum@),
@*/
{
    let longest = if one.len() < two.len() { two.len() } else { one.len() };
    let mut digits: Vec<u8> = Vec::new();
    let mut carry = 0_u16;
    for at in 0..longest
    /*@
        invariant
            digits@.len() == at,
            carry <= 1,
            digits_say(digits@) + carry * place(at as nat) == low_part(one@, at as nat) + low_part(two@, at as nat),
    @*/
    {
        let first = byte_at_from_the_end(one, at);
        let second = byte_at_from_the_end(two, at);
        let sum = u16::from(first).wrapping_add(u16::from(second)).wrapping_add(carry);
        let low = low_byte(sum);
        /*@ let ghost before = digits@; @*/
        digits.push(low);
        /*@ let ghost was_carrying = carry; @*/
        carry = u16::from(high_byte(sum));
        /*@
        proof {
            let here = at as nat;
            let worth = place(here);
            assert(sum as nat == first as nat + second as nat + was_carrying as nat);
            lemma_digits_grow(before, low);
            lemma_low_part_grows(one@, here);
            lemma_low_part_grows(two@, here);
            lemma_one_more_sum(sum as nat, low as nat, carry as nat, worth);
            assert(place(here + 1) == 256 * worth);
            assert(digits_say(digits@) == digits_say(before) + low * worth);
            assert((first as nat + second as nat + was_carrying as nat) * worth
                == first as nat * worth + second as nat * worth + was_carrying as nat * worth) by (nonlinear_arith);
        }
        @*/
    }
    /*@ let ghost before = digits@; @*/
    let last = low_byte(carry);
    digits.push(last);
    /*@
    proof {
        lemma_digits_grow(before, last);
        lemma_low_part_is_all_of_it(one@, longest as nat);
        lemma_low_part_is_all_of_it(two@, longest as nat);
        assert(last as nat == carry as nat);
    }
    @*/
    let bytes = most_significant_first(digits.as_slice());
    without_leading_zeros(bytes.as_slice())
}

/// `larger` less `smaller`, which is no larger than it.
fn subtract_magnitudes(larger: &[u8], smaller: &[u8]) -> Vec<u8> /*@ named left @*/
/*@
    requires
        magnitude_of(smaller@) <= magnitude_of(larger@),
        has_no_leading_zero(smaller@),
    ensures
        magnitude_of(left@) == magnitude_of(larger@) - magnitude_of(smaller@),
        has_no_leading_zero(left@),
@*/
{
    /*@
    proof {
        lemma_magnitude_bounds(larger@);
        lemma_magnitude_bounds(smaller@);
        if smaller@.len() > larger@.len() {
            lemma_place_grows(larger@.len() as nat, (smaller@.len() - 1) as nat);
        }
    }
    @*/
    let mut digits: Vec<u8> = Vec::new();
    let mut borrow = false;
    for at in 0..larger.len()
    /*@
        invariant
            digits@.len() == at,
            at <= larger@.len(),
            smaller@.len() <= larger@.len(),
            digits_say(digits@) + low_part(smaller@, at as nat)
                == low_part(larger@, at as nat) + (if borrow { place(at as nat) } else { 0 }),
    @*/
    {
        let digit = byte_at_from_the_end(larger, at);
        let taken = byte_at_from_the_end(smaller, at);
        let partly = digit.wrapping_sub(taken);
        let owed = if borrow { 1_u8 } else { 0_u8 };
        let whole = partly.wrapping_sub(owed);
        let next_borrow = digit < taken || partly < owed;
        /*@ let ghost before = digits@; @*/
        /*@ let ghost was_borrowing = borrow; @*/
        digits.push(whole);
        borrow = next_borrow;
        /*@
        proof {
            let here = at as nat;
            let worth = place(here);
            lemma_digits_grow(before, whole);
            lemma_low_part_grows(larger@, here);
            lemma_low_part_grows(smaller@, here);
            assert(place(here + 1) == 256 * worth);
            let spent = if was_borrowing { 1int } else { 0int };
            assert(whole as int == digit as int - taken as int - spent + (if next_borrow { 256int } else { 0int }));
            assert((whole as int) * worth == (digit as int - taken as int - spent + (if next_borrow { 256int } else { 0int })) * worth);
            assert((digit as int - taken as int - spent + (if next_borrow { 256int } else { 0int })) * worth
                == digit as int * worth - taken as int * worth - spent * worth + (if next_borrow { 256 * worth as int } else { 0int })) by (nonlinear_arith);
        }
        @*/
    }
    /*@
    proof {
        let count = larger@.len() as nat;
        lemma_low_part_is_all_of_it(larger@, count);
        lemma_low_part_is_all_of_it(smaller@, count);
        lemma_digits_are_below_their_place(digits@);
    }
    @*/
    let bytes = most_significant_first(digits.as_slice());
    without_leading_zeros(bytes.as_slice())
}

/// One list of bytes times one digit.
fn times_one_digit(one: &[u8], digit: u8) -> Vec<u8> /*@ named row @*/
/*@ ensures magnitude_of(row@) == magnitude_of(one@) * digit, @*/
{
    let mut digits: Vec<u8> = Vec::new();
    let mut carry = 0_u16;
    /*@
    proof {
        assert(low_part(one@, 0) == 0);
        assert(digits_say(digits@) == 0);
        assert(0 * (digit as nat) == 0) by (nonlinear_arith);
        assert(0 * place(0) == 0) by (nonlinear_arith);
    }
    @*/
    for at in 0..one.len()
    /*@
        invariant
            digits@.len() == at,
            at <= one@.len(),
            carry <= 255,
            digits_say(digits@) + carry * place(at as nat) == low_part(one@, at as nat) * digit,
    @*/
    {
        let other = byte_at_from_the_end(one, at);
        /*@ proof { assert(other as int * digit as int <= 255 * 255) by (nonlinear_arith) requires other <= 255, digit <= 255; } @*/
        let product = u16::from(other).wrapping_mul(u16::from(digit)).wrapping_add(carry);
        let low = low_byte(product);
        /*@ let ghost before = digits@; @*/
        /*@ let ghost was_carrying = carry; @*/
        digits.push(low);
        carry = u16::from(high_byte(product));
        /*@
        proof {
            let here = at as nat;
            let worth = place(here);
            lemma_digits_grow(before, low);
            lemma_low_part_grows(one@, here);
            lemma_one_more_sum(product as nat, low as nat, carry as nat, worth);
            assert(place(here + 1) == 256 * worth);
            assert(product as nat == other as nat * digit as nat + was_carrying as nat);
            assert(product as nat * worth == other as nat * worth * digit as nat + was_carrying as nat * worth) by (nonlinear_arith)
                requires product as nat == other as nat * digit as nat + was_carrying as nat;
            assert(low_part(one@, here + 1) * digit == low_part(one@, here) * digit + other as nat * worth * digit) by (nonlinear_arith)
                requires low_part(one@, here + 1) == low_part(one@, here) + other as nat * worth;
        }
        @*/
    }
    /*@ let ghost before = digits@; @*/
    let last = low_byte(carry);
    digits.push(last);
    /*@
    proof {
        lemma_digits_grow(before, last);
        lemma_low_part_is_all_of_it(one@, one@.len() as nat);
        assert(last as nat == carry as nat);
    }
    @*/
    let bytes = most_significant_first(digits.as_slice());
    without_leading_zeros(bytes.as_slice())
}

fn multiply_magnitudes(one: &[u8], two: &[u8]) -> Vec<u8> /*@ named product @*/
/*@
    ensures
        magnitude_of(product@) == magnitude_of(one@) * magnitude_of(two@),
        has_no_leading_zero(product@),
@*/
{
    let mut total: Vec<u8> = Vec::new();
    /*@
    proof {
        assert(magnitude_of(two@.take(0)) == 0);
        let m = magnitude_of(one@);
        assert(m * 0 == 0) by (nonlinear_arith);
    }
    @*/
    for digit in /*@ it: @*/ two.iter()
    /*@
        invariant
            magnitude_of(total@) == magnitude_of(one@) * magnitude_of(two@.take(it.index@ as int)),
    @*/
    {
        /*@ let ghost at = it.index@ as int; @*/
        /*@ let ghost before = total@; @*/
        total.push(0);
        /*@ proof { assert(total@.drop_last() =~= before); assert(total@.last() == 0); } @*/
        let row = times_one_digit(one, *digit);
        total = add_magnitudes(total.as_slice(), row.as_slice());
        /*@
        proof {
            let upto = two@.take(at + 1);
            assert(upto.drop_last() =~= two@.take(at));
            assert(upto.last() == *digit);
            let (m, p, d) = (magnitude_of(one@), magnitude_of(two@.take(at)), *digit as nat);
            assert((m * p) * 256 + m * d == m * (p * 256 + d)) by (nonlinear_arith);
        }
        @*/
    }
    /*@ proof { assert(two@.take(two@.len() as int) =~= two@); } @*/
    without_leading_zeros(total.as_slice())
}

/// One more than these say.
fn one_more(magnitude: &[u8]) -> Vec<u8> /*@ named more @*/
/*@
    ensures
        magnitude_of(more@) == magnitude_of(magnitude@) + 1,
        has_no_leading_zero(more@),
@*/
{
    let one = [1_u8];
    /*@
    proof {
        assert(one@.len() == 1);
        assert(one@.last() == 1u8);
        assert(one@.drop_last() =~= Seq::<u8>::empty());
        assert(magnitude_of(one@.drop_last()) == 0);
        assert(magnitude_of(one@) == 1);
    }
    @*/
    add_magnitudes(magnitude, &one)
}

/// The quotient and remainder of two magnitudes, the divisor not being zero, one bit at a time.
fn divide_magnitudes(dividend: &[u8], divisor: &[u8]) -> (Vec<u8>, Vec<u8>) /*@ named divided @*/
/*@
    requires
        magnitude_of(divisor@) > 0,
        has_no_leading_zero(divisor@),
    ensures
        magnitude_of(dividend@) == magnitude_of(divided.0@) * magnitude_of(divisor@) + magnitude_of(divided.1@),
        magnitude_of(divided.1@) < magnitude_of(divisor@),
        has_no_leading_zero(divided.0@),
        has_no_leading_zero(divided.1@),
@*/
{
    /*@ let ghost d = magnitude_of(divisor@); @*/
    let mut quotient: Vec<u8> = Vec::new();
    let mut remainder: Vec<u8> = Vec::new();
    /*@
    proof {
        assert(magnitude_of(dividend@.take(0)) == 0);
        assert(magnitude_of(quotient@) == 0);
        assert(magnitude_of(remainder@) == 0);
        assert(0 * d == 0) by (nonlinear_arith);
    }
    @*/
    for byte in /*@ it: @*/ dividend.iter()
    /*@
        invariant
            d == magnitude_of(divisor@),
            d > 0,
            has_no_leading_zero(divisor@),
            has_no_leading_zero(remainder@),
            magnitude_of(dividend@.take(it.index@ as int)) == magnitude_of(quotient@) * d + magnitude_of(remainder@),
            magnitude_of(remainder@) < d,
    @*/
    {
        /*@ let ghost at = it.index@ as int; @*/
        /*@ let ghost held = magnitude_of(dividend@.take(at)); @*/
        /*@ let ghost asked = magnitude_of(quotient@); @*/
        let mut digit = 0_u8;
        let mut rest = *byte;
        let mut bits = 0_u32;
        /*@ let ghost mut seen: nat = 0; @*/
        /*@ let ghost mut worth: nat = 1; @*/
        /*@
        proof {
            assert(two_to(0) == 1);
            assert(u8::BITS == 8);
            assert((rest as nat) % 1 == 0);
            assert(held * 1 + 0 == (asked * 1 + 0) * d + magnitude_of(remainder@)) by (nonlinear_arith)
                requires held == asked * d + magnitude_of(remainder@);
        }
        @*/
        while bits < u8::BITS
        /*@
            invariant
                d == magnitude_of(divisor@),
                d > 0,
                has_no_leading_zero(divisor@),
                has_no_leading_zero(remainder@),
                u8::BITS == 8,
                bits <= 8,
                worth == two_to(bits as nat),
                held * worth + seen == (asked * worth + digit) * d + magnitude_of(remainder@),
                magnitude_of(remainder@) < d,
                digit < worth,
                seen * 256 + rest == (*byte as nat) * worth,
                rest as nat % worth == 0,
            decreases 8 - bits,
        @*/
        {
            /*@ let ghost (was_seen, was_rest, was_digit, was_worth) = (seen, rest as nat, digit as nat, worth); @*/
            /*@ let ghost was_remainder = magnitude_of(remainder@); @*/
            /*@ proof { lemma_two_to_is_small(bits as nat); } @*/
            let top_bit = rest > u8::MAX >> 1;
            /*@ proof { assert(u8::MAX >> 1i32 == 127u8) by (bit_vector); } @*/
            rest = rest.wrapping_add(rest);
            remainder = add_magnitudes(remainder.as_slice(), remainder.as_slice());
            if top_bit {
                remainder = one_more(remainder.as_slice());
            }
            digit = digit.wrapping_add(digit);
            /*@ let ghost grown = magnitude_of(remainder@); @*/
            /*@
            proof {
                assert(grown == 2 * was_remainder + (if top_bit { 1nat } else { 0nat }));
                seen = (2 * was_seen + (if top_bit { 1nat } else { 0nat })) as nat;
                worth = (2 * was_worth) as nat;
                assert(two_to((bits + 1) as nat) == 2 * two_to(bits as nat));
            }
            @*/
            let mut reduced = false;
            if !matches!(compare_magnitudes(remainder.as_slice(), divisor), Ordering::Less) {
                remainder = subtract_magnitudes(remainder.as_slice(), divisor);
                digit = digit.wrapping_add(1);
                reduced = true;
            }
            /*@
            proof {
                let bit = if top_bit { 1int } else { 0int };
                let r = was_remainder as int;
                let q = asked as int;
                let (w, dd) = (was_worth as int, d as int);
                let reduced_by = if reduced { 1int } else { 0int };
                assert(digit as int == 2 * was_digit as int + reduced_by);
                if reduced {
                    assert(magnitude_of(remainder@) as int == grown as int - dd);
                    assert(reduced_by * dd == dd);
                } else {
                    assert(magnitude_of(remainder@) == grown);
                    assert(reduced_by == 0);
                    assert(reduced_by * dd == 0) by (nonlinear_arith)
                        requires reduced_by == 0;
                }
                assert(magnitude_of(remainder@) as int == 2 * r + bit - reduced_by * dd);
                assert(held as int * (2 * w) + (2 * was_seen as int + bit)
                    == (q * (2 * w) + (2 * was_digit as int + reduced_by)) * dd + (2 * r + bit - reduced_by * dd)) by (nonlinear_arith)
                    requires held as int * w + was_seen as int == (q * w + was_digit as int) * dd + r;
                assert(rest as int == 2 * was_rest as int - 256 * bit);
                assert(seen as int * 256 + rest as int == (*byte as int) * (2 * w)) by (nonlinear_arith)
                    requires was_seen as int * 256 + was_rest as int == (*byte as int) * w,
                        seen as int == 2 * was_seen as int + bit,
                        rest as int == 2 * was_rest as int - 256 * bit;
                lemma_doubling_keeps_the_rest_even(was_rest, rest as nat, was_worth, top_bit);
            }
            @*/
            bits = bits.wrapping_add(1);
        }
        /*@
        proof {
            lemma_powers_of_two();
            assert(worth == 256);
            assert(rest as nat % 256 == 0);
            assert(rest == 0);
            assert(seen * 256 == (*byte as nat) * 256);
            assert(seen == *byte as nat);
            let upto = dividend@.take(at + 1);
            assert(upto.drop_last() =~= dividend@.take(at));
            assert(upto.last() == *byte);
            assert(held * 256 + seen == (asked * 256 + digit) * d + magnitude_of(remainder@));
        }
        @*/
        /*@ let ghost before = quotient@; @*/
        quotient.push(digit);
        /*@
        proof {
            assert(quotient@.drop_last() =~= before);
            assert(quotient@.last() == digit);
        }
        @*/
    }
    /*@ proof { assert(dividend@.take(dividend@.len() as int) =~= dividend@); } @*/
    (without_leading_zeros(quotient.as_slice()), remainder)
}

/*@
/// Two to this power.
spec fn two_to(power: nat) -> nat
    decreases power,
{
    if power == 0 {
        1
    } else {
        (2 * two_to((power - 1) as nat)) as nat
    }
}

proof fn lemma_powers_of_two()
    ensures
        two_to(0) == 1,
        two_to(1) == 2,
        two_to(2) == 4,
        two_to(3) == 8,
        two_to(4) == 16,
        two_to(5) == 32,
        two_to(6) == 64,
        two_to(7) == 128,
        two_to(8) == 256,
{
    assert(two_to(0) == 1);
    assert(two_to(1) == 2);
    assert(two_to(2) == 4);
    assert(two_to(3) == 8);
    assert(two_to(4) == 16);
    assert(two_to(5) == 32);
    assert(two_to(6) == 64);
    assert(two_to(7) == 128);
    assert(two_to(8) == 256);
}

proof fn lemma_two_to_is_small(power: nat)
    requires
        power < 8,
    ensures
        1 <= two_to(power) <= 128,
        (256nat) % (2 * two_to(power)) == 0,
{
    lemma_powers_of_two();
    if power == 0 {
        assert(256nat % 2 == 0);
    } else if power == 1 {
        assert(256nat % 4 == 0);
    } else if power == 2 {
        assert(256nat % 8 == 0);
    } else if power == 3 {
        assert(256nat % 16 == 0);
    } else if power == 4 {
        assert(256nat % 32 == 0);
    } else if power == 5 {
        assert(256nat % 64 == 0);
    } else if power == 6 {
        assert(256nat % 128 == 0);
    } else {
        assert(power == 7);
        assert(256nat % 256 == 0);
    }
}

proof fn lemma_doubling_keeps_the_rest_even(rest: nat, next: nat, worth: nat, top_bit: bool)
    requires
        worth > 0,
        rest % worth == 0,
        next == 2 * rest - (if top_bit { 256int } else { 0int }),
        (256nat) % (2 * worth) == 0,
    ensures
        next % (2 * worth) == 0,
{
    let times = rest / worth;
    assert(rest == times * worth) by (nonlinear_arith)
        requires rest % worth == 0, worth > 0, times == rest / worth;
    assert(2 * rest == times * (2 * worth)) by (nonlinear_arith)
        requires rest == times * worth;
    let by_256 = 256nat / (2 * worth);
    assert(256nat == by_256 * (2 * worth)) by (nonlinear_arith)
        requires (256nat) % (2 * worth) == 0, worth > 0, by_256 == 256nat / (2 * worth);
    let count: int = if top_bit { times as int - by_256 as int } else { times as int };
    assert(next as int == count * (2 * worth as int)) by (nonlinear_arith)
        requires
            next as int == 2 * rest as int - (if top_bit { 256int } else { 0int }),
            2 * rest as int == times as int * (2 * worth as int),
            256int == by_256 as int * (2 * worth as int),
            count == (if top_bit { times as int - by_256 as int } else { times as int });
    vstd::arithmetic::div_mod::lemma_mod_multiples_basic(count, 2 * worth as int);
}
@*/

fn signed(negative: bool, magnitude: Vec<u8>) -> Int /*@ named made @*/
/*@
    requires
        has_no_leading_zero(magnitude@),
    ensures
        made.is_well(),
        made.number() == (if negative { -(magnitude_of(magnitude@) as int) } else { magnitude_of(magnitude@) as int }),
@*/
{
    Int::of_sign_and_magnitude(negative, magnitude)
}

/*@
/// Division that truncates towards zero and a remainder that takes its dividend's sign.
pub open spec fn truncates(one: int, two: int, quotient: int, remainder: int) -> bool {
    &&& one == quotient * two + remainder
    &&& 0 <= (if remainder < 0 { -remainder } else { remainder }) < (if two < 0 { -two } else { two })
    &&& one >= 0 ==> remainder >= 0
    &&& one < 0 ==> remainder <= 0
}
@*/

pub fn negate(one: &Int) -> Result<Int, InputError> /*@ named made @*/
/*@
    requires
        one.is_well(),
    ensures
        made matches Ok(made) ==> made.is_well() && made.number() == -one.number(),
@*/
{
    /*@ proof { one.sign_and_magnitude_say_the_number(); } @*/
    Ok(signed(!one.is_negative(), without_leading_zeros(one.magnitude())))
}

pub fn add(one: &Int, two: &Int) -> Result<Int, InputError> /*@ named made @*/
/*@
    requires
        one.is_well(),
        two.is_well(),
    ensures
        made matches Ok(made) ==> made.is_well() && made.number() == one.number() + two.number(),
@*/
{
    /*@ proof { one.sign_and_magnitude_say_the_number(); two.sign_and_magnitude_say_the_number(); } @*/
    if one.is_negative() == two.is_negative() {
        return Ok(signed(
            one.is_negative(),
            add_magnitudes(one.magnitude(), two.magnitude()),
        ));
    }
    match compare_magnitudes(one.magnitude(), two.magnitude()) {
        Ordering::Less => Ok(signed(
            two.is_negative(),
            subtract_magnitudes(two.magnitude(), one.magnitude()),
        )),
        Ordering::Equal | Ordering::Greater => Ok(signed(
            one.is_negative(),
            subtract_magnitudes(one.magnitude(), two.magnitude()),
        )),
    }
}

pub fn subtract(one: &Int, two: &Int) -> Result<Int, InputError> /*@ named made @*/
/*@
    requires
        one.is_well(),
        two.is_well(),
    ensures
        made matches Ok(made) ==> made.is_well() && made.number() == one.number() - two.number(),
@*/
{
    add(one, &negate(two)?)
}

pub fn multiply(one: &Int, two: &Int) -> Result<Int, InputError> /*@ named made @*/
/*@
    requires
        one.is_well(),
        two.is_well(),
    ensures
        made matches Ok(made) ==> made.is_well() && made.number() == one.number() * two.number(),
@*/
{
    /*@ proof { one.sign_and_magnitude_say_the_number(); two.sign_and_magnitude_say_the_number(); } @*/
    let product = multiply_magnitudes(one.magnitude(), two.magnitude());
    /*@
    proof {
        let (m, n) = (magnitude_of(one.magnitude_is()) as int, magnitude_of(two.magnitude_is()) as int);
        assert((-m) * (-n) == m * n) by (nonlinear_arith);
        assert((-m) * n == -(m * n)) by (nonlinear_arith);
        assert(m * (-n) == -(m * n)) by (nonlinear_arith);
    }
    @*/
    Ok(signed(one.is_negative() != two.is_negative(), product))
}

/// The quotient and the remainder, or nothing if the divisor is zero.
pub fn divide(one: &Int, two: &Int) -> Result<Option<(Int, Int)>, InputError> /*@ named made @*/
/*@
    requires
        one.is_well(),
        two.is_well(),
    ensures
        made matches Ok(made) ==> match made {
            Some(pair) => {
                &&& pair.0.is_well()
                &&& pair.1.is_well()
                &&& truncates(one.number(), two.number(), pair.0.number(), pair.1.number())
            },
            None => two.number() == 0,
        },
@*/
{
    /*@ proof { one.sign_and_magnitude_say_the_number(); two.sign_and_magnitude_say_the_number(); } @*/
    if two.magnitude().is_empty() {
        return Ok(None);
    }
    /*@
    proof {
        let bytes = two.magnitude_is();
        lemma_magnitude_bounds(bytes);
        lemma_place_is_positive((bytes.len() - 1) as nat);
    }
    @*/
    let (quotient, remainder) = divide_magnitudes(one.magnitude(), two.magnitude());
    /*@
    proof {
        let (m, n) = (magnitude_of(one.magnitude_is()) as int, magnitude_of(two.magnitude_is()) as int);
        let (q, r) = (magnitude_of(quotient@) as int, magnitude_of(remainder@) as int);
        assert(m == q * n + r);
        assert((-q) * (-n) == q * n) by (nonlinear_arith);
        assert((-q) * n == -(q * n)) by (nonlinear_arith);
        assert(q * (-n) == -(q * n)) by (nonlinear_arith);
    }
    @*/
    let quotient = signed(one.is_negative() != two.is_negative(), quotient);
    let remainder = signed(one.is_negative(), remainder);
    Ok(Some((quotient, remainder)))
}

/*@ } @*/

/// The number in decimal, for the library's format function.
pub fn decimal(one: &Int) -> String {
    one.to_decimal()
}
