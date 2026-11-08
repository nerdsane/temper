use super::*;

fn bytes(entropy: &dyn Entropy, n: usize) -> Vec<u8> {
    let mut out = vec![0_u8; n];
    entropy.fill(&mut out);
    out
}

#[test]
fn same_seed_gives_the_same_stream() {
    assert_eq!(
        bytes(&SeededEntropy::new(42), 64),
        bytes(&SeededEntropy::new(42), 64)
    );
}

#[test]
fn different_seeds_give_different_streams() {
    assert_ne!(
        bytes(&SeededEntropy::new(1), 64),
        bytes(&SeededEntropy::new(2), 64)
    );
}

/// Guards the documented reproducibility contract.
///
/// These bytes are this implementation's output, recorded so that an
/// accidental change to the generator or the seeding cannot pass review.
/// Every consumer's replays depend on the stream staying fixed, so a
/// deliberate change here is a breaking change and the version must say so.
#[test]
fn stream_for_a_known_seed_is_pinned() {
    assert_eq!(
        bytes(&SeededEntropy::new(42), 16),
        vec![
            0x16, 0xC7, 0x2E, 0x0C, 0x2E, 0x0B, 0x78, 0x15, 0x7E, 0x3A, 0x11, 0x6D, 0x86, 0xD9,
            0x04, 0x61
        ]
    );
}

#[test]
fn fill_handles_lengths_that_are_not_multiples_of_eight() {
    for n in 0..24 {
        let first = bytes(&SeededEntropy::new(9), n);
        let replayed = bytes(&SeededEntropy::new(9), n);
        assert_eq!(first.len(), n);
        assert_eq!(first, replayed);
    }
}

#[test]
fn a_partial_read_does_not_repeat_bytes() {
    // Each chunk must consume a fresh word rather than re-deriving one.
    let entropy = SeededEntropy::new(3);
    let first = bytes(&entropy, 8);
    let second = bytes(&entropy, 8);
    assert_ne!(first, second);
}

#[test]
fn seeded_entropy_never_returns_all_zeros() {
    // A xoshiro seeded through SplitMix64 cannot land in the all-zero
    // state, which would otherwise make the generator emit only zeros.
    assert!(bytes(&SeededEntropy::new(0), 64)
        .iter()
        .any(|&byte| byte != 0));
}

#[test]
fn system_entropy_varies_between_instances() {
    assert_ne!(
        bytes(&SystemEntropy::new(), 32),
        bytes(&SystemEntropy::new(), 32)
    );
}
