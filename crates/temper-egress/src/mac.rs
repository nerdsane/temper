//! HMAC (RFC 2104) over SHA-256 or SHA-1, the two digests an inbound route's signature is checked with (S-DOOR-05).
//! SHA-1 is here only because Vercel signs its webhooks with HMAC-SHA1; HMAC-SHA1 has no known forgery, which is all
//! a route's check needs of it.

use temper_ir::hash::sha256;
use temper_ir::kinds::door::Digest;

/// The bytes of one digest's block, which both digests share.
const BLOCK: usize = 64;

/// HMAC of this message under this key, with this digest.
pub fn hmac(digest: Digest, key: &[u8], message: &[u8]) -> Vec<u8> {
    let hash = |bytes: &[u8]| match digest {
        Digest::Sha256 => sha256(bytes).0.to_vec(),
        Digest::Sha1 => sha1(bytes).to_vec(),
    };
    let mut block = [0u8; BLOCK];
    let hashed;
    let key = if key.len() > BLOCK {
        hashed = hash(key);
        hashed.as_slice()
    } else {
        key
    };
    for (place, byte) in block.iter_mut().zip(key) {
        *place = *byte;
    }
    let padded = |pad: u8| block.iter().map(|byte| byte ^ pad).collect::<Vec<u8>>();
    let mut inner = padded(0x36);
    inner.extend_from_slice(message);
    let mut outer = padded(0x5c);
    outer.extend_from_slice(&hash(&inner));
    hash(&outer)
}

/// SHA-1 of these bytes (FIPS 180-4, section 6.1).
fn sha1(message: &[u8]) -> [u8; 20] {
    let mut state: [u32; 5] = [0x6745_2301, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476, 0xc3d2_e1f0];
    let mut padded = message.to_vec();
    padded.push(0x80);
    while padded.len() % BLOCK != BLOCK - 8 {
        padded.push(0);
    }
    let bits = u64::try_from(message.len()).unwrap_or(u64::MAX).wrapping_mul(8);
    padded.extend_from_slice(&bits.to_be_bytes());
    for chunk in padded.as_chunks::<BLOCK>().0 {
        let mut words = [0u32; 80];
        for (word, bytes) in words.iter_mut().zip(chunk.as_chunks::<4>().0) {
            *word = u32::from_be_bytes(*bytes);
        }
        for at in 16_usize..80 {
            let back = |by: usize| words[at.wrapping_sub(by)];
            words[at] = (back(3) ^ back(8) ^ back(14) ^ back(16)).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = state;
        for (at, word) in words.iter().enumerate() {
            let (mixed, constant) = match at {
                0..=19 => ((b & c) | (!b & d), 0x5a82_7999),
                20..=39 => (b ^ c ^ d, 0x6ed9_eba1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8f1b_bcdc),
                _ => (b ^ c ^ d, 0xca62_c1d6),
            };
            let next = a
                .rotate_left(5)
                .wrapping_add(mixed)
                .wrapping_add(e)
                .wrapping_add(constant)
                .wrapping_add(*word);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = next;
        }
        for (held, added) in state.iter_mut().zip([a, b, c, d, e]) {
            *held = held.wrapping_add(added);
        }
    }
    let mut out = [0u8; 20];
    for (bytes, word) in out.as_chunks_mut::<4>().0.iter_mut().zip(state) {
        bytes.copy_from_slice(&word.to_be_bytes());
    }
    out
}
