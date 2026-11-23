//! Wakes through `Router`: no step here hands a wake to a node. A scan finds an entry due, and the
//! wake finds its own way over the simulated network.
use temperd_dst::Cluster;
use temperd_dst::Step;
use temperd_dst::exec::{ExecTuning, HookMode, Op};
use temperd_dst::timers_scenarios::{
    MINUTE_MS, pass, pass_with, send_routed, set_timer, settle, settle_with, start_routed,
};
use temperd_ownership::LEASE_MS;

const A: &str = "account-42";

fn cluster(nodes: &[u64], tuning: ExecTuning) -> Cluster {
    let mut c = Cluster::new();
    start_routed(&mut c, nodes, tuning).unwrap();
    c
}
/// The nodes that hold the actor's record, if this setting has fired. A run that fires a timer
/// names its node in the record, and nothing else here takes the record away.
fn fired_on(c: &Cluster, actor: &str, setting: u64) -> Vec<u64> {
    let fired = c
        .restorable_timers(actor)
        .is_some_and(|t| t.fired.contains(&setting));
    if !fired {
        return vec![];
    }
    [1, 2, 3]
        .into_iter()
        .filter(|n| holds_record(c, actor, *n))
        .collect()
}
fn holds_record(c: &Cluster, actor: &str, node: u64) -> bool {
    let key = temperd_ownership::owner_key(actor);
    c.stored_objects("")
        .filter(|(k, _)| *k == key)
        .any(|(_, bytes)| {
            serde_json::from_slice::<temperd_ownership::Owner>(bytes)
                .ok()
                .and_then(|o| o.holder)
                .is_some_and(|h| h.node == node)
        })
}
fn no_step_carried_a_wake(c: &Cluster) {
    assert!(c.wakes.is_empty(), "{:?}", c.wakes);
    assert!(
        !c.trace
            .iter()
            .any(|s| matches!(s, Step::DeliverWake { .. } | Step::WakeArrives { .. })),
        "a step handed a wake to a node"
    );
}

/// The plan's test for step 8.
fn a_dead_nodes_timer_fires_elsewhere(owner: u64, other: u64) {
    let mut c = cluster(&[1, 2], ExecTuning::default());
    send_routed(
        &mut c,
        owner,
        A,
        1,
        vec![set_timer("t", 2 * MINUTE_MS, 0, 11)],
    )
    .unwrap();
    settle(&mut c).unwrap();
    assert!(
        matches!(c.sends.sent[&1].result, Some(Ok(_))),
        "{:?}",
        c.sends.sent[&1].result
    );
    c.step(Step::Crash(owner)).unwrap();
    pass(&mut c, 4 * MINUTE_MS + LEASE_MS).unwrap();
    assert_eq!(fired_on(&c, A, 11), vec![other]);
    assert!(
        c.coverage
            .contains("a wake sent through the router reached its actor")
    );
    no_step_carried_a_wake(&c);
}

#[test]
fn a_due_timer_on_a_dead_node_fires_on_another_node() {
    a_dead_nodes_timer_fires_elsewhere(2, 1);
}

#[test]
fn a_due_timer_fires_elsewhere_even_if_the_dead_node_was_the_scanner() {
    a_dead_nodes_timer_fires_elsewhere(1, 2);
}

/// The record names a node with a live lease, which has unloaded the actor. The scanner on another
/// node looks it up, and the wake crosses the network to load it there.
#[test]
fn a_wake_crosses_the_network_to_the_node_the_record_names() {
    let tuning = ExecTuning {
        idle_ms: 2_000,
        ..ExecTuning::default()
    };
    let mut c = cluster(&[1, 2], tuning);
    send_routed(&mut c, 2, A, 1, vec![set_timer("t", 5 * MINUTE_MS, 0, 11)]).unwrap();
    settle(&mut c).unwrap();
    pass(&mut c, 10_000).unwrap();
    assert!(c.activation(2, A).is_none(), "idle, so unloaded");
    pass(&mut c, 8 * MINUTE_MS).unwrap();
    assert!(c.coverage.contains("a wake crossed the network"));
    assert_eq!(fired_on(&c, A, 11), vec![2]);
    no_step_carried_a_wake(&c);
}

/// A hung handler stays hung, so nothing polls it again.
fn not_a_hung_handler(c: &Cluster, step: &Step) -> bool {
    let Step::Wake(node, _) = step else {
        return true;
    };
    let view = c
        .engine(*node)
        .and_then(|e| e.execution().view(&format!("busy/{node}")));
    !view.is_some_and(|v| v.running.is_some())
}
/// Keep every slot of this node busy with an actor whose handler does not end.
fn fill(c: &mut Cluster, node: u64, id: u64) {
    send_routed(c, node, &format!("busy/{node}"), id, vec![Op::Hang]).unwrap();
    settle_with(c, not_a_hung_handler).unwrap();
}
fn room_of_one() -> ExecTuning {
    ExecTuning {
        loaded_limit: 1,
        room_waiters: 1,
        ..ExecTuning::default()
    }
}

/// Node 1 is the scanner and has no room, so the wake goes to the node that shows room.
#[test]
fn a_full_scanner_places_a_wake_on_the_node_with_room() {
    let mut c = cluster(&[1, 2, 3], room_of_one());
    send_routed(&mut c, 2, A, 1, vec![set_timer("t", 2 * MINUTE_MS, 0, 11)]).unwrap();
    settle(&mut c).unwrap();
    c.step(Step::Crash(2)).unwrap();
    fill(&mut c, 1, 2);
    pass_with(&mut c, 4 * MINUTE_MS + LEASE_MS, not_a_hung_handler).unwrap();
    assert_eq!(fired_on(&c, A, 11), vec![3]);
    assert!(c.coverage.contains("messaging: pick chose another node"));
    no_step_carried_a_wake(&c);
}

/// A wake does not wait for room. It is dropped, and a later scan gets the timer fired once a slot
/// is free.
#[test]
fn a_wake_with_no_node_showing_room_is_dropped_and_a_later_scan_repeats_it() {
    let mut c = cluster(&[1, 2, 3], room_of_one());
    send_routed(&mut c, 2, A, 1, vec![set_timer("t", 2 * MINUTE_MS, 0, 11)]).unwrap();
    settle(&mut c).unwrap();
    c.step(Step::Crash(2)).unwrap();
    fill(&mut c, 1, 2);
    fill(&mut c, 3, 3);
    pass_with(&mut c, 4 * MINUTE_MS + LEASE_MS, not_a_hung_handler).unwrap();
    assert!(
        c.coverage
            .contains("messaging: a wake found no node with room")
    );
    assert!(fired_on(&c, A, 11).is_empty());
    // Only the hung message is still going, because the wake has ended.
    assert_eq!(c.router(1).unwrap().messaging().sends_in_progress(), 1);
    c.step(Step::Crash(3)).unwrap();
    c.step(Step::Boot(3)).unwrap();
    pass_with(&mut c, 12 * MINUTE_MS, not_a_hung_handler).unwrap();
    assert_eq!(fired_on(&c, A, 11), vec![3]);
    no_step_carried_a_wake(&c);
}

/// The frame is lost with its connection. The wake ends, and a later scan sends it again.
#[test]
fn a_wake_lost_with_its_connection_is_repeated_by_a_later_scan() {
    let tuning = ExecTuning {
        idle_ms: 2_000,
        ..ExecTuning::default()
    };
    let mut c = cluster(&[1, 2], tuning);
    send_routed(&mut c, 2, A, 1, vec![set_timer("t", 5 * MINUTE_MS, 0, 11)]).unwrap();
    settle(&mut c).unwrap();
    pass(&mut c, 10_000).unwrap();
    assert!(c.activation(2, A).is_none(), "idle, so unloaded");
    // Time moves on until a wake is out on the wire, and then the connection goes.
    let mut lost = false;
    for _ in 0..500 {
        c.step(Step::Advance(1_000)).unwrap();
        for node in [1, 2] {
            c.step(Step::Timer(node)).unwrap();
        }
        settle_with(&mut c, |_, s| !matches!(s, Step::NetCarry(_))).unwrap();
        if !c.net.frames.is_empty() {
            c.step(Step::NetBreak(1, 2)).unwrap();
            for step in c.net_fault_steps() {
                if matches!(step, Step::NetLose(_)) {
                    c.step(step).unwrap();
                }
            }
            lost = true;
            break;
        }
    }
    assert!(lost, "no wake went out");
    assert!(
        c.coverage
            .contains("a wake sent through the router was lost")
    );
    pass(&mut c, 12 * MINUTE_MS).unwrap();
    assert_eq!(fired_on(&c, A, 11), vec![2]);
    no_step_carried_a_wake(&c);
}

/// A hook that always fails loses the wake after the claim, and the entry stays for a later scan.
#[test]
fn a_load_that_fails_ends_the_wake_and_answers_its_sender() {
    let mut c = cluster(&[1, 2], ExecTuning::default());
    send_routed(
        &mut c,
        2,
        "poison/timer",
        1,
        vec![
            set_timer("t", 2 * MINUTE_MS, 0, 11),
            Op::SetHook(HookMode::Fail),
        ],
    )
    .unwrap();
    settle(&mut c).unwrap();
    c.step(Step::Crash(2)).unwrap();
    pass(&mut c, 4 * MINUTE_MS + LEASE_MS).unwrap();
    assert!(fired_on(&c, "poison/timer", 11).is_empty());
    let router = c.router(1).unwrap().messaging();
    assert_eq!(router.sends_in_progress(), 0);
    assert_eq!(router.arrivals_in_progress(), 0);
    assert!(!c.wake_entries().is_empty(), "the entry stays");
    no_step_carried_a_wake(&c);
}

/// Finding 280: when the first due scan's listing takes longer than the next scan's, a failed
/// first wake must still be retried on the next scan (within one scan period, not two).
#[test]
fn a_failed_first_wake_fires_within_one_scan_even_when_its_listing_was_slow() {
    let tuning = ExecTuning {
        idle_ms: 2_000,
        ..ExecTuning::default()
    };
    let mut c = cluster(&[1, 2], tuning);
    send_routed(&mut c, 2, A, 1, vec![set_timer("t", 5 * MINUTE_MS, 0, 11)]).unwrap();
    settle(&mut c).unwrap();
    pass(&mut c, 10_000).unwrap();
    assert!(c.activation(2, A).is_none(), "idle, so unloaded");
    let wake_list_ids = |c: &Cluster| -> Vec<temperd_dst::IoId> {
        c.operations()
            .filter_map(|(id, op, answered)| {
                (!answered
                    && matches!(
                        op,
                        temperd_ownership::store::Operation::List { prefix, .. } if prefix == "wake/"
                    ))
                .then_some(id)
            })
            .collect()
    };
    let mut lost = false;
    for _ in 0..500 {
        c.step(Step::Advance(1_000)).unwrap();
        for node in [1, 2] {
            c.step(Step::Timer(node)).unwrap();
        }
        // Hold every wake/ listing before it is answered so the first due scan takes 350 ms,
        // longer than the next scan's listing (0 ms).
        let lists = wake_list_ids(&c);
        if !lists.is_empty() {
            settle_with(&mut c, |_, s| {
                !matches!(s, Step::Apply(id) if lists.contains(id))
                    && !matches!(s, Step::NetCarry(_))
            })
            .unwrap();
            c.step(Step::Advance(350)).unwrap();
        }
        settle_with(&mut c, |_, s| !matches!(s, Step::NetCarry(_))).unwrap();
        if !c.net.frames.is_empty() {
            c.step(Step::NetBreak(1, 2)).unwrap();
            for step in c.net_fault_steps() {
                if matches!(step, Step::NetLose(_)) {
                    c.step(step).unwrap();
                }
            }
            lost = true;
            break;
        }
        settle(&mut c).unwrap();
    }
    assert!(lost, "no wake went out");
    assert!(
        c.coverage
            .contains("a wake sent through the router was lost")
    );
    // Align back to the 1 s tick grid so `pass` (which steps in 1 s ticks) wakes the scanner
    // right at `s1 + 60_000` (as production's `next_wakeup_ms()` does), rather than 350 ms late.
    c.step(Step::Advance(1_000 - 350)).unwrap();
    // One scan period (60 s) plus 10 s margin, well under two scans (120 s).
    pass(&mut c, MINUTE_MS + 10_000).unwrap();
    assert_eq!(
        fired_on(&c, A, 11),
        vec![2],
        "failed first wake did not retry and fire within one scan"
    );
    no_step_carried_a_wake(&c);
}
