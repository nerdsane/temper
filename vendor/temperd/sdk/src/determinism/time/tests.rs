use super::*;
use crate::determinism::{scope, Config};

#[test]
fn elapsed_retains_origin_across_scopes() {
    let instant = scope(Config::seeded(1), Instant::now);
    assert_eq!(instant.elapsed(), Duration::from_millis(1));
    scope(Config::seeded(2), || {
        assert_eq!(instant.elapsed(), Duration::from_millis(2));
    });
    assert_eq!(instant.elapsed(), Duration::from_millis(3));
}

#[test]
fn comparison_requires_shared_clock_identity() {
    let config = Config::seeded(1);
    let first = scope(config.clone(), Instant::now);
    let second = scope(config, Instant::now);
    assert_eq!(
        second.checked_duration_since(&first),
        Some(Duration::from_millis(1))
    );
    assert_eq!(first.checked_duration_since(&second), None);
    assert_eq!(first.saturating_duration_since(&second), Duration::ZERO);
    assert!(first < second);
    assert_eq!(first, first.clone());
    let unrelated = scope(Config::seeded(1), Instant::now);
    assert_ne!(first, unrelated);
    assert_eq!(first.partial_cmp(&unrelated), None);
    assert_eq!(first.checked_duration_since(&unrelated), None);
}

#[test]
#[should_panic(expected = "different clock domains")]
fn saturating_subtraction_rejects_unrelated_clocks() {
    let first = scope(Config::seeded(1), Instant::now);
    let second = scope(Config::seeded(1), Instant::now);
    assert_eq!(first.saturating_duration_since(&second), Duration::ZERO);
}

#[test]
fn passthrough_configurations_share_a_domain() {
    let first = scope(Config::passthrough(), Instant::now);
    let second = scope(Config::passthrough(), Instant::now);
    assert!(second.checked_duration_since(&first).is_some());
}

#[test]
fn monotonic_read_uses_the_active_clock_without_creating_an_origin() {
    scope(Config::seeded(3), || {
        assert_eq!(monotonic(), Duration::ZERO);
        let origin = Instant::now();
        assert_eq!(monotonic(), Duration::from_millis(2));
        assert_eq!(origin.elapsed(), Duration::from_millis(2));
        assert_eq!(monotonic(), Duration::from_millis(4));
    });
}
