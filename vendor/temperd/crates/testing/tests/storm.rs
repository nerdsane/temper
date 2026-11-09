//! Seeded storms of the plan's transfer through `#[actor]`, under every fault, with an audit that reads what a restore would find.
use std::collections::{BTreeMap, BTreeSet};
use temperd_dst::{all_probes, messaging_probes, timer_probes};
use temperd_testing::storm::{self, request_probes};

const STEPS: usize = 2_000;
const SEEDS: u64 = 200;
/// Paths the storms must reach, or their passing audit is vacuous. These are the plan's list and what they rest on.
const REACHED: [&str; 19] = [
    "a crash forgot a request in flight",
    "a credit hung until its limit",
    "execution: hook failed",
    "a repeat credit",
    "a repeat transfer did nothing",
    "a transfer was declined",
    "a Response carried a reply",
    "a Response carried a handler's failure",
    "a Response carried never-ran",
    "a Response carried unknown",
    "a timer fired and was set again",
    "a Response followed a moved actor",
    "a Response waited out a full mailbox",
    "a Response's handler failed",
    "a doomed timer's firing failed",
    "a crash lost held replies",
    "a timer fired on an entry from an earlier owner",
    "every timer ended after recovery",
    "a node with an empty disk found the same",
];
/// The probes these seeds never take. The list is exact, so a probe that starts or stops being taken fails the test.
const NEVER_TAKEN: [&str; 39] = [
    "execution: commit failed",
    "execution: handler returned OK past its limit",
    "execution: hook ran past its limit",
    "messaging: a named node without the actor type gave up the record",
    "messaging: a sender heard cannot run",
    "messaging: a sender heard wrong release",
    "messaging: a sender without the actor type went straight to the picker",
    "messaging: a wake found no node that can run its actor",
    "messaging: answer for another process",
    "messaging: answer that says nothing",
    "messaging: arrival refused at the limit",
    "messaging: arrival with no body",
    "messaging: no node can run this, and the send ended",
    "messaging: no node can run this, and the send waits",
    "messaging: owner's lease names another node",
    "messaging: pick left out a node that refused this send",
    "messaging: pick left out a node whose lease lacks the actor type",
    "messaging: send ended at the peer's limit",
    "messaging: send too large",
    "messaging: the owner's release lacks this message",
    "messaging: this node's release cannot run this",
    "ownership: epoch exhausted",
    "ownership: eviction refused, not idle",
    "ownership: give-up asked for an actor it holds",
    "ownership: handler observed a regressing TXID",
    "ownership: handoff write conflicted",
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
    "timers: a rollback deleted the entry it took",
    "timers: a run planned after its actor left",
    "timers: a scanner record did not parse",
];

fn run(seed: u64) -> storm::Outcome {
    storm::run(seed, STEPS).unwrap_or_else(|failure| {
        panic!(
            "{}\nreplay this with TestCluster::replay:\n{}",
            failure.error,
            serde_json::to_string(&failure.trace).unwrap()
        )
    })
}

#[test]
fn storms_keep_the_audit_clean_and_reach_every_required_path() {
    let mut reached = BTreeMap::new();
    let (mut steps, mut debited, mut credited, mut lost, mut checks) = (0, 0, 0, 0, 0);
    for seed in 0..SEEDS {
        let o = run(seed);
        for path in &o.coverage {
            *reached.entry(*path).or_insert(0) += 1;
        }
        steps += o.steps;
        debited += o.transfers_debited;
        credited += o.transfers_credited;
        lost += o.counts.responses_lost;
        checks += o.money_checks;
    }
    println!(
        "{steps} steps, {debited} debited, {credited} credited, {lost} Responses lost, {checks} checks of the money"
    );
    println!("runs reaching each path, of {SEEDS}: {reached:#?}");
    let missing: Vec<_> = REACHED
        .iter()
        .filter(|r| !reached.contains_key(*r))
        .collect();
    assert!(
        missing.is_empty(),
        "never reached: {missing:?}, {reached:#?}"
    );
    assert!(credited > 0 && checks > 0);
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
fn every_seed_draws_a_usable_configuration_and_the_quiet_seeds_stay_quiet() {
    for seed in 0..SEEDS {
        let s = storm::swarm(seed);
        assert!(s.nodes.starts_with(&[1, 2]), "seed {seed}: {s:?}");
        assert!(s.nodes.len() <= 4, "seed {seed}: {s:?}");
        if seed % 2 == 1 {
            assert!(
                !s.pauses && !s.crashes && !s.power_loss,
                "seed {seed}: {s:?}"
            );
        }
    }
}

#[test]
fn a_seed_reproduces_the_same_storm() {
    for seed in [0, 7, 41, 202] {
        let (a, a_disks) = storm::trace_of(seed, STEPS);
        let (b, b_disks) = storm::trace_of(seed, STEPS);
        assert!(a == b, "seed {seed}: the traces differ");
        assert_eq!(a_disks, b_disks, "seed {seed}");
    }
}
