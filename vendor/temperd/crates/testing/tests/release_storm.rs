//! Seeded storms of the plan's transfer and of what a second release adds, through `#[actor]`, with nodes moving between the
//! two releases under every fault.
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use temperd_dst::{all_probes, messaging_probes, timer_probes};
use temperd_testing::bank::Observed;
use temperd_testing::storm::{self, request_probes};

const STEPS: usize = 2_000;
// 600 seeds (up from 200) reaches "messaging: refusal names this node" on seeds 451, 569 and 586
// instead of leaving it unreached after the 989a29026d7f merge took upstream's NEVER_TAKEN list.
const SEEDS: u64 = 600;
/// Paths the storms must reach, or their passing audit is vacuous.
const REACHED: [&str; 19] = [
    // A refusal for an unknown name.
    "messaging: the owner's release lacks this message",
    "messaging: this node's release cannot run this",
    "messaging: a sender heard wrong release",
    "messaging: a sender heard cannot run",
    // A give-up, with no version in it.
    "messaging: a named node without the actor type gave up the record",
    "messaging: a sender without the actor type went straight to the picker",
    // The picker.
    "messaging: pick left out a node whose lease lacks the actor type",
    "messaging: pick left out a node that refused for room and shows room",
    "messaging: no node showed room, the send may wait",
    "messaging: no node can run this, and the send ended",
    "messaging: no node can run this, and the send waits",
    // What a second release adds, running where it can.
    "a new message ran",
    "a new payload ran",
    "a new type ran",
    "a new type's timer ran",
    // A rollback.
    "a rollback's message ended as never-ran",
    "a rollback's timer waited",
    // The end of each run.
    "every timer ended after recovery",
    "a node with an empty disk found the same",
];
/// The probes these seeds never take. The list is exact, so a probe that starts or stops being taken fails the test.
const NEVER_TAKEN: [&str; 30] = [
    // A start asks a failed store request again, so these stops need a store that answers wrongly or refuses for good:
    // crates/dst/tests/storage.rs reaches them, as wakes_storm.rs says of the same three.
    "ownership: startup probe failed",
    "ownership: lease read failed at startup",
    "ownership: the store refused the startup check for good",
    "execution: commit failed",
    "execution: handler returned OK past its limit",
    "execution: hook ran past its limit",
    "messaging: a lookup named a new address and closed the old connection",
    "messaging: answer for another process",
    "messaging: answer that says nothing",
    "messaging: arrival refused at the limit",
    "messaging: arrival with no body",
    "messaging: owner's lease names another node",
    "messaging: send ended at the peer's limit",
    "messaging: send too large",
    "ownership: epoch exhausted",
    "ownership: eviction refused, not idle",
    "ownership: give-up asked for an actor it holds",
    "ownership: handler observed a regressing TXID",
    "ownership: lease record names another node",
    "ownership: peer lease names another node",
    "requests: a kept value could not be read",
    "requests: a reply was too large to carry back",
    "requests: an ending came for a call this core does not hold",
    "storage: a different file held the TXID",
    "storage: a file waited behind an upload",
    "storage: a listed object was gone",
    "storage: conflicted upload read back missing",
    "storage: listing held an unknown name",
    "timers: a run planned after its actor left",
    "timers: a scanner record did not parse",
];

fn run(seed: u64) -> storm::Outcome {
    storm::run_releases(seed, STEPS).unwrap_or_else(|failure| {
        panic!(
            "{}\nreplay this with TestCluster::replay:\n{}",
            failure.error,
            serde_json::to_string(&failure.trace).unwrap()
        )
    })
}

#[test]
fn release_storms_keep_the_audit_clean_and_reach_every_required_path() {
    let mut reached: BTreeMap<&'static str, u64> = BTreeMap::new();
    let mut postponed = 0;
    // Seed 1200 races a give-up write with another claimant, and 648 ends a send on its third refusal.
    for seed in (0..SEEDS).chain([648, 1_200]) {
        let outcome = run(seed);
        postponed += outcome.timers_postponed;
        for path in outcome.coverage {
            *reached.entry(path).or_default() += 1;
        }
    }
    println!("runs reaching each path, of {SEEDS} plus seeds 648 and 1200: {reached:#?}");
    let missing: Vec<_> = REACHED
        .iter()
        .filter(|r| !reached.contains_key(*r))
        .collect();
    assert!(missing.is_empty(), "never reached: {missing:?}");
    assert!(
        postponed > 0,
        "a timer this release cannot name was postponed"
    );
    let never: BTreeSet<&str> = all_probes(true)
        .into_iter()
        .chain(messaging_probes())
        .chain(timer_probes())
        .chain(request_probes())
        .filter(|p| !reached.contains_key(p))
        .collect();
    assert_eq!(never, BTreeSet::from(NEVER_TAKEN), "probes never taken");
}

#[test]
fn a_seed_reproduces_the_same_release_storm() {
    for seed in [0, 7, 42, 201] {
        let (a, a_disks) = storm::releases_trace_of(seed, STEPS);
        let (b, b_disks) = storm::releases_trace_of(seed, STEPS);
        assert!(a == b, "seed {seed}: the traces differ");
        assert_eq!(a_disks, b_disks, "seed {seed}");
    }
}

/// A saved run replays on the simulator alone, with the same builds: the same refusals, messages and stored facts, with nothing
/// here deciding anything. Its disks are not compared. The storm's audit reads a restore's view with SQLite between steps, which
/// draws on the process's one random generator, so a local file's salts differ from a run with no audit. No fact does.
#[test]
fn a_release_storm_replays_from_its_trace() {
    for seed in [0, 3, 7, 42, 60] {
        let observed = Arc::new(Observed::default());
        let mut c = storm::start_releases(seed, observed.clone()).unwrap();
        let (notices, stored, paths) = storm::run_on(&mut c, seed, STEPS, &observed);
        let steps = serde_json::to_string(&c.sim().trace).unwrap();
        drop(c);

        let steps: Vec<temperd_dst::Step> = serde_json::from_str(&steps).unwrap();
        let mut c = storm::releases_builder_with_no_nodes(seed, Arc::new(Observed::default()))
            .start()
            .unwrap();
        c.replay(&steps)
            .unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        assert_eq!(format!("{:?}", c.sim().notices), notices, "seed {seed}");
        assert_eq!(format!("{:?}", c.sim().stored), stored, "seed {seed}");
        assert_eq!(c.sim().trace, steps, "seed {seed}");
        // `TestCluster` and this audit mark paths of their own, which a bare simulator does not, and each core's probes stay.
        let messaging = |paths: &str| {
            paths
                .split(", ")
                .filter(|p| p.contains("messaging: "))
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            messaging(&format!("{:?}", c.sim().coverage)),
            messaging(&paths),
            "seed {seed}"
        );
    }
}
