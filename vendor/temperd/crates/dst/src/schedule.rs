//! The seeded choices a schedule is drawn from.
use temper_sdk::determinism::rand::{ScopedRng, rng};
use temper_sdk::determinism::{Config, scope};

/// Choices among enabled steps, drawn from the SDK's seeded entropy.
#[derive(Debug)]
pub struct Schedule(ScopedRng);
impl Schedule {
    #[must_use]
    pub fn seeded(seed: u64) -> Self {
        Self(scope(Config::seeded(seed), rng))
    }
    /// One concern's own stream of a run's choices, named by `label`. Drawing more for
    /// one concern then moves no draw of another, so a change to how a storm picks its
    /// workload leaves its faults where they were, and a new stream moves no old one.
    #[must_use]
    pub fn stream(seed: u64, label: &str) -> Self {
        Self::seeded(stream_seed(seed, label))
    }
    /// A uniform choice below `n`, which must be nonzero.
    pub fn choose(&mut self, n: usize) -> usize {
        let bound = u64::try_from(n).expect("a usize fits in u64");
        usize::try_from(self.0.below(bound)).expect("the value is below a usize")
    }
}

/// The seed of one labelled stream of a run: the run's seed and the label, mixed with
/// SplitMix64's finaliser so that nearby seeds give unrelated streams.
#[must_use]
pub fn stream_seed(seed: u64, label: &str) -> u64 {
    // FNV-1a over the label.
    let label = label.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    let mut z = (seed ^ label).wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}
