//! Seeded fault storms, and proof that a run is a pure function of its seed.
use std::collections::{BTreeMap, BTreeSet};
use temperd_dst::scenarios::{StormKind, Swarm, late_read, storm, takeover};
use temperd_dst::{Cluster, Schedule, Step, all_probes, stream_seed};

const STEPS: usize = 1_000;
const SEEDS: u64 = 400;
/// Paths the storm must reach, or its passing audit is vacuous.
const REACHED: [&str; 23] = [
    "every handled reply left after the faults stopped",
    "every actor served after the faults stopped",
    "reply released",
    "check repeated after an unknown result",
    "check fenced an owner",
    "handoff",
    "lease expiry stopped a node",
    "restart",
    "resolved an unknown owner write",
    "restored a non-empty history",
    "routed to a live owner",
    "restored from a later snapshot",
    "listing with a gap",
    "upload landed after a newer claim",
    "restore skipped an empty epoch",
    "the log was reset",
    "checkpoint ran",
    "a file batched several commits",
    "reused the local file",
    "restored after power loss",
    "failed upload retried",
    "lost upload response read back",
    "corrupted upload",
];

/// The code probes these storms never take. Some need a fault the simulator does not
/// model (a deleted or foreign object, a misconfigured lease); some would mean a bug (a
/// regressing TXID); the harness evicts only idle actors and hands off only after a
/// close. The list is exact, so a probe that starts or stops being taken fails the test.
///
/// The startup check asks a failed store request again, so its stops need a store that answers wrongly or refuses for
/// good: a foreign object at the probe key (`startup probe failed`), bytes that are no lease (`lease read failed at
/// startup`) or AccessDenied (`refused ... for good`), which tests/storage.rs
/// a_start_stops_on_a_foreign_probe_object_or_lease_record and a_start_stops_when_its_store_refuses_a_check_request_for_good
/// reach. Before, one failed request stopped a node in every one of these seeds. A handoff's write conflicts in too
/// few seeds for 400 to be sure of one (1 of 400 at main 81fe9de7d2; 0 of 400 with the startup retry): v2's
/// `checks/63-temperd-storm` soak of 2,000 seeds reaches it (6 of 2,000), and so does execution_storm.rs.
const NEVER_TAKEN: [&str; 20] = [
    "ownership: startup probe failed",
    "ownership: the store refused the startup check for good",
    "ownership: lease read failed at startup",
    "ownership: handoff write conflicted",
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
    "storage: listing held an unknown name",
    "storage: a listed object was gone",
    "storage: a different file held the TXID",
    "storage: conflicted upload read back missing",
];
/// Tags the storm scenario adds itself, which a bare replay of its steps does not.
const SCENARIO_TAGS: [&str; 2] = [
    "every handled reply left after the faults stopped",
    "every actor served after the faults stopped",
];

fn run(seed: u64) -> Cluster {
    let mut c = Cluster::new();
    if let Err(e) = storm(&mut c, seed, STEPS) {
        panic!(
            "seed {seed}: {e}\nreplay this with temperd-dst replay:\n{}",
            serde_json::to_string(&c.trace).unwrap()
        );
    }
    c
}

fn objects(c: &Cluster) -> BTreeMap<String, Vec<u8>> {
    c.stored_objects("actors/")
        .map(|(key, bytes)| (key.to_owned(), bytes.to_vec()))
        .collect()
}

#[test]
fn storms_keep_the_audit_clean_and_reach_every_protocol_path() {
    let mut reached = BTreeMap::new();
    let mut acknowledged = 0;
    for seed in 0..SEEDS {
        let c = run(seed);
        for path in &c.coverage {
            *reached.entry(*path).or_insert(0) += 1;
        }
        acknowledged += (1..=200)
            .filter(|id| c.audit.call(*id).is_some_and(|call| call.reply().is_some()))
            .count();
    }
    println!("runs reaching each path, of {SEEDS}: {reached:#?}");
    println!("acknowledged calls: {acknowledged}");
    let missing: Vec<_> = REACHED
        .iter()
        .filter(|r| !reached.contains_key(*r))
        .collect();
    assert!(
        missing.is_empty(),
        "never reached: {missing:?}, {reached:?}"
    );
    assert!(acknowledged > 300, "only {acknowledged} acknowledged calls");
    let never: BTreeSet<&str> = all_probes(false)
        .into_iter()
        .filter(|p| !reached.contains_key(p))
        .collect();
    assert_eq!(never, BTreeSet::from(NEVER_TAKEN), "probes never taken");
}

#[test]
fn every_swarm_seed_draws_a_usable_configuration_and_seeds_differ() {
    let swarms: Vec<Swarm<StormKind>> = (0..SEEDS).map(Swarm::storm).collect();
    for (seed, s) in swarms.iter().enumerate() {
        assert!(s.nodes.starts_with(&[1, 2]), "seed {seed}: {s:?}");
        assert!(s.nodes.len() <= 4, "seed {seed}: {s:?}");
        let t = s.timing;
        assert!(t.renew_ms < t.lease_ms / 2, "seed {seed}: {t:?}");
        assert!(t.request_ms <= t.lease_ms / 3, "seed {seed}: {t:?}");
        assert_eq!(
            *s,
            Swarm::storm(seed as u64),
            "a seed draws one configuration"
        );
    }
    let counts: BTreeSet<usize> = swarms.iter().map(|s| s.nodes.len()).collect();
    let leases: BTreeSet<u64> = swarms.iter().map(|s| s.timing.lease_ms).collect();
    assert_eq!(counts, BTreeSet::from([2, 3, 4]));
    assert_eq!(leases, BTreeSet::from([3_000, 10_000, 20_000]));
    for on in [
        |s: &Swarm<StormKind>| s.pauses,
        |s: &Swarm<StormKind>| s.crashes,
        |s: &Swarm<StormKind>| s.power_loss,
    ] {
        let with = swarms.iter().filter(|s| on(s)).count();
        assert!(with > 200 && with < 380, "{with} of {SEEDS} seeds");
    }
}

#[test]
fn each_stream_has_a_seed_of_its_own_and_the_mix_is_stable() {
    // A change here moves every storm seed, and the soak seeds the docs quote with it.
    assert_eq!(stream_seed(0, "class"), 14_643_091_741_794_131_811);
    assert_eq!(stream_seed(1, "class"), 16_612_636_407_434_978_477);
    let labels = [
        "class", "pick", "work", "fault", "swarm", "quiet", "recover", "disk",
    ];
    let seeds: BTreeSet<u64> = (0..64)
        .flat_map(|seed| labels.map(|label| stream_seed(seed, label)))
        .collect();
    assert_eq!(seeds.len(), 64 * labels.len());
    // Drawing from one stream leaves another where it was.
    let mut alone = Schedule::stream(9, "fault");
    let expected: Vec<usize> = (0..32).map(|_| alone.choose(1_000)).collect();
    let mut work = Schedule::stream(9, "work");
    let mut fault = Schedule::stream(9, "fault");
    let mut got = vec![];
    for _ in 0..32 {
        work.choose(7);
        work.choose(1_000_000);
        got.push(fault.choose(1_000));
    }
    assert_eq!(expected, got);
}

#[test]
fn a_seed_reproduces_the_same_run() {
    // One cluster at a time, because SQLite's random generator is process-wide.
    for seed in [0, 7, 41] {
        let a = run(seed);
        let (trace, notices, stored) = (a.trace.clone(), a.notices.clone(), a.stored.clone());
        let disks = a.disk_hashes();
        let bucket = objects(&a);
        drop(a);
        let b = run(seed);
        assert_eq!(trace, b.trace);
        assert_eq!(notices, b.notices);
        assert_eq!(stored, b.stored);
        assert_eq!(disks, b.disk_hashes());
        assert!(!bucket.is_empty());
        // Timestamps, compression and checksums included: every stored byte repeats.
        assert_eq!(bucket, objects(&b));
    }
}

#[test]
fn different_seeds_produce_different_runs() {
    let one = run(1).trace;
    assert_ne!(one, run(2).trace);
}

#[test]
fn a_saved_schedule_replays_exactly_after_a_json_round_trip() {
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
        let mut expected = coverage;
        for tag in SCENARIO_TAGS {
            expected.remove(tag);
        }
        assert_eq!(expected, replay.coverage);
        assert_eq!(disks, replay.disk_hashes());
    }
}

#[test]
fn observations_from_a_running_cluster_match_a_fresh_replay() {
    let journal = |c: &Cluster| serde_json::to_value(c.observations().unwrap()).unwrap();
    for capture in [
        takeover as fn(&mut Cluster, u64) -> Result<(), String>,
        |c, _| late_read(c),
    ] {
        let mut live = Cluster::new();
        live.record_observations("account-42").unwrap();
        capture(&mut live, 4).unwrap();
        let (trace, notices, recorded) = (live.trace.clone(), live.notices.clone(), journal(&live));
        drop(live);
        let mut replay = Cluster::new();
        replay.record_observations("account-42").unwrap();
        replay.replay(&trace).unwrap();
        assert_eq!(notices, replay.notices);
        assert_eq!(recorded, journal(&replay));
    }
}

#[test]
fn the_journal_refuses_steps_the_model_cannot_express() {
    let mut c = Cluster::new();
    c.record_observations("account-42").unwrap();
    c.step(Step::Boot(1)).unwrap();
    let err = c.step(Step::SkewWall(1, -1)).unwrap_err();
    assert!(err.contains("outside this projection"), "{err}");
    let err = c.step(Step::Advance(1)).unwrap_err();
    assert!(err.contains("lease ticks"), "{err}");
    let err = c.step(Step::Boot(3)).unwrap_err();
    assert!(err.contains("nodes 1 and 2"), "{err}");
}
