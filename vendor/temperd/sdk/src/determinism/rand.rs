//! Deterministic replacements for random number generation.

use crate::determinism::{config, Entropy};
use alloc::sync::Arc;
use core::{mem, ops::Range};

/// Generate each integer implementation with its native width and little-endian mapping.
macro_rules! impl_random_int {
    ($($ty:ty),* $(,)?) => {
        $(impl Random for $ty {
            #[inline]
            fn draw(entropy: &dyn Entropy) -> Self {
                let mut bytes = [0_u8; mem::size_of::<$ty>()];
                entropy.fill(&mut bytes);
                // Fold explicit little-endian bytes without depending on host byte order.
                // Each half-byte conversion fits even in i8; the low bit restores
                // the complete two's-complement byte before it is shifted in.
                bytes.into_iter().rev().fold(0, |value: $ty, byte| {
                    let high = <$ty>::try_from(byte >> 1_u8).unwrap_or_default();
                    value.wrapping_shl(8) | high.wrapping_shl(1) | <$ty>::from(byte & 1 != 0)
                })
            }
        })*
    };
}

impl_random_int!(u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize);

/// A type that can be produced from random bytes.
///
/// The mapping from bytes to value is part of the crate's reproducibility
/// contract and will not change within a major version.
pub trait Random: Sized {
    /// Draw a value from `entropy`.
    fn draw(entropy: &dyn Entropy) -> Self;
}

impl Random for bool {
    #[inline]
    fn draw(entropy: &dyn Entropy) -> Self {
        // Low bit of a byte, matching the usual convention.
        u8::draw(entropy) & 1 == 1
    }
}

impl Random for f32 {
    /// Uniform in `[0, 1)`.
    #[inline]
    fn draw(entropy: &dyn Entropy) -> Self {
        // 24 bits is the f32 significand, so every value is exactly
        // representable and the distribution has no gaps.
        let numerator = u32::draw(entropy) >> 8_u32;
        if numerator == 0 {
            return 0.0;
        }
        let highest = 31_u32.saturating_sub(numerator.leading_zeros());
        let exponent = highest.saturating_add(103);
        let fraction =
            (numerator ^ 1_u32.wrapping_shl(highest)).wrapping_shl(23_u32.saturating_sub(highest));
        Self::from_bits(exponent.wrapping_shl(23) | fraction)
    }
}

impl Random for f64 {
    /// Uniform in `[0, 1)`.
    #[inline]
    fn draw(entropy: &dyn Entropy) -> Self {
        let numerator = u64::draw(entropy) >> 11_u32;
        if numerator == 0 {
            return 0.0;
        }
        let highest = 63_u32.saturating_sub(numerator.leading_zeros());
        let exponent = u64::from(highest).saturating_add(970);
        let fraction =
            (numerator ^ 1_u64.wrapping_shl(highest)).wrapping_shl(52_u32.saturating_sub(highest));
        Self::from_bits(exponent.wrapping_shl(52) | fraction)
    }
}

impl<const N: usize> Random for [u8; N] {
    #[inline]
    fn draw(entropy: &dyn Entropy) -> Self {
        let mut bytes = [0_u8; N];
        entropy.fill(&mut bytes);
        bytes
    }
}

/// The generator handle returned by [`rng`].
#[derive(Debug, Clone)]
pub struct ScopedRng {
    /// The captured entropy source, retained when the originating scope ends.
    entropy: Arc<dyn Entropy>,
}

impl ScopedRng {
    /// Draw a `u64` uniformly below `bound`.
    ///
    /// Uses Lemire's method with rejection, so the result is exactly uniform
    /// rather than merely close to it — modulo bias would make a replay diverge
    /// from a real run in a way that is very hard to notice.
    ///
    /// # Panics
    /// If `bound` is zero.
    #[must_use]
    #[inline]
    pub fn below(&self, bound: u64) -> u64 {
        assert!(bound > 0, "bound must be non-zero");
        // The assertion above rejects the only failing divisor before either
        // checked remainder is evaluated.
        let remainder = u64::MAX.checked_rem(bound).unwrap_or_default();
        let zone = u64::MAX.saturating_sub(remainder);
        loop {
            let value: u64 = self.draw();
            if value < zone {
                return value.checked_rem(bound).unwrap_or_default();
            }
        }
    }

    /// Draw a value.
    #[must_use]
    #[inline]
    pub fn draw<T>(&self) -> T
    where
        T: Random,
    {
        T::draw(self.entropy.as_ref())
    }

    /// Fill `dst` with random bytes.
    #[inline]
    pub fn fill_bytes(&self, dst: &mut [u8]) {
        self.entropy.fill(dst);
    }

    /// Draw a `u64` uniformly from `range`.
    ///
    /// # Panics
    /// If `range` is empty.
    #[must_use]
    #[inline]
    pub fn in_range(&self, range: Range<u64>) -> u64 {
        assert!(!range.is_empty(), "range must be non-empty");
        // A nonempty range proves both operations fit in u64.
        range
            .start
            .saturating_add(self.below(range.end.saturating_sub(range.start)))
    }

    /// Shuffle `slice` in place.
    ///
    /// A Fisher-Yates shuffle driven by this generator, so the permutation is
    /// reproducible. Shuffling with a nondeterministic generator is a common
    /// and easily missed source of irreproducible output.
    #[inline]
    pub fn shuffle<T>(&self, slice: &mut [T]) {
        for i in (1..slice.len()).rev() {
            // A slice length fits in usize, and supported targets have at most
            // 64-bit pointers. The sampled index is bounded by the original i.
            let upper = u64::try_from(i).unwrap_or(u64::MAX).saturating_add(1);
            let j = usize::try_from(self.below(upper)).unwrap_or(i);
            slice.swap(i, j);
        }
    }
}

/// A deterministic replacement for `rand::random`.
///
/// Draws from the configuration installed by [`crate::determinism::scope`] or
/// [`crate::determinism::install`], or passthrough entropy by default.
#[track_caller]
#[must_use]
#[inline]
pub fn random<T>() -> T
where
    T: Random,
{
    T::draw(config().entropy.as_ref())
}

/// A deterministic replacement for `rand::rng` / `rand::thread_rng`.
#[track_caller]
#[must_use]
#[inline]
pub fn rng() -> ScopedRng {
    ScopedRng {
        entropy: config().entropy,
    }
}

#[cfg(test)]
mod tests;
