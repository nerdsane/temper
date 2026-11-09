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

/// The state before any byte is read.
const START: [u32; 8] = [
    0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
];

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

/*~ verus! { ~*/

/// What a hash holds: the state's words, as bytes.
const HASH_BYTES: usize = 32;

/*~ } ~*/

const _: () = assert!(HASH_BYTES == START.len() * size_of::<u32>());

/*~ data { ~*/

/// A SHA-256 hash.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Hash(pub [u8; HASH_BYTES]);

/*~ } ~*/

/// These bytes in lower-case hex.
pub(crate) fn hex_of(bytes: &[u8]) -> String {
    let mut text = String::new();
    for byte in bytes {
        text.extend(HEX_DIGITS.get(usize::from(byte >> 4)));
        text.extend(HEX_DIGITS.get(usize::from(byte & 0x0f)));
    }
    text
}

/// The bytes this lower-case hex is, and nothing for anything else.
pub(crate) fn bytes_of_hex(text: &str) -> Option<Vec<u8>> {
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
}

/// A bundle's content hash, in hex. It is taken over the IR's canonical form, which starts with the encoding's
/// version, so the version, and the Temper library it versions, is inside the hash.
pub fn bundle_hash(bundle: &[u8]) -> String {
    sha256(crate::encoding::to_ir_bytes(&bundle.to_vec()).as_slice()).hex()
}

/// The SHA-256 of these bytes.
pub fn sha256(bytes: &[u8]) -> Hash {
    let mut message = bytes.to_vec();
    let bits = u64::try_from(bytes.len())
        .unwrap_or(u64::MAX)
        .wrapping_mul(u64::from(u8::BITS));
    // A one bit, then zeros up to where the length still fits in the last block.
    let room = PADDING.len().saturating_sub(size_of::<u64>());
    let used = bytes.as_chunks::<{ PADDING.len() }>().1.len().saturating_add(1);
    let zeros = if used <= room {
        room.saturating_sub(used)
    } else {
        PADDING.len().saturating_add(room).saturating_sub(used)
    };
    message.extend(PADDING.iter().take(zeros.saturating_add(1)));
    message.extend(bits.to_be_bytes());

    let mut state = START;
    for block in message.as_chunks::<{ PADDING.len() }>().0 {
        state = one_block(state, block);
    }
    let mut hash = [0u8; HASH_BYTES];
    for (place, word) in hash.as_chunks_mut::<{ size_of::<u32>() }>().0.iter_mut().zip(state) {
        *place = word.to_be_bytes();
    }
    Hash(hash)
}

fn one_block(state: [u32; START.len()], block: &[u8; PADDING.len()]) -> [u32; START.len()] {
    let mut schedule: Vec<u32> = Vec::new();
    for word in block.as_chunks::<{ size_of::<u32>() }>().0 {
        schedule.push(u32::from_be_bytes(*word));
    }
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
    for (round, constant) in ROUNDS.iter().enumerate() {
        let scheduled = match schedule.get(round) {
            Some(word) => *word,
            // The word 16, 15, 7 and 2 places back, by where they sit in the last 16.
            None => {
                let word = match schedule.as_slice() {
                    [.., w16, w15, _, _, _, _, _, _, _, w7, _, _, _, _, w2, _] => {
                        let small0 = w15.rotate_right(7) ^ w15.rotate_right(18) ^ (w15 >> 3);
                        let small1 = w2.rotate_right(17) ^ w2.rotate_right(19) ^ (w2 >> 10);
                        w16.wrapping_add(small0).wrapping_add(*w7).wrapping_add(small1)
                    }
                    _ => 0,
                };
                schedule.push(word);
                word
            }
        };
        let big1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let choice = (e & f) ^ (!e & g);
        let first = h
            .wrapping_add(big1)
            .wrapping_add(choice)
            .wrapping_add(*constant)
            .wrapping_add(scheduled);
        let big0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let majority = (a & b) ^ (a & c) ^ (b & c);
        let second = big0.wrapping_add(majority);
        h = g;
        g = f;
        f = e;
        e = d.wrapping_add(first);
        d = c;
        c = b;
        b = a;
        a = first.wrapping_add(second);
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
