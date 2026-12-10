//! SHA-256, the obligation hash a proof names and a stored proof is held under (S-VERIFY-03,
//! S-VERIFY-04), and the library's digest (S-IR-02). It takes bytes and gives a hash, with no state and
//! no clock.

use alloc::string::String;
use alloc::vec::Vec;
use core::mem::size_of;

/// The round constants.
const ROUNDS: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98,
    0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786,
    0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8,
    0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
    0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819,
    0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a,
    0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
    0xc67178f2,
];

/*~ verus! { ~*/

/// The state before any byte is read.
const START: [u32; 8] = [
    0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
];

/*~ } ~*/

/// One block's worth of padding: a one bit and then zeros. Its length is the block's.
const PADDING: [u8; 64] = [
    0x80, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
];

/// What a hash is written in.
const HEX_DIGITS: [char; 16] = [
    '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', 'a', 'b', 'c', 'd', 'e', 'f',
];

/*~ data { ~*/

/// A SHA-256 hash: the state's words, as bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Hash(pub [u8; START.len() * size_of::<u32>()]);

/*~ } ~*/

/// These bytes in lower-case hex, the one way temper-v2 writes bytes as hex; [`bytes_of_hex`] reads it back.
pub fn hex_of(bytes: &[u8]) -> String {
    let mut text = String::new();
    for byte in bytes {
        text.extend(HEX_DIGITS.get(usize::from(byte >> 4)));
        text.extend(HEX_DIGITS.get(usize::from(byte & 0x0f)));
    }
    text
}

/// The bytes this lower-case hex is, and nothing for anything else.
pub fn bytes_of_hex(text: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut high = None;
    for letter in text.chars() {
        let digit = HEX_DIGITS.iter().position(|known| *known == letter)?;
        let digit = u8::try_from(digit).ok()?;
        high = match high {
            None => Some(digit),
            Some(held) => {
                bytes.push(held << 4 | digit);
                None
            }
        };
    }
    high.is_none().then_some(bytes)
}

impl Hash {
    /// The hash in lower-case hex.
    pub fn hex(&self) -> String {
        hex_of(&self.0)
    }

    /// The hash this lower-case hex is, and nothing for anything else.
    pub fn of_hex(text: &str) -> Option<Self> {
        bytes_of_hex(text)?.try_into().ok().map(Self)
    }
}

/// A bundle's content hash, in hex. It is taken over the IR's canonical form, which starts with the encoding's
/// version, so the version, and the Temper library it versions, is inside the hash.
pub fn bundle_hash(bundle: &[u8]) -> String {
    bundle_hash_under(crate::encoding::IR_VERSION, bundle)
}

/// A bundle's content hash as a release at this encoding version took it. It is the bundle's alone: files given beside
/// it under `parent/`, as the version it replaces, are admission's evidence and no part of it (`crate::bundle::split`),
/// so the hash admission keys its verdict by and the one a node finds it under are one hash, however it was given.
pub fn bundle_hash_under(version: crate::encoding::IrVersion, bundle: &[u8]) -> String {
    sha256(crate::encoding::bytes_under(version, &crate::bundle::split(bundle).bundle).as_slice()).hex()
}

/// Incremental SHA-256 hasher for streaming bytes without buffering the whole payload in memory (S-READ-08).
#[derive(Clone, Debug)]
pub struct Sha256 {
    state: [u32; START.len()],
    tail: [u8; PADDING.len()],
    tail_len: usize,
    total_bytes: u64,
}

impl Default for Sha256 {
    fn default() -> Self {
        Self::new()
    }
}

impl Sha256 {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            state: START,
            tail: [0u8; PADDING.len()],
            tail_len: 0,
            total_bytes: 0,
        }
    }

    /// Feeds the next chunk of bytes into the running digest.
    pub fn update(&mut self, mut bytes: &[u8]) {
        self.total_bytes = self
            .total_bytes
            .saturating_add(u64::try_from(bytes.len()).unwrap_or(u64::MAX));
        if self.tail_len > 0 {
            let need = PADDING.len().saturating_sub(self.tail_len);
            let take = bytes.len().min(need);
            if let (Some(dst), Some(src)) = (
                self.tail.get_mut(self.tail_len..self.tail_len.saturating_add(take)),
                bytes.get(..take),
            ) {
                dst.copy_from_slice(src);
            }
            self.tail_len = self.tail_len.saturating_add(take);
            bytes = bytes.get(take..).unwrap_or_default();
            if self.tail_len == PADDING.len() {
                self.state = one_block(self.state, &self.tail);
                self.tail_len = 0;
            }
        }
        let (blocks, rest) = bytes.as_chunks::<{ PADDING.len() }>();
        for block in blocks {
            self.state = one_block(self.state, block);
        }
        if !rest.is_empty() {
            if let Some(dst) = self.tail.get_mut(..rest.len()) {
                dst.copy_from_slice(rest);
            }
            self.tail_len = rest.len();
        }
    }

    /// Finishes the digest and returns the 32-byte SHA-256 hash.
    #[must_use]
    pub fn finish(mut self) -> Hash {
        let rest = self.tail.get(..self.tail_len).unwrap_or_default();
        let bits = self.total_bytes.wrapping_mul(u64::from(u8::BITS));
        let mut last = [0u8; PADDING.len() + PADDING.len()];
        for (place, byte) in last.iter_mut().zip(rest.iter().chain(PADDING.first())) {
            *place = *byte;
        }
        let room = PADDING.len().saturating_sub(size_of::<u64>());
        let (end, length_at) = if rest.len() < room {
            (PADDING.len(), room)
        } else {
            (last.len(), PADDING.len().saturating_add(room))
        };
        for (place, byte) in last.iter_mut().skip(length_at).zip(bits.to_be_bytes()) {
            *place = byte;
        }
        for block in last.get(..end).unwrap_or(&last).as_chunks::<{ PADDING.len() }>().0 {
            self.state = one_block(self.state, block);
        }
        let mut hash = [0u8; START.len() * size_of::<u32>()];
        for (place, word) in hash
            .as_chunks_mut::<{ size_of::<u32>() }>()
            .0
            .iter_mut()
            .zip(self.state)
        {
            *place = word.to_be_bytes();
        }
        Hash(hash)
    }
}

/// The SHA-256 of these bytes.
pub fn sha256(bytes: &[u8]) -> Hash {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher.finish()
}

/// The words of a block, and of the schedule at each turn of it.
type Words = [u32; words_of_a_block()];

/// How many words a block holds.
const fn words_of_a_block() -> usize {
    match PADDING.len().checked_div(size_of::<u32>()) {
        Some(words) => words,
        None => 0,
    }
}

/// The schedule's next words, from its last: each is made from the words 16, 15, 7 and 2 places back.
fn next_words(words: Words) -> Words {
    let [w0, w1, w2, w3, w4, w5, w6, w7, w8, w9, w10, w11, w12, w13, w14, w15] = words;
    let n0 = word_after(w0, w1, w9, w14);
    let n1 = word_after(w1, w2, w10, w15);
    let n2 = word_after(w2, w3, w11, n0);
    let n3 = word_after(w3, w4, w12, n1);
    let n4 = word_after(w4, w5, w13, n2);
    let n5 = word_after(w5, w6, w14, n3);
    let n6 = word_after(w6, w7, w15, n4);
    let n7 = word_after(w7, w8, n0, n5);
    let n8 = word_after(w8, w9, n1, n6);
    let n9 = word_after(w9, w10, n2, n7);
    let n10 = word_after(w10, w11, n3, n8);
    let n11 = word_after(w11, w12, n4, n9);
    let n12 = word_after(w12, w13, n5, n10);
    let n13 = word_after(w13, w14, n6, n11);
    let n14 = word_after(w14, w15, n7, n12);
    let n15 = word_after(w15, n0, n8, n13);
    [n0, n1, n2, n3, n4, n5, n6, n7, n8, n9, n10, n11, n12, n13, n14, n15]
}

/// A word of the schedule, from those 16, 15, 7 and 2 places back.
fn word_after(w16: u32, w15: u32, w7: u32, w2: u32) -> u32 {
    let small0 = w15.rotate_right(7) ^ w15.rotate_right(18) ^ (w15 >> 3);
    let small1 = w2.rotate_right(17) ^ w2.rotate_right(19) ^ (w2 >> 10);
    w16.wrapping_add(small0).wrapping_add(w7).wrapping_add(small1)
}

/// One round, with the state's words in the places this round has them, and what it adds of the block. Taking turns
/// at the places does what shifting the eight of them along would, with nothing moved.
fn round((a, b, c): (u32, u32, u32), d: &mut u32, (e, f, g): (u32, u32, u32), h: &mut u32, added: u32) {
    let big1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
    let choice = (e & f) ^ (!e & g);
    let first = h.wrapping_add(big1).wrapping_add(choice).wrapping_add(added);
    let big0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
    let majority = (a & b) ^ (a & c) ^ (b & c);
    *d = d.wrapping_add(first);
    *h = first.wrapping_add(big0.wrapping_add(majority));
}

fn one_block(state: [u32; START.len()], block: &[u8; PADDING.len()]) -> [u32; START.len()] {
    let mut words: Words = Default::default();
    for (place, word) in words.iter_mut().zip(block.as_chunks::<{ size_of::<u32>() }>().0) {
        *place = u32::from_be_bytes(*word);
    }
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
    for constants in ROUNDS.as_chunks::<{ words_of_a_block() }>().0 {
        let [k0, k1, k2, k3, k4, k5, k6, k7, k8, k9, k10, k11, k12, k13, k14, k15] = *constants;
        let [w0, w1, w2, w3, w4, w5, w6, w7, w8, w9, w10, w11, w12, w13, w14, w15] = words;
        round((a, b, c), &mut d, (e, f, g), &mut h, k0.wrapping_add(w0));
        round((h, a, b), &mut c, (d, e, f), &mut g, k1.wrapping_add(w1));
        round((g, h, a), &mut b, (c, d, e), &mut f, k2.wrapping_add(w2));
        round((f, g, h), &mut a, (b, c, d), &mut e, k3.wrapping_add(w3));
        round((e, f, g), &mut h, (a, b, c), &mut d, k4.wrapping_add(w4));
        round((d, e, f), &mut g, (h, a, b), &mut c, k5.wrapping_add(w5));
        round((c, d, e), &mut f, (g, h, a), &mut b, k6.wrapping_add(w6));
        round((b, c, d), &mut e, (f, g, h), &mut a, k7.wrapping_add(w7));
        round((a, b, c), &mut d, (e, f, g), &mut h, k8.wrapping_add(w8));
        round((h, a, b), &mut c, (d, e, f), &mut g, k9.wrapping_add(w9));
        round((g, h, a), &mut b, (c, d, e), &mut f, k10.wrapping_add(w10));
        round((f, g, h), &mut a, (b, c, d), &mut e, k11.wrapping_add(w11));
        round((e, f, g), &mut h, (a, b, c), &mut d, k12.wrapping_add(w12));
        round((d, e, f), &mut g, (h, a, b), &mut c, k13.wrapping_add(w13));
        round((c, d, e), &mut f, (g, h, a), &mut b, k14.wrapping_add(w14));
        round((b, c, d), &mut e, (f, g, h), &mut a, k15.wrapping_add(w15));
        words = next_words(words);
    }
    let [s0, s1, s2, s3, s4, s5, s6, s7] = state;
    [
        s0.wrapping_add(a),
        s1.wrapping_add(b),
        s2.wrapping_add(c),
        s3.wrapping_add(d),
        s4.wrapping_add(e),
        s5.wrapping_add(f),
        s6.wrapping_add(g),
        s7.wrapping_add(h),
    ]
}
