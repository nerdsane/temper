//! Seeded fault storms with messages crossing a simulated network, and proof that each replays
//! from its seed.
use std::collections::{BTreeMap, BTreeSet};
use temperd_dst::scenarios::{MessagingKind, Swarm, messaging_storm};
use temperd_dst::{Cluster, Step, all_probes, messaging_probes};

const STEPS: usize = 1_500;
const SEEDS: u64 = 800;
/// Paths the storms must reach, or their passing audit is vacuous.
const REACHED: [&str; 22] = [
    "a sender heard moved",
    "a sender heard fenced",
    "a resend got a reply",
    "a frame arrived after its connection broke",
    "an answer was lost with its connection",
    "three refusals ended a send",
    "a sender heard at capacity",
    "a full node gave up a record",
    "a message got through on another node",
    "a message refused at shutdown",
    "a caller ended at once on a refusal that has to wait",
    "a handler's message waited and got through",
    "a handler's message used up its budget",
    "a send with the helper's budget waited and got through",
    "a sender heard mailbox full",
    "a sender heard load failed",
    "a sender got the unknown error",
    "the unknown error covered a message that ran",
    "the unknown error covered a message that had not run",
    "a connection failed to open",
    "a message was over the size limit",
    "every send ended after recovery",
];

/// Code probes no run takes: every other one is reached, or this list is out of date.
const NEVER_TAKEN: [&str; 34] = [
    // Since 9eab5a92b a load with no message stops below a full node only, which the storms' limits do not set up
    // while such a load waits: tests/execution.rs a_load_with_no_message_leaves_the_last_places_to_messages reaches it.
    "execution: loads with no message wait, leaving the last places to messages",
    // A start asks a failed store request again, so these stops need a store that answers wrongly or refuses for
    // good: tests/storage.rs a_start_stops_on_a_foreign_probe_object_or_lease_record and
    // a_start_stops_when_its_store_refuses_a_check_request_for_good reach them.
    "ownership: startup probe failed",
    "ownership: lease read failed at startup",
    "ownership: the store refused the startup check for good",
    // Reached by wakes_storm.rs once a start rides out a failed request; these 800 seeds no longer draw it.
    "ownership: give-up write could not be confirmed",
    "execution: commit failed",
    "messaging: a lookup named a new address and closed the old connection",
    "messaging: a named node without the actor type gave up the record",
    "messaging: a sender heard cannot run",
    "messaging: a sender heard wrong release",
    "messaging: a sender without the actor type went straight to the picker",
    "messaging: a wake could not load its actor",
    "messaging: a wake found its actor's record naming another node",
    "messaging: a wake found no node that can run its actor",
    "messaging: a wake found no node with room",
    "messaging: answer for another process",
    "messaging: answer that says nothing",
    "messaging: arrival with no body",
    "messaging: no node can run this, and the send ended",
    "messaging: owner's lease names another node",
    "messaging: pick left out a node whose lease lacks the actor type",
    "messaging: the owner's release lacks this message",
    "messaging: this node's release cannot run this",
    "ownership: epoch exhausted",
    "ownership: eviction refused, not idle",
    "ownership: give-up asked for an actor it holds",
    "ownership: handler observed a regressing TXID",
    "ownership: lease record names another node",
    "ownership: peer lease names another node",
    "storage: a different file held the TXID",
    "storage: a file waited behind an upload",
    "storage: a listed object was gone",
    "storage: conflicted upload read back missing",
    "storage: listing held an unknown name",
];

fn run(seed: u64) -> Cluster {
    let mut c = Cluster::new();
    if let Err(e) = messaging_storm(&mut c, seed, STEPS) {
        panic!(
            "seed {seed}: {e}\nreplay this with temperd-dst replay:\n{}",
            serde_json::to_string(&c.trace).unwrap()
        );
    }
    c
}

#[test]
fn messaging_storms_keep_the_audit_clean_and_reach_every_required_path() {
    let mut reached = BTreeMap::new();
    let mut ended = [0u64; 4];
    let mut measures = temperd_dst::messaging::Measures::default();
    for seed in 0..SEEDS {
        let c = run(seed);
        for path in &c.coverage {
            *reached.entry(*path).or_insert(0) += 1;
        }
        assert!(c.sends.unfinished().is_empty(), "seed {seed}");
        ended[0] += c.sends.ok;
        ended[1] += c.sends.never_ran;
        ended[2] += c.sends.unknown;
        ended[3] += c.sends.handler_errors;
        let m = c.messaging_measures();
        measures.lookup_reads += m.lookup_reads;
        measures.lease_reads += m.lease_reads;
        measures.over_peer_limit += m.over_peer_limit;
        measures.over_arrival_limit += m.over_arrival_limit;
        measures.handler_send_errors += m.handler_send_errors;
        measures.refusal_limit_ended += m.refusal_limit_ended;
        measures.client_retries += m.client_retries;
        measures.highest_peer_waiting = measures.highest_peer_waiting.max(m.highest_peer_waiting);
        measures.highest_arrivals_held =
            measures.highest_arrivals_held.max(m.highest_arrivals_held);
    }
    println!("runs reaching each path, of {SEEDS}: {reached:#?}");
    println!(
        "sends: {} replies, {} never ran, {} unknown, {} handler errors",
        ended[0], ended[1], ended[2], ended[3]
    );
    println!("{measures:#?}");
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
        .chain(messaging_probes())
        .filter(|p| !reached.contains_key(p))
        .collect();
    assert_eq!(never, BTreeSet::from(NEVER_TAKEN), "probes never taken");
}

#[test]
fn every_swarm_seed_draws_a_usable_configuration_and_the_quiet_seeds_stay_quiet() {
    for seed in 0..SEEDS {
        let s: Swarm<MessagingKind> = Swarm::messaging(seed);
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
fn a_seed_reproduces_the_same_messaging_storm() {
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
fn a_saved_messaging_storm_replays_exactly_after_a_json_round_trip() {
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
        // The final tags come from the scenario, which a bare replay of steps does not run.
        let mut expected = coverage;
        expected.remove("every message ended after recovery");
        expected.remove("every send ended after recovery");
        assert_eq!(expected, replay.coverage);
        assert_eq!(disks, replay.disk_hashes());
    }
}
