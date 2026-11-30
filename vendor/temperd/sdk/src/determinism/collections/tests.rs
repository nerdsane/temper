use super::*;
use crate::determinism::{scope, Config};

const PINNED_HASH: u64 = 2_770_661_247_272_867_351;

fn order(seed_values: &[u32]) -> Vec<u32> {
    let mut map = scope(Config::seeded(42), map::<u32, ()>);
    for &value in seed_values {
        map.insert(value, ());
    }
    map.keys().copied().collect()
}

/// Independent vectors from siphasher 1.0.3's SipHash-1-3 tests.
#[test]
fn siphash13_matches_reference_vectors() {
    let bytes: Vec<u8> = (0..64).collect();
    for (length, expected) in [
        (0_usize, 12_370_263_754_033_579_228_u64),
        (1_usize, 14_552_427_766_023_178_899_u64),
        (7_usize, 15_245_385_783_003_124_032_u64),
        (8_usize, 3_931_806_377_309_739_662_u64),
        (9_usize, 2_712_449_776_846_519_780_u64),
        (15_usize, 15_213_397_504_630_561_110_u64),
        (16_usize, 14_722_228_812_742_953_830_u64),
        (31_usize, 2_553_784_116_283_822_524_u64),
        (32_usize, 9_301_476_309_570_401_805_u64),
        (63_usize, 11_320_237_892_036_178_856_u64),
    ] {
        let (input, _) = bytes.split_at(length);
        let mut whole = SipHasher13::new_with_keys(0x0706_0504_0302_0100, 0x0f0e_0d0c_0b0a_0908);
        whole.write(input);
        assert_eq!(whole.finish(), expected);
        for split in 0..=length {
            let (left, right) = input.split_at(split);
            let mut streamed =
                SipHasher13::new_with_keys(0x0706_0504_0302_0100, 0x0f0e_0d0c_0b0a_0908);
            streamed.write(left);
            streamed.write(right);
            assert_eq!(streamed.finish(), expected);
        }
    }
}

#[test]
fn constructors_and_set_operations_capture_configuration() {
    for config in [Config::seeded(1), Config::passthrough()] {
        scope(config, || {
            let mut first: HashSet<i32> = HashSet::with_capacity(8);
            first.extend([1_i32, 2_i32]);
            let second: HashSet<i32> = HashSet::from([2_i32, 3_i32]);
            assert_eq!(&first | &second, HashSet::from([1_i32, 2_i32, 3_i32]));
            assert_eq!(&first & &second, HashSet::from([2_i32]));
            assert_eq!(&first ^ &second, HashSet::from([1_i32, 3_i32]));
            assert_eq!(&first - &second, HashSet::from([1_i32]));
            assert_eq!(
                first.intersection(&second).copied().collect::<Vec<_>>(),
                [2_i32]
            );
            assert_eq!(first.union(&second).count(), 3_usize);
            assert_eq!(first.iter().count(), (&first).into_iter().count());
            let mut explicit = HashSet::with_hasher(first.hasher().clone());
            explicit.extend(&first);
            assert_eq!(explicit, first);
            assert_eq!(first.into_iter().sum::<i32>(), 3_i32);
        });
    }
    assert_eq!(FixedHasher::new().finish(), FixedHasher::default().finish());
    assert_eq!(
        FixedHasher::new().finish(),
        FixedState::new().build_hasher().finish()
    );
}

#[test]
fn iteration_order_is_reproducible_for_the_same_operations() {
    let values: Vec<u32> = (0..64).collect();
    assert_eq!(order(&values), order(&values));
}

#[test]
fn iteration_order_is_not_merely_insertion_order() {
    // If it were, `FixedState` would not be doing anything and the claim
    // "reproducible hash order" would be untested.
    let values: Vec<u32> = (0..64).collect();
    assert_ne!(order(&values), values);
}

#[test]
fn set_iteration_order_is_reproducible() {
    let build = || {
        let mut set = scope(Config::seeded(42), set::<u32>);
        for value in 0..64 {
            set.insert(value);
        }
        set.iter().copied().collect::<Vec<_>>()
    };
    assert_eq!(build(), build());
}

#[test]
fn behaves_like_a_hash_map() {
    let mut values = scope(Config::passthrough(), map::<&str, u32>);
    assert!(values.is_empty());
    values.insert("a", 1);
    values.insert("b", 2);
    assert_eq!(values.get("a"), Some(&1));
    assert_eq!(values.len(), 2);
    assert_eq!(values.remove("a"), Some(1));
    assert_eq!(values.get("a"), None);
}

#[test]
fn hasher_is_deterministic_and_key_dependent() {
    let hash = |bytes: &[u8]| {
        let mut hasher = FixedState::new().build_hasher();
        hasher.write(bytes);
        hasher.finish()
    };
    assert_eq!(hash(b"hello"), hash(b"hello"));
    assert_ne!(hash(b"hello"), hash(b"world"));
}

#[test]
fn hasher_handles_writes_split_across_calls() {
    // The tail-buffering path is the easiest thing to get wrong in a
    // streaming SipHash, so exercise every split point.
    let whole = {
        let mut hasher = FixedState::new().build_hasher();
        hasher.write(b"abcdefghijklmnopqrs");
        hasher.finish()
    };
    for split in 0..=19 {
        let mut hasher = FixedState::new().build_hasher();
        let (prefix, suffix) = b"abcdefghijklmnopqrs".split_at(split);
        hasher.write(prefix);
        hasher.write(suffix);
        assert_eq!(hasher.finish(), whole, "split at {split}");
    }
}

#[test]
fn empty_input_hashes_consistently() {
    let hash = || {
        let mut hasher = FixedState::new().build_hasher();
        hasher.write(b"");
        hasher.finish()
    };
    assert_eq!(hash(), hash());
}

/// Pins the hash so an accidental change to the construction cannot pass
/// review. Iteration order depends on this value.
#[test]
fn hash_for_known_input_is_pinned() {
    let mut hasher = FixedState::new().build_hasher();
    hasher.write(b"determinism");
    assert_eq!(hasher.finish(), PINNED_HASH);
}

#[test]
#[expect(
    nondeterministic_hash_map_type,
    reason = "Compare SDK passthrough hashing with a native std map using the same keys."
)]
fn passthrough_matches_std_with_the_same_state() {
    let state = scope(Config::passthrough(), RandomState::new);
    let StateSource::Standard(standard) = &state.0 else {
        panic!("expected std state")
    };
    assert_eq!(
        state.hash_one((123_u128, -5_i32, "Earth")),
        standard.hash_one((123_u128, -5_i32, "Earth"))
    );
    let mut native: StdHashMap<u32, u32, _> = StdHashMap::with_hasher(standard.clone());
    let mut sdk = HashMap::with_hasher(state);
    for i in 0..100 {
        native.insert(i, i * 2);
        sdk.insert(i, i * 2);
    }
    scope(Config::seeded(7), || {
        for i in 0..50 {
            assert_eq!(native.remove(&i), sdk.remove(&i));
        }
        *native.entry(99).or_default() += 1;
        *sdk.entry(99).or_default() += 1;
        sdk.reserve(200);
        native.reserve(200);
        assert_eq!(
            sdk.iter().collect::<Vec<_>>(),
            native.iter().collect::<Vec<_>>()
        );
    });
    assert_eq!(sdk.clone().get(&99), native.get(&99));
}

#[test]
fn seeded_keys_replay_and_depend_on_seed() {
    let hashes = |seed| {
        scope(Config::seeded(seed), || {
            (
                RandomState::new().hash_one("Earth"),
                RandomState::new().hash_one("Earth"),
            )
        })
    };
    assert_eq!(hashes(42), hashes(42));
    assert_ne!(hashes(42), hashes(43));
    assert_ne!(hashes(42).0, hashes(42).1);
}

#[test]
fn constructors_default_to_passthrough() {
    assert!(matches!(
        map::<u32, u32>().hasher().0,
        StateSource::Standard(_)
    ));
    assert!(matches!(set::<u32>().hasher().0, StateSource::Standard(_)));
    assert!(matches!(
        HashMap::<u32, u32>::default().hasher().0,
        StateSource::Standard(_)
    ));
    assert!(matches!(
        HashMap::<u32, u32>::from([(1, 2)]).hasher().0,
        StateSource::Standard(_)
    ));
}

#[test]
#[expect(
    clippy::indexing_slicing,
    reason = "Exercise forwarded HashMap indexing with keys inserted immediately before each lookup."
)]
fn array_constructor_and_forwarded_operations() {
    for config in [Config::seeded(42), Config::passthrough()] {
        let mut map = scope(config, || {
            HashMap::<&str, u32>::from([("Earth", 1), ("Mars", 2), ("Earth", 3)])
        });
        assert_eq!(map.len(), 2);
        assert_eq!(map["Earth"], 3);
        map.extend([("Venus", 4)]);
        for (_, value) in &mut map {
            *value += 1;
        }
        assert_eq!(map["Venus"], 5);
        assert_eq!(map, map.clone());
        assert_eq!((&map).into_iter().count(), 3);
        assert_eq!(map.clone().into_keys().count(), 3);
        assert_eq!(map.clone().into_values().sum::<u32>(), 12);
        assert_eq!(map.into_iter().count(), 3);
    }
}
