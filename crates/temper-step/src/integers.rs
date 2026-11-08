//! Unbounded integers, as the IR keeps them: a sign and big-endian magnitude bytes with no leading zero
//! byte (S-IR-04). Division truncates towards zero and a remainder takes its dividend's sign, as the
//! integers of Quint's TypeScript backend do, which S-VERIFY-05's comparison runs against.

use alloc::string::String;
use alloc::vec::Vec;
use core::cmp::Ordering;

use temper_ir::errors::InputError;
use temper_ir::values::Int;

fn low_byte(value: u16) -> u8 {
    let [_, low] = value.to_be_bytes();
    low
}

fn high_byte(value: u16) -> u8 {
    let [high, _] = value.to_be_bytes();
    high
}

fn without_leading_zeros(mut magnitude: Vec<u8>) -> Vec<u8> {
    let zeros = magnitude.iter().take_while(|byte| **byte == 0).count();
    magnitude.drain(..zeros);
    magnitude
}

fn compare_magnitudes(one: &[u8], two: &[u8]) -> Ordering {
    one.len().cmp(&two.len()).then_with(|| one.cmp(two))
}

fn add_magnitudes(one: &[u8], two: &[u8]) -> Vec<u8> {
    let mut digits = Vec::new();
    let mut from_one = one.iter().rev();
    let mut from_two = two.iter().rev();
    let mut carry = 0_u16;
    loop {
        let (first, second) = (from_one.next(), from_two.next());
        if first.is_none() && second.is_none() {
            break;
        }
        let sum = u16::from(first.copied().unwrap_or(0))
            .wrapping_add(u16::from(second.copied().unwrap_or(0)))
            .wrapping_add(carry);
        digits.push(low_byte(sum));
        carry = u16::from(high_byte(sum));
    }
    digits.push(low_byte(carry));
    digits.reverse();
    without_leading_zeros(digits)
}

/// `larger` less `smaller`, which is no larger than it.
fn subtract_magnitudes(larger: &[u8], smaller: &[u8]) -> Vec<u8> {
    let mut digits = Vec::new();
    let mut from_smaller = smaller.iter().rev();
    let mut borrow = false;
    for digit in larger.iter().rev() {
        let taken = from_smaller.next().copied().unwrap_or(0);
        let (partly, first_borrow) = digit.overflowing_sub(taken);
        let (whole, second_borrow) = partly.overflowing_sub(u8::from(borrow));
        digits.push(whole);
        borrow = first_borrow || second_borrow;
    }
    digits.reverse();
    without_leading_zeros(digits)
}

fn multiply_magnitudes(one: &[u8], two: &[u8]) -> Vec<u8> {
    let mut total = Vec::new();
    for digit in two {
        total.push(0);
        let mut row = Vec::new();
        let mut carry = 0_u16;
        for other in one.iter().rev() {
            let product = u16::from(*other).wrapping_mul(u16::from(*digit)).wrapping_add(carry);
            row.push(low_byte(product));
            carry = u16::from(high_byte(product));
        }
        row.push(low_byte(carry));
        row.reverse();
        total = add_magnitudes(&without_leading_zeros(total), &without_leading_zeros(row));
    }
    without_leading_zeros(total)
}

/// The quotient and remainder of two magnitudes, the divisor not being zero, one bit at a time.
fn divide_magnitudes(dividend: &[u8], divisor: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let mut quotient = Vec::new();
    let mut remainder = Vec::new();
    for byte in dividend {
        let mut digit = 0_u8;
        for bit in (0..u8::BITS).rev() {
            remainder = add_magnitudes(&remainder, &remainder);
            if byte.checked_shr(bit).is_some_and(|shifted| shifted & 1 == 1) {
                remainder = add_magnitudes(&remainder, &[1]);
            }
            digit = digit.wrapping_shl(1);
            if compare_magnitudes(&remainder, divisor) != Ordering::Less {
                remainder = subtract_magnitudes(&remainder, divisor);
                digit |= 1;
            }
        }
        quotient.push(digit);
    }
    (without_leading_zeros(quotient), remainder)
}

fn signed(negative: bool, magnitude: Vec<u8>) -> Result<Int, InputError> {
    let mut bytes = Vec::new();
    bytes.push(u8::from(negative && !magnitude.is_empty()));
    bytes.extend_from_slice(&magnitude);
    Int::from_store_bytes(&bytes)
}

pub fn negate(one: &Int) -> Result<Int, InputError> {
    signed(!one.is_negative(), one.magnitude().to_vec())
}

pub fn add(one: &Int, two: &Int) -> Result<Int, InputError> {
    if one.is_negative() == two.is_negative() {
        return signed(one.is_negative(), add_magnitudes(one.magnitude(), two.magnitude()));
    }
    match compare_magnitudes(one.magnitude(), two.magnitude()) {
        Ordering::Less => signed(two.is_negative(), subtract_magnitudes(two.magnitude(), one.magnitude())),
        Ordering::Equal | Ordering::Greater => {
            signed(one.is_negative(), subtract_magnitudes(one.magnitude(), two.magnitude()))
        }
    }
}

pub fn subtract(one: &Int, two: &Int) -> Result<Int, InputError> {
    add(one, &negate(two)?)
}

pub fn multiply(one: &Int, two: &Int) -> Result<Int, InputError> {
    signed(
        one.is_negative() != two.is_negative(),
        multiply_magnitudes(one.magnitude(), two.magnitude()),
    )
}

/// The quotient and the remainder, or nothing if the divisor is zero.
pub fn divide(one: &Int, two: &Int) -> Result<Option<(Int, Int)>, InputError> {
    if two.magnitude().is_empty() {
        return Ok(None);
    }
    let (quotient, remainder) = divide_magnitudes(one.magnitude(), two.magnitude());
    Ok(Some((
        signed(one.is_negative() != two.is_negative(), quotient)?,
        signed(one.is_negative(), remainder)?,
    )))
}

/// The number in decimal, for the library's format function.
pub fn decimal(one: &Int) -> String {
    let ten = b'9'.wrapping_sub(b'0').wrapping_add(1);
    let mut digits = Vec::new();
    let mut left = one.magnitude().to_vec();
    while !left.is_empty() {
        let (quotient, remainder) = divide_magnitudes(&left, &[ten]);
        digits.push(char::from(b'0'.wrapping_add(remainder.first().copied().unwrap_or(0))));
        left = quotient;
    }
    if digits.is_empty() {
        digits.push('0');
    }
    if one.is_negative() {
        digits.push('-');
    }
    digits.into_iter().rev().collect()
}
