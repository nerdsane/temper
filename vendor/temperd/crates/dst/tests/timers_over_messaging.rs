//! Seeded fault storms over real timers on nodes that run Messaging, so that every wake crosses the
//! simulated network as it does in production, and no step carries it. `timers_storm.rs` is the same
//! storm on engines alone, with a step that stands in for Messaging.
use std::collections::BTreeMap;
use temperd_dst::Cluster;
use temperd_dst::timers_scenarios::storm_over_messaging;

const STEPS: usize = 4_000;
const SEEDS: u64 = 400;
/// Paths the storms must reach, or their passing audit is vacuous.
const REACHED: [&str; 10] = [
    "a wake crossed to another node",
    "a wake was told the actor had moved",
    "a wake was refused",
    "a timer fired",
    "a timer fired on an entry from an earlier owner",
    "an elected scanner was replaced",
    "a connection failed to open",
    "a connection broke",
    "a sender heard fenced",
    "every timer ended after recovery",
];

fn run(seed: u64) -> (Cluster, u64) {
    let mut c = Cluster::new();
    match storm_over_messaging(&mut c, seed, STEPS) {
        Ok(result) => (c, result.recovery_ms),
        Err(e) => panic!(
            "seed {seed}: {e}\nreplay this with temperd-dst replay:\n{}",
            serde_json::to_string(&c.trace).unwrap()
        ),
    }
}

#[test]
fn timer_storms_over_messaging_keep_the_audit_clean_and_every_timer_runs() {
    let mut reached = BTreeMap::new();
    let (mut fired, mut longest, mut delivered, mut ended) = (0, 0, 0, 0);
    for seed in 0..SEEDS {
        let (c, recovery_ms) = run(seed);
        for path in &c.coverage {
            *reached.entry(*path).or_insert(0) += 1;
        }
        assert!(c.audit.unfinished().is_empty(), "seed {seed}");
        assert!(c.sends.unfinished().is_empty(), "seed {seed}");
        fired += c.timers_fired();
        longest = longest.max(recovery_ms);
        let measures = c.messaging_measures();
        delivered += measures.wakes_delivered;
        ended += measures.wakes_ended;
    }
    println!("runs reaching each path, of {SEEDS}: {reached:#?}");
    println!(
        "firings: {fired}, longest recovery: {longest} ms, wakes delivered: {delivered}, ended short: {ended}"
    );
    let missing: Vec<_> = REACHED
        .iter()
        .filter(|r| !reached.contains_key(*r))
        .collect();
    assert!(
        missing.is_empty(),
        "never reached: {missing:?}, {reached:#?}"
    );
    assert!(delivered > 0, "no wake reached Execution");
    assert!(ended > 0, "no wake ended short of Execution");
}

#[test]
fn a_seed_reproduces_the_same_storm_over_messaging() {
    for seed in [0, 7, 41] {
        let (a, _) = run(seed);
        let (trace, notices, stored) = (a.trace.clone(), a.notices.clone(), a.stored.clone());
        let disks = a.disk_hashes();
        drop(a);
        let (b, _) = run(seed);
        assert_eq!(trace, b.trace);
        assert_eq!(notices, b.notices);
        assert_eq!(stored, b.stored);
        assert_eq!(disks, b.disk_hashes());
    }
}
