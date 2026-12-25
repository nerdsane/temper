//! Seeded fault storms over real timers, and proof that each replays from its seed.
use std::collections::{BTreeMap, BTreeSet};
use temperd_dst::timers_scenarios::storm;
use temperd_dst::{
    Cluster, ENTRY_LIMIT_HELD, ENTRY_LIMIT_NOT_HELD, Step, all_probes, timer_probes,
};

const STEPS: usize = 2_000;
const SEEDS: u64 = 120;
/// Paths the storms must reach, or their passing audit is vacuous.
const REACHED: [&str; 35] = [
    // F1.
    "a crash came while a commit waited for its entry",
    // F2 and F6.
    "a timer fired on an entry from an earlier owner",
    // F3.
    "a firing failed",
    "a retry fired",
    "a retry run ran",
    // F4.
    "a firing repeated after a crash",
    // F5.
    "the whole cluster came back with an entry due",
    // F7.
    "several timers were due at once",
    "a message and a timer took turns",
    // F8.
    "a reconcile run started",
    "a reconcile moved an entry",
    // Entry requests.
    "an entry reached the bucket",
    "an entry was deleted",
    "an entry PUT got an unknown outcome",
    "an entry PUT answered conflict",
    "a commit waited for its entry",
    // Rollbacks and orphans.
    "a rollback deleted the entry it took",
    "a late PUT left an orphan",
    "a cleanup run started",
    "a cleanup ended in a read-only ticket",
    // Fences.
    "a fenced owner left its entry in place",
    // Scans.
    "a listing longer than one page",
    "an elected scanner was replaced",
    "two scanners at once",
    "a wake was lost on its way",
    "a wake was refused",
    // Retries.
    "a retry fired after a takeover, with its attempt kept",
    // Handlers.
    "a timer handler set its own name",
    "a timer run found nothing due",
    "a retry run was waiting",
    // The risks in the plan.
    "a poison actor held a timer",
    // The audit reads these.
    "a timer fired",
    "a retry run started",
    // The recovery phase.
    "every timer ended after recovery",
    // The entry limit, on a node that still held its lease (F2 of focus's review of ab1e9e37e5).
    ENTRY_LIMIT_HELD,
];

/// The code probes these 120 seeds never take. Some need a fault the simulator does not model (a
/// deleted or foreign object, a misconfigured lease, a failed commit, a scanner record that does
/// not parse), some would mean a bug (a regressing TXID), and some are only rare: a soak's report
/// shows those. The list is exact, so a probe that starts or stops being taken fails the test.
const NEVER_TAKEN: [&str; 24] = [
    // A start asks a failed store request again, so these stops need a store that answers wrongly or refuses for
    // good: tests/storage.rs a_start_stops_on_a_foreign_probe_object_or_lease_record and
    // a_start_stops_when_its_store_refuses_a_check_request_for_good reach them.
    "ownership: startup probe failed",
    "ownership: lease read failed at startup",
    "ownership: the store refused the startup check for good",
    "execution: commit failed",
    "ownership: epoch exhausted",
    "ownership: eviction refused, not idle",
    "ownership: give-up asked for an actor it holds",
    "ownership: give-up asked of a node not live",
    "ownership: give-up read-back retried",
    "ownership: give-up write conflicted",
    "ownership: give-up write could not be confirmed",
    "ownership: give-up write outcome unknown",
    "ownership: handler observed a regressing TXID",
    "ownership: handoff write conflicted",
    "ownership: unknown give-up write had landed",
    "ownership: lease record names another node",
    "ownership: peer lease names another node",
    "storage: a different file held the TXID",
    "storage: a file waited behind an upload",
    "storage: a listed object was gone",
    "storage: conflicted upload read back missing",
    "storage: listing held an unknown name",
    "timers: a run planned after its actor left",
    "timers: a scanner record did not parse",
];

fn run(seed: u64) -> (Cluster, u64) {
    let mut c = Cluster::new();
    match storm(&mut c, seed, STEPS) {
        Ok(result) => (c, result.recovery_ms),
        Err(e) => panic!(
            "seed {seed}: {e}\nreplay this with temperd-dst replay:\n{}",
            serde_json::to_string(&c.trace).unwrap()
        ),
    }
}

/// Seed 404 stops a node on a claim at lease expiry while a cleanup for a woken actor, queued earlier in the same
/// engine step, still waits. The stop has to reach the core before that work, or the cleanup's run starts on a
/// stopped node (t-v2-run-started-after-stopped-at-lease-expiry). The harness fails any run started after Stopped.
#[test]
fn a_stop_at_a_claim_starts_no_run_its_step_had_queued() {
    let (c, _) = run(404);
    assert!(
        c.coverage.contains("ownership: lease expired at a claim"),
        "seed 404 no longer stops a node at a claim, so this test no longer reaches the bug"
    );
}

#[test]
fn timer_storms_keep_the_audit_clean_and_reach_every_required_path() {
    let mut reached = BTreeMap::new();
    let (mut fired, mut longest) = (0, 0);
    let mut not_held = vec![];
    for seed in 0..SEEDS {
        let (c, recovery_ms) = run(seed);
        if c.coverage.contains(ENTRY_LIMIT_NOT_HELD) {
            not_held.push(seed);
        }
        for path in &c.coverage {
            *reached.entry(*path).or_insert(0) += 1;
        }
        assert!(c.audit.unfinished().is_empty(), "seed {seed}");
        fired += c.timers_fired();
        longest = longest.max(recovery_ms);
    }
    println!("runs reaching each path, of {SEEDS}: {reached:#?}");
    println!("seeds whose first entry-limit failure came off a held lease: {not_held:?}");
    println!("firings: {fired}, longest recovery: {longest} ms");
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
        .filter(|p| !reached.contains_key(p))
        .collect();
    assert_eq!(never, BTreeSet::from(NEVER_TAKEN), "probes never taken");
}

#[test]
fn a_seed_reproduces_the_same_timer_storm() {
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
fn a_saved_timer_storm_replays_exactly_after_a_json_round_trip() {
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
