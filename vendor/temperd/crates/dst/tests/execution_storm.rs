//! Seeded fault storms over real handler futures, and proof that each replays from its seed.
use std::collections::{BTreeMap, BTreeSet};
use temperd_dst::scenarios::exec_storm;
use temperd_dst::{Cluster, Step, all_probes};

const STEPS: usize = 1_500;
// 2,000, not 200: with pruning off (release A), "ownership: handoff write conflicted" is taken in 9 seeds of 2,000 and in
// none of the first 200, so 200 never demanded it. With pruning on, 2,000 seeds also take "storage: a listed object was
// gone": whoever brings pruning back moves that one off NEVER_TAKEN.
const SEEDS: u64 = 2_000;
/// Paths the storms must reach, or their passing audit is vacuous.
const REACHED: [&str; 37] = [
    "a disk error failed a capture or a checkpoint",
    // F1 to F8.
    "a handler returned an error",
    "a handler panicked",
    "a handler passed its limit",
    "two actors waited on each other's messages",
    "a crash lost held replies",
    "a fence failed a held reply",
    "a cancel reached a blocked handler",
    "a message refused by a full mailbox",
    // Closing and reloads.
    "a message arrived during closing",
    "a reload waited for a handler",
    "a reload waited for a hook",
    "a reload waited for a commit",
    "a reload waited for a rollback",
    "a reload waited for a capture",
    "a reload waited for a checkpoint",
    "a commit landed after a fence",
    // Hooks.
    "a rebuild failed",
    "a first load's hook failed",
    "a hook passed its limit",
    "an actor failed to load more than once",
    "a message refused by a failed hook",
    // Room.
    "a wait for room ended in a load",
    "a wait for room ended at capacity",
    "a message refused past the waiter limit",
    "a message refused at shutdown",
    // The gate.
    "a check released several tickets",
    "an error waited behind an upload",
    "a sender lost its actor after a send left",
    "a file was built before its commit reported",
    // Closes and the capturer.
    "a close was refused",
    "a message arrived between a refused close and its retry",
    "a close waited for a capture",
    "a commit landed between the capturer's parts",
    // The log limit.
    "a full log held a message back",
    "a compaction cleared the log",
    // The recovery phase.
    "every message ended after recovery",
];

/// The code probes these storms never take. Some need a fault the simulator does not
/// model (a deleted or foreign object, a misconfigured lease, a failed commit); some would
/// mean a bug (a regressing TXID); the engine evicts only idle actors, and its uploader
/// is free whenever its capturer runs. The list is exact, so a probe that starts or stops
/// being taken fails the test.
const NEVER_TAKEN: [&str; 22] = [
    // Since 9eab5a92b a load with no message stops below a full node only, which the storms' limits do not set up
    // while such a load waits: tests/execution.rs a_load_with_no_message_leaves_the_last_places_to_messages reaches it.
    "execution: loads with no message wait, leaving the last places to messages",
    // A start asks a failed store request again, so these stops need a store that answers wrongly or refuses for
    // good: tests/storage.rs a_start_stops_on_a_foreign_probe_object_or_lease_record and
    // a_start_stops_when_its_store_refuses_a_check_request_for_good reach them.
    "ownership: startup probe failed",
    "ownership: lease read failed at startup",
    "ownership: the store refused the startup check for good",
    "ownership: lease record names another node",
    "ownership: peer lease names another node",
    "ownership: epoch exhausted",
    "ownership: handler observed a regressing TXID",
    "ownership: eviction refused, not idle",
    "ownership: give-up asked of a node not live",
    "ownership: give-up asked for an actor it holds",
    "ownership: give-up write conflicted",
    "ownership: give-up write outcome unknown",
    "ownership: unknown give-up write had landed",
    "ownership: give-up read-back retried",
    "ownership: give-up write could not be confirmed",
    // Rare, not unreachable: 4 of 2,000 seeds take it. See `soak-execution`.
    "storage: listing held an unknown name",
    "storage: a listed object was gone",
    "storage: a file waited behind an upload",
    "storage: a different file held the TXID",
    "storage: conflicted upload read back missing",
    "execution: commit failed",
];

fn run(seed: u64) -> Cluster {
    let mut c = Cluster::new();
    if let Err(e) = exec_storm(&mut c, seed, STEPS) {
        panic!(
            "seed {seed}: {e}\nreplay this with temperd-dst replay:\n{}",
            serde_json::to_string(&c.trace).unwrap()
        );
    }
    c
}

#[test]
fn execution_storms_keep_the_audit_clean_and_reach_every_required_path() {
    let mut reached = BTreeMap::new();
    let (mut messages, mut replies) = (0, 0);
    for seed in 0..SEEDS {
        let c = run(seed);
        for path in &c.coverage {
            *reached.entry(*path).or_insert(0) += 1;
        }
        assert!(c.audit.unfinished().is_empty(), "seed {seed}");
        let calls = c.audit.calls_ended();
        messages += calls.0;
        replies += calls.1;
    }
    println!("runs reaching each path, of {SEEDS}: {reached:#?}");
    println!("messages: {messages}, replies: {replies}");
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
        .filter(|p| !reached.contains_key(p))
        .collect();
    assert_eq!(never, BTreeSet::from(NEVER_TAKEN), "probes never taken");
}

#[test]
fn a_seed_reproduces_the_same_execution_storm() {
    for seed in [0, 7, 41] {
        let a = run(seed);
        let (trace, notices, stored) = (a.trace.clone(), a.notices.clone(), a.stored.clone());
        let disks = a.disk_hashes();
        drop(a);
        let b = run(seed);
        assert_eq!(trace, b.trace);
        assert_eq!(notices, b.notices);
        assert_eq!(stored, b.stored);
        assert_eq!(disks, b.disk_hashes());
    }
}

#[test]
fn a_saved_execution_storm_replays_exactly_after_a_json_round_trip() {
    for seed in [3, 11] {
        let live = run(seed);
        let json = serde_json::to_string(&live.trace).unwrap();
        let (notices, stored, coverage) = (
            live.notices.clone(),
            live.stored.clone(),
            live.coverage.clone(),
        );
        let disks = live.disk_hashes();
        drop(live);
        let steps: Vec<Step> = serde_json::from_str(&json).unwrap();
        let mut replay = Cluster::new();
        replay.replay(&steps).unwrap();
        assert_eq!(notices, replay.notices);
        assert_eq!(stored, replay.stored);
        // The final tag comes from the scenario, which a bare replay of steps does not run.
        let mut expected = coverage;
        expected.remove("every message ended after recovery");
        assert_eq!(expected, replay.coverage);
        assert_eq!(disks, replay.disk_hashes());
    }
}
