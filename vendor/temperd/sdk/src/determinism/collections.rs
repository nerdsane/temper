//! Hash collections with reproducible iteration order.
//!
//! # Stable `HashMap`s
//!
//! Use the SDK's `HashMap` to get repeatable key iteration without sorting in unit tests.
//! Seeded scopes make ordering repeatable; passthrough uses std's randomized hashing.
//! The property test uses `proptest` as a dev-dependency:
//!
//! ```toml
//! [dev-dependencies]
//! proptest = { version = "~1.8", default-features = false, features = ["std"] }
//! ```
//!
//! ```rust,test_harness
//! # mod example {
//! use temper_sdk::determinism::collections::HashMap;
//!
//! fn solar_distances() -> HashMap<&'static str, f64> {
//!     HashMap::from([
//!         ("Mercury", 0.4),
//!         ("Venus", 0.7),
//!         ("Earth", 1.0),
//!         ("Mars", 1.5),
//!     ])
//! }
//!
//! fn list_planets(solar_distance: &HashMap<&'static str, f64>) -> Vec<&'static str> {
//!     solar_distance.keys().copied().collect()
//! }
//!
//! fn main() {
//!     let solar_distance = solar_distances();
//!     println!("{:?}", list_planets(&solar_distance));
//! }
//!
//! #[cfg(test)]
//! mod tests {
//!     use super::{list_planets, solar_distances};
//!     use proptest::{prop_assert, prop_assert_eq, proptest};
//!     use temper_sdk::determinism::{scope, Config};
//!
//!     #[test]
//!     fn planet_order_with_seed_25() {
//!         scope(Config::seeded(25), || {
//!             let solar_distance = solar_distances();
//!             assert_eq!(
//!                 list_planets(&solar_distance),
//!                 ["Mercury", "Venus", "Mars", "Earth"],
//!             );
//!         });
//!     }
//!
//!     #[test]
//!     fn planet_order_with_seed_0() {
//!         scope(Config::seeded(0), || {
//!             let solar_distance = solar_distances();
//!             assert_eq!(
//!                 list_planets(&solar_distance),
//!                 ["Mercury", "Earth", "Mars", "Venus"],
//!             );
//!         });
//!     }
//!
//!     proptest! {
//!         #[test]
//!         fn lists_every_planet(
//!             seed in proptest::num::u64::ANY,
//!         ) {
//!             // Give each property case its own seeded configuration. `scope`
//!             // applies it only on this thread and restores the previous
//!             // configuration afterward, so parallel tests cannot overwrite
//!             // each other's seeds. Construct the map inside the scope so it
//!             // captures these seeded hash keys.
//!             let planets = scope(Config::seeded(seed), || {
//!                 let solar_distance = solar_distances();
//!                 list_planets(&solar_distance)
//!             });
//!
//!             prop_assert_eq!(planets.len(), 4);
//!             for planet in ["Mercury", "Venus", "Earth", "Mars"] {
//!                 prop_assert!(planets.contains(&planet));
//!             }
//!         }
//!     }
//! }
//! # }
//! ```
//!
//! The resulting order is not guaranteed to be sorted or insertion order. It is repeatable
//! for identical operations on an identical binary, not guaranteed across Rust
//! or hash-table implementation versions. Do not rely on it as a wire format.
//!

use core::hash::{BuildHasher, Hash, Hasher};
use core::{
    cmp,
    ops::{BitAnd, BitOr, BitXor, Deref, DerefMut, Sub},
};
use std::collections::{hash_map, hash_set, HashMap as StdHashMap, HashSet as StdHashSet};
use std::hash::{DefaultHasher, RandomState as StdRandomState};

/// Delegate each typed write without changing either implementation's byte encoding.
macro_rules! forward_writes {
    ($($method:ident($ty:ty)),* $(,)?) => {
        $(#[inline]
          fn $method(&mut self, value: $ty) {
            match &mut self.0 {
                HasherSource::Standard(hasher) => hasher.$method(value),
                HasherSource::Seeded(hasher) => hasher.$method(value),
            }
        })*
    };
}

/// Hash state captured from the active configuration at construction.
///
/// Passthrough uses the standard library's randomized `RandomState`. Seeded
/// scopes use a separate, reproducible stream of hash keys: constructing maps
/// does not consume the random-value stream. Replay requires the same sequence
/// of collection constructions and operations on the same binary.
#[derive(Debug, Clone)]
pub struct RandomState(StateSource);

/// Selects operating-system-derived keys or the reproducible scoped key stream.
#[derive(Debug, Clone)]
#[expect(
    nondeterministic_random_hash_state,
    reason = "Passthrough hashing uses std randomized state; seeded configurations use reproducible keys."
)]
enum StateSource {
    /// The two reproducible keys captured when a collection is constructed.
    Seeded(u64, u64),
    /// Hashing keys managed by the standard library for passthrough scopes.
    Standard(StdRandomState),
}

impl RandomState {
    /// Capture fresh hash keys from the active configuration.
    ///
    /// Defaults to std's randomized hashing when no configuration is set.
    #[must_use]
    #[expect(
        nondeterministic_random_hash_state,
        reason = "Passthrough hashing uses std randomized state; seeded configurations use reproducible keys."
    )]
    #[inline]
    pub fn new() -> Self {
        super::config().hash_entropy.map_or_else(
            || Self(StateSource::Standard(StdRandomState::new())),
            |entropy| {
                let mut bytes = [0; 16];
                entropy.fill(&mut bytes);
                Self(StateSource::Seeded(
                    u8to64_le(&bytes, 0, 8),
                    u8to64_le(&bytes, 8, 8),
                ))
            },
        )
    }
}

impl Default for RandomState {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl BuildHasher for RandomState {
    type Hasher = ConfiguredHasher;
    #[inline]
    fn build_hasher(&self) -> Self::Hasher {
        ConfiguredHasher(match &self.0 {
            StateSource::Standard(state) => HasherSource::Standard(state.build_hasher()),
            StateSource::Seeded(first_key, second_key) => HasherSource::Seeded(FixedHasher(
                SipHasher13::new_with_keys(*first_key, *second_key),
            )),
        })
    }
}

/// A hasher produced by [`RandomState`].
#[derive(Debug, Clone)]
pub struct ConfiguredHasher(HasherSource);

/// Retains the implementation selected when a collection captured its hash state.
#[derive(Debug, Clone)]
#[expect(
    nondeterministic_default_hasher,
    reason = "Store the std hasher used by passthrough configurations alongside the seeded hasher."
)]
enum HasherSource {
    /// The SDK-owned hasher for reproducible scopes.
    Seeded(FixedHasher),
    /// The standard library's hasher for passthrough scopes.
    Standard(DefaultHasher),
}

impl Hasher for ConfiguredHasher {
    #[inline]
    fn finish(&self) -> u64 {
        match &self.0 {
            HasherSource::Standard(hasher) => hasher.finish(),
            HasherSource::Seeded(hasher) => hasher.finish(),
        }
    }
    forward_writes! {
        write(&[u8]), write_i128(i128), write_i16(i16), write_i32(i32),
        write_i64(i64), write_i8(i8), write_isize(isize), write_u128(u128),
        write_u16(u16), write_u32(u32), write_u64(u64), write_u8(u8), write_usize(usize),
    }
}

/// A `BuildHasher` with a fixed seed.
///
/// This explicit fixed-key hasher ignores configuration. The SDK's collection
/// aliases use [`RandomState`] instead, honoring seeded and passthrough scopes.
///
/// # What is and is not guaranteed
///
/// Iteration order is reproducible **for an identical sequence of operations on
/// an identical binary**. That is enough for flake elimination and for replay.
///
/// It is **not** stable across Rust versions or `hashbrown` upgrades, because
/// the table layout that order falls out of is a std implementation detail.
/// Never persist it, never send it over the wire, and never let it determine a
/// value another system will compare against.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FixedState {
    /// Keeps construction behind the public constructors.
    _private: (),
}

impl FixedState {
    /// The fixed keys. Arbitrary, and part of the reproducibility contract.
    const KEYS: (u64, u64) = (0x243F_6A88_85A3_08D3, 0x1319_8A2E_0370_7344);

    /// Construct a hash state using the SDK's fixed keys.
    #[must_use]
    #[inline]
    pub const fn new() -> Self {
        Self { _private: () }
    }
}

impl BuildHasher for FixedState {
    type Hasher = FixedHasher;

    #[inline]
    fn build_hasher(&self) -> Self::Hasher {
        FixedHasher(SipHasher13::new_with_keys(Self::KEYS.0, Self::KEYS.1))
    }
}

/// The hasher produced by [`FixedState`].
#[derive(Debug, Clone)]
pub struct FixedHasher(SipHasher13);

impl FixedHasher {
    /// Construct a hasher with the SDK's fixed reproducible keys.
    #[must_use]
    #[inline]
    pub fn new() -> Self {
        FixedState::new().build_hasher()
    }
}

impl Default for FixedHasher {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl Hasher for FixedHasher {
    #[inline]
    fn finish(&self) -> u64 {
        self.0.finish()
    }

    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        self.0.write(bytes);
    }
}

/// A standard `HashMap` with configuration-dependent hashing.
///
/// Passthrough uses std's randomized hashing; seeded scopes allow reproducible
/// iteration. The hasher stays with the map even after its scope ends.
/// Wraps std's map, forwarding its operations while providing constructors
/// that capture the active configuration.
#[derive(Debug, Clone)]
#[expect(
    nondeterministic_hash_map_type,
    reason = "The SDK wraps a std map with configuration-controlled hash state."
)]
pub struct HashMap<K, V>(StdHashMap<K, V, RandomState>);

impl<K, V> HashMap<K, V> {
    /// Consume the map and iterate over its keys.
    #[must_use]
    #[inline]
    pub fn into_keys(self) -> hash_map::IntoKeys<K, V> {
        self.0.into_keys()
    }

    /// Consume the map and iterate over its values.
    #[must_use]
    #[inline]
    pub fn into_values(self) -> hash_map::IntoValues<K, V> {
        self.0.into_values()
    }

    /// Construct an empty map using the active configuration.
    #[must_use]
    #[inline]
    pub fn new() -> Self {
        Self::with_hasher(RandomState::new())
    }

    /// Construct a map with room for at least `capacity` entries.
    #[must_use]
    #[inline]
    pub fn with_capacity(capacity: usize) -> Self {
        Self::with_capacity_and_hasher(capacity, RandomState::new())
    }

    /// Construct a preallocated map with previously captured hash state.
    #[must_use]
    #[expect(
        nondeterministic_hash_map_type,
        reason = "The SDK wraps a std map with configuration-controlled hash state."
    )]
    #[inline]
    pub fn with_capacity_and_hasher(capacity: usize, state: RandomState) -> Self {
        Self(StdHashMap::with_capacity_and_hasher(capacity, state))
    }

    /// Construct an empty map with previously captured hash state.
    #[must_use]
    #[expect(
        nondeterministic_hash_map_type,
        reason = "The SDK wraps a std map with configuration-controlled hash state."
    )]
    #[inline]
    pub const fn with_hasher(state: RandomState) -> Self {
        Self(StdHashMap::with_hasher(state))
    }
}

impl<K, V> Default for HashMap<K, V> {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl<K, V> Deref for HashMap<K, V> {
    #[expect(
        nondeterministic_hash_map_type,
        reason = "The SDK wraps a std map with configuration-controlled hash state."
    )]
    type Target = StdHashMap<K, V, RandomState>;
    #[inline]
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<K, V> DerefMut for HashMap<K, V> {
    #[inline]
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<K: Eq + Hash, V, const N: usize> From<[(K, V); N]> for HashMap<K, V> {
    #[inline]
    fn from(entries: [(K, V); N]) -> Self {
        entries.into_iter().collect()
    }
}

impl<K: Eq + Hash, V> FromIterator<(K, V)> for HashMap<K, V> {
    #[inline]
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = (K, V)>,
    {
        Self(iter.into_iter().collect())
    }
}

impl<K: Eq + Hash, V> Extend<(K, V)> for HashMap<K, V> {
    #[inline]
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = (K, V)>,
    {
        self.0.extend(iter);
    }
}

impl<'map, K: Eq + Hash + Copy + 'map, V: Copy + 'map> Extend<(&'map K, &'map V)>
    for HashMap<K, V>
{
    #[inline]
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = (&'map K, &'map V)>,
    {
        self.0.extend(iter);
    }
}

impl<K, V> IntoIterator for HashMap<K, V> {
    type IntoIter = hash_map::IntoIter<K, V>;
    type Item = (K, V);
    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'map, K, V> IntoIterator for &'map HashMap<K, V> {
    type IntoIter = hash_map::Iter<'map, K, V>;
    type Item = (&'map K, &'map V);
    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'map, K, V> IntoIterator for &'map mut HashMap<K, V> {
    type IntoIter = hash_map::IterMut<'map, K, V>;
    type Item = (&'map K, &'map mut V);
    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.0.iter_mut()
    }
}

impl<K: Eq + Hash, V: PartialEq> PartialEq for HashMap<K, V> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl<K: Eq + Hash, V: Eq> Eq for HashMap<K, V> {}

/// A `HashSet` with reproducible iteration order.
///
/// See [`HashMap`].
#[expect(
    nondeterministic_hash_set_type,
    reason = "The SDK supplies configuration-controlled hash state to the std set."
)]
#[derive(Debug, Clone)]
pub struct HashSet<T>(StdHashSet<T, RandomState>);

impl<T> HashSet<T> {
    /// Construct an empty set using the active configuration.
    #[must_use]
    #[inline]
    pub fn new() -> Self {
        Self::with_hasher(RandomState::new())
    }

    /// Construct a set with room for at least `capacity` entries.
    #[must_use]
    #[inline]
    pub fn with_capacity(capacity: usize) -> Self {
        Self::with_capacity_and_hasher(capacity, RandomState::new())
    }

    /// Construct a preallocated set using previously captured hash state.
    #[must_use]
    #[expect(
        nondeterministic_hash_set_type,
        reason = "The SDK supplies configuration-controlled hash state to the std set."
    )]
    #[inline]
    pub fn with_capacity_and_hasher(capacity: usize, state: RandomState) -> Self {
        Self(StdHashSet::with_capacity_and_hasher(capacity, state))
    }

    /// Construct an empty set using previously captured hash state.
    #[must_use]
    #[expect(
        nondeterministic_hash_set_type,
        reason = "The SDK supplies configuration-controlled hash state to the std set."
    )]
    #[inline]
    pub const fn with_hasher(state: RandomState) -> Self {
        Self(StdHashSet::with_hasher(state))
    }
}

impl<T> Default for HashSet<T> {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}
impl<T> Deref for HashSet<T> {
    #[expect(
        nondeterministic_hash_set_type,
        reason = "The SDK supplies configuration-controlled hash state to the std set."
    )]
    type Target = StdHashSet<T, RandomState>;
    #[inline]
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
impl<T> DerefMut for HashSet<T> {
    #[inline]
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}
impl<T: Eq + Hash, const N: usize> From<[T; N]> for HashSet<T> {
    #[inline]
    fn from(entries: [T; N]) -> Self {
        entries.into_iter().collect()
    }
}
impl<T: Eq + Hash> FromIterator<T> for HashSet<T> {
    #[inline]
    fn from_iter<I>(iter: I) -> Self
    where
        I: IntoIterator<Item = T>,
    {
        Self(iter.into_iter().collect())
    }
}
impl<T: Eq + Hash> Extend<T> for HashSet<T> {
    #[inline]
    fn extend<I>(&mut self, iter: I)
    where
        I: IntoIterator<Item = T>,
    {
        self.0.extend(iter);
    }
}
impl<'set, T: Eq + Hash + Copy + 'set> Extend<&'set T> for HashSet<T> {
    #[inline]
    fn extend<I>(&mut self, iter: I)
    where
        I: IntoIterator<Item = &'set T>,
    {
        self.0.extend(iter);
    }
}
impl<T> IntoIterator for HashSet<T> {
    type IntoIter = hash_set::IntoIter<T>;
    type Item = T;
    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}
impl<'set, T> IntoIterator for &'set HashSet<T> {
    type IntoIter = hash_set::Iter<'set, T>;
    type Item = &'set T;
    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}
impl<T: Eq + Hash> PartialEq for HashSet<T> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}
impl<T: Eq + Hash> Eq for HashSet<T> {}

/// The SDK-owned hash construction used by seeded and fixed-key collections.
///
/// The collections themselves wrap std. Passthrough scopes also use std's
/// hasher, but seeded scopes need a hasher accepting explicit keys. The public
/// `DefaultHasher` constructors do not accept keys, and std does not guarantee
/// its algorithm across releases. Keeping this implementation preserves the
/// existing seeded hashes; replacing it would change replay output.
///
/// This does not make collection iteration portable across Rust versions:
/// std still controls the table layout.
#[derive(Debug, Clone)]
struct SipHasher13 {
    /// First key used to initialize the compression state.
    k0: u64,
    /// Second key used to initialize the compression state.
    k1: u64,
    /// Total bytes written, whose low byte is included during finalization.
    length: usize,
    /// Number of meaningful bytes in `tail`.
    ntail: usize,
    /// Compression state after processing complete words.
    state: State,
    /// Buffered bytes that have not filled a complete little-endian word.
    tail: u64,
}

/// The four-word mixing state of the SDK's fixed hash construction.
#[derive(Debug, Clone, Copy)]
struct State {
    /// First mixing lane, initialized from the first key.
    v0: u64,
    /// Second mixing lane, initialized from the second key.
    v1: u64,
    /// Third mixing lane, initialized from the first key.
    v2: u64,
    /// Fourth mixing lane, initialized from the second key.
    v3: u64,
}

impl<T: Eq + Hash + Clone> BitOr for &HashSet<T> {
    type Output = HashSet<T>;
    #[inline]
    fn bitor(self, rhs: Self) -> Self::Output {
        HashSet(&self.0 | &rhs.0)
    }
}

impl<T: Eq + Hash + Clone> BitAnd for &HashSet<T> {
    type Output = HashSet<T>;
    #[inline]
    fn bitand(self, rhs: Self) -> Self::Output {
        HashSet(&self.0 & &rhs.0)
    }
}

impl<T: Eq + Hash + Clone> BitXor for &HashSet<T> {
    type Output = HashSet<T>;
    #[inline]
    fn bitxor(self, rhs: Self) -> Self::Output {
        HashSet(&self.0 ^ &rhs.0)
    }
}

impl<T: Eq + Hash + Clone> Sub for &HashSet<T> {
    type Output = HashSet<T>;
    #[inline]
    fn sub(self, rhs: Self) -> Self::Output {
        HashSet(self.0.sub(&rhs.0))
    }
}

impl SipHasher13 {
    /// Finalize a copy of the state, preserving the stream for further writes.
    fn finish(&self) -> u64 {
        let mut state = self.state;
        let final_word: u64 =
            (u64::try_from(self.length & 0xff).unwrap_or_default() << 56) | self.tail;

        state.v3 ^= final_word;
        Self::sipround(&mut state);
        state.v0 ^= final_word;

        state.v2 ^= 0xff;
        Self::sipround(&mut state);
        Self::sipround(&mut state);
        Self::sipround(&mut state);

        state.v0 ^ state.v1 ^ state.v2 ^ state.v3
    }

    /// Initialize an empty byte stream with the specified keys.
    const fn new_with_keys(key0: u64, key1: u64) -> Self {
        let mut hasher = Self {
            k0: key0,
            k1: key1,
            length: 0,
            state: State {
                v0: 0,
                v1: 0,
                v2: 0,
                v3: 0,
            },
            tail: 0,
            ntail: 0,
        };
        hasher.reset();
        hasher
    }

    /// Initialize the compression lanes and clear the stream length.
    const fn reset(&mut self) {
        self.length = 0;
        self.state.v0 = self.k0 ^ 0x736f_6d65_7073_6575;
        self.state.v1 = self.k1 ^ 0x646f_7261_6e64_6f6d;
        self.state.v2 = self.k0 ^ 0x6c79_6765_6e65_7261;
        self.state.v3 = self.k1 ^ 0x7465_6462_7974_6573;
        self.ntail = 0;
    }

    /// Apply one addition, rotation, and XOR round to the four mixing lanes.
    const fn sipround(state: &mut State) {
        state.v0 = state.v0.wrapping_add(state.v1);
        state.v1 = state.v1.rotate_left(13);
        state.v1 ^= state.v0;
        state.v0 = state.v0.rotate_left(32);
        state.v2 = state.v2.wrapping_add(state.v3);
        state.v3 = state.v3.rotate_left(16);
        state.v3 ^= state.v2;
        state.v0 = state.v0.wrapping_add(state.v3);
        state.v3 = state.v3.rotate_left(21);
        state.v3 ^= state.v0;
        state.v2 = state.v2.wrapping_add(state.v1);
        state.v1 = state.v1.rotate_left(17);
        state.v1 ^= state.v2;
        state.v2 = state.v2.rotate_left(32);
    }

    /// Compress full words and retain a partial word across calls.
    fn write(&mut self, msg: &[u8]) {
        let length = msg.len();
        // Preserve debug overflow detection and release wrapping for the
        // stream length; only its low byte participates in finalization.
        debug_assert!(
            self.length.checked_add(length).is_some(),
            "hash length overflow"
        );
        self.length = self.length.wrapping_add(length);

        let mut needed = 0;
        if self.ntail != 0 {
            // ntail is always the incomplete word length, below eight.
            needed = 8_usize.saturating_sub(self.ntail);
            let fill = cmp::min(length, needed);
            self.tail |= u8to64_le(msg, 0, fill) << self.ntail.saturating_mul(8);
            if length < needed {
                self.ntail = self.ntail.saturating_add(length);
                return;
            }
            self.state.v3 ^= self.tail;
            Self::sipround(&mut self.state);
            self.state.v0 ^= self.tail;
            self.ntail = 0;
        }

        let len = length.saturating_sub(needed);
        let left = len & 0x7;
        let mut i = needed;
        while i < len.saturating_sub(left) {
            let mi = u8to64_le(msg, i, 8);
            self.state.v3 ^= mi;
            Self::sipround(&mut self.state);
            self.state.v0 ^= mi;
            i = i.saturating_add(8);
        }

        self.tail = u8to64_le(msg, i, left);
        self.ntail = left;
    }
}

/// Construct an empty [`HashMap`].
///
/// Equivalent to [`HashMap::new`].
#[must_use]
#[inline]
pub fn map<K, V>() -> HashMap<K, V> {
    HashMap::with_hasher(RandomState::new())
}

/// Construct an empty [`HashSet`].
#[must_use]
#[inline]
pub fn set<T>() -> HashSet<T> {
    HashSet::with_hasher(RandomState::new())
}

/// Load `len` bytes from `buf[start..]` as a little-endian `u64`.
#[expect(
    clippy::indexing_slicing,
    reason = "Callers select complete or trailing words within the input buffer; len is at most eight."
)]
fn u8to64_le(buf: &[u8], start: usize, len: usize) -> u64 {
    debug_assert!(len <= 8, "a u64 cannot contain more than eight bytes");
    let mut out = 0_u64;
    for (i, &byte) in buf[start..start.saturating_add(len)].iter().enumerate() {
        out |= u64::from(byte) << i.saturating_mul(8);
    }
    out
}

#[cfg(test)]
mod tests;
