//! Seeded fault storms in which wakes cross the simulated network through each node's router, and
//! proof that each replays from its seed.
use std::collections::{BTreeMap, BTreeSet};
use temperd_dst::timers_scenarios::routed_storm;
use temperd_dst::{
    Cluster, ENTRY_LIMIT_HELD, ENTRY_LIMIT_NOT_HELD, Step, all_probes, messaging_probes,
    timer_probes,
};

const STEPS: usize = 2_000;
// Seeds 64 and 73 exercise shutdown handoff and cancellation after a wake.
const SEEDS: u64 = 74;
/// Paths the storms must reach, or their passing audit is vacuous.
const REACHED: [&str; 13] = [
    "a wake crossed the network",
    "a wake sent through the router reached its actor",
    "a wake sent through the router was refused",
    "a wake sent through the router was lost",
    "a wake reached a loaded actor",
    "a wake was refused",
    "a timer fired",
    "a timer fired on an entry from an earlier owner",
    "a firing repeated after a crash",
    "messaging: a wake found no node with room",
    "messaging: a wake could not load its actor",
    "every timer ended after recovery",
    // The entry limit, on a node that still held its lease (F2 of focus's review of ab1e9e37e5).
    ENTRY_LIMIT_HELD,
];

/// The code probes these 75 seeds never take. The list is exact, so a probe that starts or stops
/// being taken fails the test.
const NEVER_TAKEN: [&str; 41] = [
    // A start asks a failed store request again, so these stops need a store that answers wrongly or refuses for
    // good: tests/storage.rs a_start_stops_on_a_foreign_probe_object_or_lease_record and
    // a_start_stops_when_its_store_refuses_a_check_request_for_good reach them.
    "ownership: startup probe failed",
    "ownership: lease read failed at startup",
    "ownership: the store refused the startup check for good",
    // Reached by storm.rs, whose storms hand off, and by execution_storm.rs, whose engines shut down and run
    // handlers past their limits; these 60 seeds no longer draw them once a start rides out a failed request.
    "ownership: handoff stored",
    "execution: handed off at shutdown",
    "execution: commit failed",
    "messaging: a lookup named a new address and closed the old connection",
    "messaging: a named node without the actor type gave up the record",
    "messaging: a sender heard cannot run",
    "messaging: a sender heard wrong release",
    "messaging: a sender without the actor type went straight to the picker",
    "messaging: a wake found no node that can run its actor",
    "messaging: answer for another process",
    "messaging: answer that says nothing",
    "messaging: arrival refused at the limit",
    "messaging: arrival with no body",
    "messaging: caller's limit passed with an attempt out",
    "messaging: caller's limit passed with no attempt out",
    "messaging: no node can run this, and the send ended",
    "messaging: owner's lease names another node",
    "messaging: pick left out a node whose lease lacks the actor type",
    "messaging: send too large",
    "messaging: the owner's release lacks this message",
    "messaging: this node's release cannot run this",
    "ownership: epoch exhausted",
    "ownership: eviction refused, not idle",
    "ownership: give-up asked for an actor it holds",
    "ownership: give-up asked of a node not live",
    "ownership: give-up write conflicted",
    "ownership: handler observed a regressing TXID",
    "ownership: handoff write conflicted",
    "ownership: lease record names another node",
    "ownership: peer lease names another node",
    "storage: a different file held the TXID",
    "storage: a file waited behind an upload",
    "storage: a listed object was gone",
    "storage: conflicted upload read back missing",
    "storage: listing held an unknown name",
    "timers: a run planned after its actor left",
    "timers: a scanner lost its record",
    "timers: a scanner record did not parse",
];

fn run(seed: u64) -> (Cluster, u64) {
    let mut c = Cluster::new();
    match routed_storm(&mut c, seed, STEPS) {
        Ok(result) => (c, result.recovery_ms),
        Err(e) => panic!(
            "seed {seed}: {e}\nreplay this with temperd-dst replay:\n{}",
            serde_json::to_string(&c.trace).unwrap()
        ),
    }
}

/// Seed 108 stops a node on a claim at lease expiry while a cleanup for a woken actor, queued earlier in the same
/// engine step, still waits. The stop has to reach the core before that work, or the cleanup's run starts on a
/// stopped node (t-v2-run-started-after-stopped-at-lease-expiry). The harness fails any run started after Stopped.
#[test]
fn a_stop_at_a_claim_over_the_router_starts_no_run_its_step_had_queued() {
    let (c, _) = run(108);
    assert!(
        c.coverage.contains("ownership: lease expired at a claim"),
        "seed 108 no longer stops a node at a claim, so this test no longer reaches the bug"
    );
}

#[test]
fn storms_over_the_router_fire_every_timer_with_no_step_carrying_a_wake() {
    let mut reached = BTreeMap::new();
    let (mut fired, mut wakes, mut longest) = (0, 0, 0);
    let mut not_held = vec![];
    // Seed 85 has a pick choose its own node, and ends a send on its third refusal.
    for seed in (0..SEEDS).chain([85]) {
        let (c, recovery_ms) = run(seed);
        if c.coverage.contains(ENTRY_LIMIT_NOT_HELD) {
            not_held.push(seed);
        }
        for path in &c.coverage {
            *reached.entry(*path).or_insert(0) += 1;
        }
        assert!(c.audit.unfinished().is_empty(), "seed {seed}");
        assert!(c.sends.unfinished().is_empty(), "seed {seed}");
        assert!(
            !c.trace
                .iter()
                .any(|s| matches!(s, Step::DeliverWake { .. } | Step::WakeArrives { .. })),
            "seed {seed}: a step handed a wake to a node"
        );
        fired += c.timers_fired();
        wakes += c.sends.wakes_ended;
        longest = longest.max(recovery_ms);
    }
    println!("runs reaching each path, of {SEEDS} plus seed 85: {reached:#?}");
    println!("seeds whose first entry-limit failure came off a held lease: {not_held:?}");
    println!("firings: {fired}, wakes ended: {wakes}, longest recovery: {longest} ms");
    let missing: Vec<_> = REACHED
        .iter()
        .filter(|r| !reached.contains_key(*r))
        .collect();
    assert!(
        missing.is_empty(),
        "never reached: {missing:?}, {reached:#?}"
    );
    let never: BTreeSet<&str> = all_probes(true)
        .into_iter()
        .chain(timer_probes())
        .chain(messaging_probes())
        .filter(|p| !reached.contains_key(p))
        .collect();
    assert_eq!(never, BTreeSet::from(NEVER_TAKEN), "probes never taken");
}

#[test]
fn a_seed_reproduces_the_same_storm_over_the_router() {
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

#[test]
fn a_saved_storm_over_the_router_replays_exactly_after_a_json_round_trip() {
    for seed in [3, 11] {
        let (live, _) = run(seed);
        let json = serde_json::to_string(&live.trace).unwrap();
        let (notices, stored) = (live.notices.clone(), live.stored.clone());
        let disks = live.disk_hashes();
        drop(live);
        let steps: Vec<Step> = serde_json::from_str(&json).unwrap();
        let mut replay = Cluster::new();
        replay.replay(&steps).unwrap();
        assert_eq!(notices, replay.notices);
        assert_eq!(stored, replay.stored);
        assert_eq!(disks, replay.disk_hashes());
    }
}
