//! Deterministic and passthrough entropy sources.

use super::{Entropy, SeededEntropy, SystemEntropy};

use std::sync::{Mutex, PoisonError};

impl SeededEntropy {
    /// A generator derived from `seed`.
    #[must_use]
    #[inline]
    pub fn new(seed: u64) -> Self {
        // SplitMix64 expands one word into the four xoshiro needs. Seeding
        // xoshiro directly from a small integer leaves too many zero bits and
        // produces a poor first few outputs.
        let mut z = seed;
        let mut next = || {
            z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut x = z;
            x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            x ^ x.wrapping_shr(31)
        };
        Self {
            state: Mutex::new([next(), next(), next(), next()]),
        }
    }
}

impl Entropy for SeededEntropy {
    #[inline]
    fn fill(&self, dst: &mut [u8]) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let words: &mut [u64; 4] = &mut state;
        for chunk in dst.chunks_mut(8) {
            // xoshiro256**
            let result = words[1].wrapping_mul(5).rotate_left(7).wrapping_mul(9);
            let shifted = words[1].wrapping_shl(17);
            words[2] ^= words[0];
            words[3] ^= words[1];
            words[1] ^= words[2];
            words[0] ^= words[3];
            words[2] ^= shifted;
            words[3] = words[3].rotate_left(45);
            for (byte, shift) in chunk.iter_mut().zip((0..64).step_by(8)) {
                // The mask proves this conversion always fits in one byte.
                *byte = u8::try_from(result.wrapping_shr(shift) & 0xff).unwrap_or_default();
            }
        }
        drop(state);
    }
}

impl SystemEntropy {
    /// A generator seeded from this process's `RandomState`.
    #[must_use]
    #[inline]
    pub fn new() -> Self {
        use core::hash::{BuildHasher as _, Hasher as _};
        use std::hash::RandomState;

        // `RandomState` keys are seeded from the OS per process, and each
        // `new()` perturbs them, so this differs between runs and between
        // calls. Hashing nothing simply extracts the key material.
        #[expect(
            nondeterministic_random_hash_state,
            reason = "SystemEntropy deliberately extracts a nondeterministic seed from std hash keys."
        )]
        let seed = {
            let mut hasher = RandomState::new().build_hasher();
            hasher.write_u64(0);
            hasher.finish()
        };
        Self {
            inner: SeededEntropy::new(seed),
        }
    }
}

impl Default for SystemEntropy {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl Entropy for SystemEntropy {
    #[inline]
    fn fill(&self, dst: &mut [u8]) {
        self.inner.fill(dst);
    }

    #[inline]
    fn is_the_machines(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests;
