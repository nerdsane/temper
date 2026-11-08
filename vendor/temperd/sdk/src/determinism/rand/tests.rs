use crate::determinism::{scope, Config};
use core::ops::Range;

#[test]
fn same_seed_gives_the_same_values() {
    let draw = || {
        scope(Config::seeded(5), || {
            (
                super::random::<u64>(),
                super::random::<i32>(),
                super::random::<bool>(),
                super::random::<f64>(),
            )
        })
    };
    assert_eq!(draw(), draw());
}

#[test]
fn floats_stay_in_the_unit_interval() {
    scope(Config::seeded(11), || {
        let samples: Range<usize> = 0..1000;
        for _ in samples {
            let value: f64 = super::random();
            let start: f64 = 0.0;
            let end: f64 = 1.0;
            let interval = start..end;
            assert!(interval.contains(&value), "{value}");
            let y: f32 = super::random();
            assert!((0.0..1.0).contains(&y), "{y}");
        }
    });
}

#[test]
fn below_respects_its_bound() {
    scope(Config::seeded(13), || {
        let rng = super::rng();
        for bound in [1_u64, 2, 3, 7, 100] {
            let samples: Range<usize> = 0..200;
            for _ in samples {
                assert!(rng.below(bound) < bound);
            }
        }
    });
}

#[test]
fn below_one_is_always_zero() {
    scope(Config::seeded(1), || {
        let rng = super::rng();
        let mut samples: Range<usize> = 0..50;
        assert!(samples.all(|_| rng.below(1) == 0));
    });
}

#[test]
#[should_panic(expected = "bound must be non-zero")]
fn below_zero_panics() {
    scope(Config::seeded(1), || {
        let _unreachable_value = super::rng().below(0);
    });
}

#[test]
fn in_range_stays_within_range() {
    scope(Config::seeded(17), || {
        let rng = super::rng();
        let samples: Range<usize> = 0..500;
        for _ in samples {
            let x = rng.in_range(10..20);
            assert!((10..20).contains(&x), "{x}");
        }
    });
}

#[test]
#[should_panic(expected = "range must be non-empty")]
fn in_range_rejects_an_empty_range() {
    scope(Config::seeded(1), || {
        let _unreachable_value = super::rng().in_range(5..5);
    });
}

#[test]
fn shuffle_is_reproducible_and_a_permutation() {
    let shuffled = || {
        scope(Config::seeded(23), || {
            let mut items: Vec<u32> = (0..50).collect();
            super::rng().shuffle(&mut items);
            items
        })
    };
    let first = shuffled();
    assert_eq!(first, shuffled());

    let mut sorted = first.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, (0..50).collect::<Vec<_>>());
    // A 50-element shuffle landing on the identity would mean the shuffle
    // is not actually shuffling.
    assert_ne!(first, sorted);
}

#[test]
fn shuffle_handles_degenerate_slices() {
    scope(Config::seeded(1), || {
        let rng = super::rng();
        let mut empty: [u32; 0] = [];
        rng.shuffle(&mut empty);
        let mut single: [u32; 1] = [42];
        rng.shuffle(&mut single);
        assert_eq!(single, [42]);
    });
}

#[test]
fn distinct_seeds_diverge() {
    let draw = |seed| scope(Config::seeded(seed), || super::random::<u64>());
    assert_ne!(draw(1), draw(2));
}
