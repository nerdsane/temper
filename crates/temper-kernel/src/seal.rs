//! Sealing: the core function of a value, a key and a nonce the shell supplies (section 0), as ChaCha20
//! and Poly1305 in RFC 8439's AEAD form. It takes bytes and gives bytes, with no state and no clock, and no
//! outside crate, since a core crate links none. `checks/49-one-log-schema` holds it to the RFC's own vector.
//!
//! A [`KeyMaterial`] has no `Debug`, `Display`, `Clone` or canonical encoding, and nothing hands its bytes
//! out of this crate, so it can be neither printed nor written to a row.

use alloc::vec::Vec;
use core::iter;
use core::mem::size_of;

/// What a ChaCha20 block starts with: "expand 32-byte k".
const EXPAND: [u32; 4] = [0x61707865, 0x3320646e, 0x79622d32, 0x6b206574];

/// A key's bytes.
pub type KeyBytes = [u8; 2 * size_of::<u128>()];
/// A nonce's bytes.
pub type NonceBytes = [u8; 3 * size_of::<u32>()];
/// A tag, which is as long as a Poly1305 block.
type Tag = [u8; size_of::<u128>()];
/// A block of ChaCha20's stream.
type Block = [u8; 16 * size_of::<u32>()];
/// A ChaCha20 block in words.
type Words = [u32; 4 * EXPAND.len()];

/// A key, wherever it comes from: the shell's randomness, the configuration or an unwrapped object.
pub struct KeyMaterial(pub(crate) KeyBytes);

impl KeyMaterial {
    pub const fn from_bytes(bytes: KeyBytes) -> Self {
        Self(bytes)
    }
}

/// What makes one sealing under a key unlike another. The shell supplies it from its randomness, since a
/// nonce used twice under a key gives both values away.
#[derive(Clone, Copy)]
pub struct Nonce(pub NonceBytes);

/// Seals `plain` under `key`, and binds it to `bound`, which it does not hide: what comes back is the
/// ciphertext and then its tag.
pub fn seal(key: &KeyMaterial, nonce: &Nonce, bound: &[u8], plain: &[u8]) -> Vec<u8> {
    let mut sealed = cipher(key, nonce, 1, plain);
    let tag = tag_of(key, nonce, bound, &sealed);
    sealed.extend(tag);
    sealed
}

/// What [`seal`] sealed, or nothing if a byte of it or of `bound` differs, or the key does.
pub fn open(key: &KeyMaterial, nonce: &Nonce, bound: &[u8], sealed: &[u8]) -> Option<Vec<u8>> {
    let (ciphertext, tag) = sealed.split_last_chunk::<{ size_of::<Tag>() }>()?;
    let wanted = tag_of(key, nonce, bound, ciphertext);
    // By one number, so the time this takes does not depend on where they differ.
    let differs = u128::from_le_bytes(wanted) ^ u128::from_le_bytes(*tag);
    (differs == 0).then(|| cipher(key, nonce, 1, ciphertext))
}

/// The little-endian words of these bytes.
fn words_of(bytes: &[u8]) -> impl Iterator<Item = u32> + '_ {
    let words = bytes.as_chunks::<{ size_of::<u32>() }>().0.iter();
    words.map(|word| u32::from_le_bytes(*word))
}

/// ChaCha20's quarter round.
fn quarter(a: u32, b: u32, c: u32, d: u32) -> (u32, u32, u32, u32) {
    let a = a.wrapping_add(b);
    let d = (d ^ a).rotate_left(16);
    let c = c.wrapping_add(d);
    let b = (b ^ c).rotate_left(12);
    let a = a.wrapping_add(b);
    let d = (d ^ a).rotate_left(8);
    let c = c.wrapping_add(d);
    let b = (b ^ c).rotate_left(7);
    (a, b, c, d)
}

/// Two rounds: the columns, then the diagonals.
fn double_round(words: Words) -> Words {
    let [x0, x1, x2, x3, x4, x5, x6, x7, x8, x9, x10, x11, x12, x13, x14, x15] = words;
    let (x0, x4, x8, x12) = quarter(x0, x4, x8, x12);
    let (x1, x5, x9, x13) = quarter(x1, x5, x9, x13);
    let (x2, x6, x10, x14) = quarter(x2, x6, x10, x14);
    let (x3, x7, x11, x15) = quarter(x3, x7, x11, x15);
    let (x0, x5, x10, x15) = quarter(x0, x5, x10, x15);
    let (x1, x6, x11, x12) = quarter(x1, x6, x11, x12);
    let (x2, x7, x8, x13) = quarter(x2, x7, x8, x13);
    let (x3, x4, x9, x14) = quarter(x3, x4, x9, x14);
    [x0, x1, x2, x3, x4, x5, x6, x7, x8, x9, x10, x11, x12, x13, x14, x15]
}

/// ChaCha20's twenty rounds, as ten double rounds.
fn twenty_rounds(words: Words) -> Words {
    let after_four = double_round(double_round(words));
    let after_eight = double_round(double_round(after_four));
    let after_twelve = double_round(double_round(after_eight));
    let after_sixteen = double_round(double_round(after_twelve));
    double_round(double_round(after_sixteen))
}

/// One block of ChaCha20's stream.
fn block(key: &KeyMaterial, counter: u32, nonce: &Nonce) -> Block {
    let mut start = Words::default();
    let words = EXPAND
        .into_iter()
        .chain(words_of(&key.0))
        .chain(iter::once(counter))
        .chain(words_of(&nonce.0));
    for (place, word) in start.iter_mut().zip(words) {
        *place = word;
    }
    let mut bytes = [0; size_of::<Block>()];
    let places = bytes.as_chunks_mut::<{ size_of::<u32>() }>().0.iter_mut();
    for (place, (word, first)) in places.zip(twenty_rounds(start).into_iter().zip(start)) {
        *place = word.wrapping_add(first).to_le_bytes();
    }
    bytes
}

/// These bytes under ChaCha20's stream from this counter on, which both seals and opens them.
fn cipher(key: &KeyMaterial, nonce: &Nonce, first: u32, input: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut counter = first;
    for chunk in input.chunks(size_of::<Block>()) {
        let stream = block(key, counter, nonce);
        out.extend(chunk.iter().zip(stream).map(|(byte, mask)| byte ^ mask));
        counter = counter.wrapping_add(1);
    }
    out
}

/// A number of up to 130 bits in Poly1305's five limbs of 26. Each limb has a `u128` to itself, so no sum
/// or product of limbs comes near its top.
type Limbs = (u128, u128, u128, u128, u128);

/// The bits of one limb.
fn limb(number: u128) -> u128 {
    number & 0x3ffffff
}

fn limbs_of(number: u128) -> Limbs {
    (
        limb(number),
        limb(number >> 26),
        limb(number >> 52),
        limb(number >> 78),
        number >> 104,
    )
}

/// `(h * r) mod 2^130 - 5`, its limbs carried back under 26 bits but for the second, as Poly1305 needs.
fn times(h: Limbs, r: Limbs) -> Limbs {
    let (held0, held1, held2, held3, held4) = h;
    let (r0, r1, r2, r3, r4) = r;
    let (s1, s2, s3, s4) = (
        r1.wrapping_mul(5),
        r2.wrapping_mul(5),
        r3.wrapping_mul(5),
        r4.wrapping_mul(5),
    );
    let sum = |one: u128, two: u128, three: u128, four: u128, five: u128| {
        one.wrapping_add(two)
            .wrapping_add(three)
            .wrapping_add(four)
            .wrapping_add(five)
    };
    let d0 = sum(
        held0.wrapping_mul(r0),
        held1.wrapping_mul(s4),
        held2.wrapping_mul(s3),
        held3.wrapping_mul(s2),
        held4.wrapping_mul(s1),
    );
    let d1 = sum(
        held0.wrapping_mul(r1),
        held1.wrapping_mul(r0),
        held2.wrapping_mul(s4),
        held3.wrapping_mul(s3),
        held4.wrapping_mul(s2),
    );
    let d2 = sum(
        held0.wrapping_mul(r2),
        held1.wrapping_mul(r1),
        held2.wrapping_mul(r0),
        held3.wrapping_mul(s4),
        held4.wrapping_mul(s3),
    );
    let d3 = sum(
        held0.wrapping_mul(r3),
        held1.wrapping_mul(r2),
        held2.wrapping_mul(r1),
        held3.wrapping_mul(r0),
        held4.wrapping_mul(s4),
    );
    let d4 = sum(
        held0.wrapping_mul(r4),
        held1.wrapping_mul(r3),
        held2.wrapping_mul(r2),
        held3.wrapping_mul(r1),
        held4.wrapping_mul(r0),
    );
    let d1 = d1.wrapping_add(d0 >> 26);
    let d2 = d2.wrapping_add(d1 >> 26);
    let d3 = d3.wrapping_add(d2 >> 26);
    let d4 = d4.wrapping_add(d3 >> 26);
    let held0 = limb(d0).wrapping_add((d4 >> 26).wrapping_mul(5));
    let held1 = limb(d1).wrapping_add(held0 >> 26);
    (limb(held0), held1, limb(d2), limb(d3), limb(d4))
}

/// The low 128 bits of `h mod 2^130 - 5`.
fn low_bits_reduced(h: Limbs) -> u128 {
    let (held0, held1, held2, held3, held4) = h;
    let held2 = held2.wrapping_add(held1 >> 26);
    let held3 = held3.wrapping_add(held2 >> 26);
    let held4 = held4.wrapping_add(held3 >> 26);
    let held0 = held0.wrapping_add((held4 >> 26).wrapping_mul(5));
    let held1 = limb(held1).wrapping_add(held0 >> 26);
    let (held0, held2, held3, held4) = (limb(held0), limb(held2), limb(held3), limb(held4));
    // h + 5, and whether that passes 2^130, which says h is at or past the modulus. Chosen by a mask, so
    // the time this takes does not depend on which it is.
    let g0 = held0.wrapping_add(1_u128.wrapping_mul(5));
    let g1 = held1.wrapping_add(g0 >> 26);
    let g2 = held2.wrapping_add(g1 >> 26);
    let g3 = held3.wrapping_add(g2 >> 26);
    let g4 = held4.wrapping_add(g3 >> 26);
    let past = (g4 >> 26).wrapping_neg();
    let chosen = |h: u128, g: u128| (h & !past) | (limb(g) & past);
    chosen(held0, g0)
        .wrapping_add(chosen(held1, g1) << 26)
        .wrapping_add(chosen(held2, g2) << 52)
        .wrapping_add(chosen(held3, g3) << 78)
        .wrapping_add(chosen(held4, g4) << 104)
}

/// Poly1305 of a message that is whole blocks, as an AEAD's always is, under a key of two halves.
fn poly1305(key: &Block, message: &[u8]) -> Tag {
    let mut halves = key
        .as_chunks::<{ size_of::<Tag>() }>()
        .0
        .iter()
        .map(|half| u128::from_le_bytes(*half));
    let r = limbs_of(halves.next().unwrap_or(0) & 0x0ffffffc_0ffffffc_0ffffffc_0fffffff);
    let pad = halves.next().unwrap_or(0);
    let mut h: Limbs = (0, 0, 0, 0, 0);
    for one in message.as_chunks::<{ size_of::<Tag>() }>().0 {
        let (m0, m1, m2, m3, m4) = limbs_of(u128::from_le_bytes(*one));
        // The bit past a whole block's end, which goes on top of the fifth limb.
        let m4 = m4 | 0x1000000;
        let (held0, held1, held2, held3, held4) = h;
        h = times(
            (
                held0.wrapping_add(m0),
                held1.wrapping_add(m1),
                held2.wrapping_add(m2),
                held3.wrapping_add(m3),
                held4.wrapping_add(m4),
            ),
            r,
        );
    }
    low_bits_reduced(h).wrapping_add(pad).to_le_bytes()
}

/// Zeros up to the end of a Poly1305 block.
fn pad_to_a_block(message: &mut Vec<u8>) {
    while !message.as_chunks::<{ size_of::<Tag>() }>().1.is_empty() {
        message.push(0);
    }
}

fn length_bytes(bytes: &[u8]) -> [u8; size_of::<u64>()] {
    u64::try_from(bytes.len()).unwrap_or(u64::MAX).to_le_bytes()
}

/// The tag over what is bound and the ciphertext, under the stream's block 0.
fn tag_of(key: &KeyMaterial, nonce: &Nonce, bound: &[u8], ciphertext: &[u8]) -> Tag {
    let mut message = bound.to_vec();
    pad_to_a_block(&mut message);
    message.extend_from_slice(ciphertext);
    pad_to_a_block(&mut message);
    message.extend(length_bytes(bound));
    message.extend(length_bytes(ciphertext));
    poly1305(&block(key, 0, nonce), &message)
}
