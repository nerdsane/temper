//! A node the world leaves alone keeps its lease (C-09: the simulator injects the faults it draws and names, and
//! nothing else). A node's lease lasts `lease_ms` from each renewal, and its timer renews it `renew_ms` after the last
//! one, so a node whose timer runs when it is due never sees its lease run out; a node whose timer is held past its
//! lease stops ("lease expired"), as production's does. A timer runs late in the simulator only through a fault it
//! draws and names (a paused node woken late, `woke_late`). A harness whose ordinary clock moves pass a timer that is
//! due holds a healthy node's timer as a stalled thread would, and a run with no fault then stops a node, which no
//! machine the world leaves alone does (seed 114 of `a_wait_answers_the_move_it_waits_for`, 24 November: nodes 1 and 2
//! stopped at 339,942 ms after the faults had ended, their timers due since 337,465 and 337,996 ms while the run
//! advanced its clock eight times).
//!
//! Three nodes boot with no faults and no workload, so each only renews its lease, and the run goes on for `LEASES` of
//! the seed's leases. No node's runtime may stop. A seed draws a lease of 3, 10 or 20 s and renews at a third of it; a
//! harness that starves a timer stops a node within a run on a 3 s lease, whose renewal has 2 s to spare, and hardly
//! ever on the longer ones, so the failure says the lease it ran on.
//!
//! check = "a_node_left_alone_keeps_its_lease"
//! covers = ["C-09"]
//! route = "dst"
//!
//! A node whose store is slow keeps its lease through a takeover too: a slow store is a fault the simulator names, and
//! it makes each renewal's trip take longer, never the run's clock pass a trip's end unseen (its doc below says how).
//!
//! check = "a_node_keeps_its_lease_while_its_store_is_slow"
//! covers = ["C-09"]
//! route = "dst"

use crate::suite::mbt::{ThingsMachine, a_things_actor, a_things_move};
use crate::{Ending, Entry};
use temper_sim::{Event, Failure, FaultKind, Options, Scenario, Sim, World};

pub const SCENARIOS: &[Entry] = &[
    Entry {
        name: "a_node_left_alone_keeps_its_lease",
        run: a_node_left_alone_keeps_its_lease,
    },
    Entry {
        name: "a_node_rides_out_one_failed_write_of_its_startup_check",
        run: a_node_rides_out_one_failed_write_of_its_startup_check,
    },
    Entry {
        name: "a_node_keeps_its_lease_while_its_store_is_slow",
        run: a_node_keeps_its_lease_while_its_store_is_slow,
    },
];

/// How many of the seed's leases the run leaves the nodes alone for, on its clock.
const LEASES: u64 = 200;
/// Transitions enough for `LEASES` renewals on three nodes, so the run ends on its clock, not its steps.
const STEPS: usize = 2_000_000;

/// Fails the run on the first stop a node's runtime says.
struct LeftAlone {
    /// The seed's lease, once the nodes have booted.
    lease_ms: u64,
}

impl LeftAlone {
    const fn until_ms(&self) -> u64 {
        self.lease_ms.saturating_mul(LEASES)
    }
}

impl Scenario for LeftAlone {
    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        if let Event::Stopped { node, reason } = event {
            return Err(format!(
                "node {node}'s runtime stopped at {} ms with no fault drawn, on {}: {reason}",
                world.elapsed_ms(),
                if self.lease_ms == u64::MAX {
                    "a lease not yet drawn".to_owned()
                } else {
                    format!("a {} ms lease", self.lease_ms)
                }
            ));
        }
        Ok(())
    }
    fn done(&self, world: &World<'_>) -> bool {
        world.elapsed_ms() >= self.until_ms()
    }
}

pub fn a_node_left_alone_keeps_its_lease(seed: u64) -> Ending {
    let options = Options {
        nodes: vec![1, 2, 3],
        steps: STEPS,
        faults: vec![],
        ..Options::default()
    };
    // Until the nodes have booted, the run ends on nothing but its steps.
    let mut left = LeftAlone { lease_ms: u64::MAX };
    let judged = Sim::<ThingsMachine>::start(seed, options, &mut left).and_then(|mut sim| {
        left.lease_ms = sim.lease_ms();
        sim.run(&mut left)?;
        let elapsed = sim.world().elapsed_ms();
        let until_ms = left.until_ms();
        if elapsed < until_ms {
            return Err(Failure {
                seed,
                transition: sim.world().transition(),
                message: format!("nothing tested: the run used its {STEPS} steps by {elapsed} ms, short of {until_ms}"),
                trace: sim.trace_hash(),
            });
        }
        Ok(sim.trace_hash())
    });
    match judged {
        Ok(trace) => Ending::passed(trace),
        Err(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
    }
}

/// How many of the seed's leases a node rebooted with one failed startup write is given to come up and stay up.
const COME_UP_LEASES: u64 = 4;

/// A node's startup check of its store rides out one failed request (t-v2-startup-check-stops-on-one-store-failure).
/// Under t-v2-deploy-accepted-never-served's slow store and its seeds' store faults, nodes that booted stopped again
/// and again ("S3 startup conditional-write probe failed", 185 stops on seeds 0 and 1, up to 132 boots of a node):
/// temperd's check (`crates/ownership/src/lease.rs`, `probe_result`) stops the node on any answer but the one each
/// write expects, a request that timed out among them, where its lease's own writes try again. One R2 request in many
/// times out; a node that stops for it, boots, and checks again under the same odds can stay down.
///
/// Three nodes boot with no faults and no workload and pass one lease. Then each in turn dies and boots again, and the
/// first write of its startup check is told it timed out, while the write stays on its way and may still land
/// (`Sim::reboot_with_one_startup_write_timed_out`), and the nodes pass `COME_UP_LEASES` of the seed's leases. No node's
/// runtime may stop. If no write of a check was on its way to be told so, it says "nothing tested" and fails.
pub fn a_node_rides_out_one_failed_write_of_its_startup_check(seed: u64) -> Ending {
    let nodes = vec![1, 2, 3];
    let options = Options {
        nodes: nodes.clone(),
        steps: STEPS,
        faults: vec![],
        ..Options::default()
    };
    let mut left = LeftAlone { lease_ms: u64::MAX };
    let judged = Sim::<ThingsMachine>::start(seed, options, &mut left).and_then(|mut sim| {
        left.lease_ms = sim.lease_ms();
        sim.pass(left.lease_ms, &nodes, &mut left)?;
        for node in nodes.iter().copied() {
            if !sim.reboot_with_one_startup_write_timed_out(node, &mut left)? {
                return Err(Failure {
                    seed,
                    transition: sim.world().transition(),
                    message: format!(
                        "nothing tested: node {node} booted with no write of its startup check on its way"
                    ),
                    trace: sim.trace_hash(),
                });
            }
            sim.pass(left.lease_ms.saturating_mul(COME_UP_LEASES), &nodes, &mut left)?;
        }
        Ok(sim.trace_hash())
    });
    match judged {
        Ok(trace) => Ending::passed(trace),
        Err(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
    }
}

/// How many of the seed's leases the nodes pass with their store slow.
const SLOW_LEASES: u64 = 60;
/// The records the run loads before it passes time, so each node holds some and a takeover has a holder to creep on.
const HELD: usize = 6;
/// How often a takeover is drawn, against the scheduler's 10,000 ordinary moves: ten times its usual weight at the
/// lowest rate, as at its usual odds the step logs of seeds 8 and 11 at 886f48f089 showed one creep each.
const TAKEOVER_RATE: u32 = 120;

/// A node keeps its lease while every request to its store is slow (t-v2-sim-store-waits-stop-the-clock). Under the
/// slow store of t-v2-deploy-accepted-never-served, nodes stopped on "lease expired" again and again (up to 581 boots
/// of a node): the run's clock moved past a renewal's timer or its trip to the store (83 to 257 ms) in one move, a
/// tick of `Sim::pass`, a wait for an answer, or a takeover's creep (`FaultKind::Takeover`), which moves the creeping
/// node's clock ahead a third of a lease at once with its renewal still on its way. A real slow store answers when its
/// trip ends, so a node's renewals go on as its lease asks, only each slower by its trip.
///
/// Three nodes boot, with takeovers the only fault drawn, `TAKEOVER_RATE` in 10,000 moves. Each is given records of
/// the things app to hold, every store request is made slow (`Sim::slow_store_requests`), and the nodes pass
/// `SLOW_LEASES` of the seed's leases by `Sim::pass`, as a written schedule passes time. No node's runtime may stop,
/// and a stop says how many creeps the run had seen and slow trips been taken by then. If by the end it saw no creep
/// or no request took a slow trip, it says "nothing tested" and fails.
/// Fails the run on the first stop a node's runtime says, while its store is slow and the seed's takeovers are on.
struct Slowed {
    /// The seed's lease, once the nodes have booted.
    lease_ms: u64,
}

impl Scenario for Slowed {
    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        if let Event::Stopped { node, reason } = event {
            return Err(format!(
                "node {node}'s runtime stopped at {} ms on a {} ms lease, with its store slow and the seed's takeovers \
                 on, faults that only slow a renewal: {reason}",
                world.elapsed_ms(),
                self.lease_ms
            ));
        }
        Ok(())
    }
}

pub fn a_node_keeps_its_lease_while_its_store_is_slow(seed: u64) -> Ending {
    let nodes = vec![1, 2, 3];
    let options = Options {
        nodes: nodes.clone(),
        steps: STEPS,
        faults: vec![FaultKind::Takeover],
        rates: vec![(FaultKind::Takeover, TAKEOVER_RATE)],
        ..Options::default()
    };
    let mut slowed = Slowed { lease_ms: u64::MAX };
    let judged = Sim::<ThingsMachine>::start(seed, options, &mut slowed).and_then(|mut sim| {
        slowed.lease_ms = sim.lease_ms();
        sim.slow_store_requests();
        let mut held = Ok(());
        for at in 0..HELD {
            let id = format!("held{at}");
            let body = a_things_move(&id, &format!("{id}-a"), "a");
            held = sim
                .send(nodes[at % nodes.len()], &a_things_actor(&id), &body, &mut slowed)
                .map(|_| ());
            if held.is_err() {
                break;
            }
        }
        // Time passes in sixths of a lease, and between them the run looks for a creep: a node's wall clock a third of a
        // lease or more ahead of another's, which nothing else in this run moves (a takeover that lands, replacing a
        // live holder, needs work this run does not send, so `fired` counts none).
        let (lease_ms, mut gone_ms, mut creeps, mut ahead) = (slowed.lease_ms, 0, 0_u64, false);
        let mut passed = held;
        while passed.is_ok() && gone_ms < lease_ms.saturating_mul(SLOW_LEASES) {
            passed = sim.pass(lease_ms / 6, &nodes, &mut slowed);
            gone_ms = gone_ms.saturating_add(lease_ms / 6);
            let walls: Vec<u64> = sim.world().nodes().iter().filter_map(|node| node.wall_ms()).collect();
            let (most, least) = (walls.iter().max(), walls.iter().min());
            let gap_ms = most.zip(least).map_or(0, |(most, least)| most.saturating_sub(*least));
            creeps = creeps.saturating_add(u64::from(gap_ms >= lease_ms / 3 && !ahead));
            ahead = gap_ms >= lease_ms / 3;
        }
        let trips = sim.slow_store_trips();
        passed.map_err(|failure| Failure {
            message: format!(
                "{} ({creeps} creeps seen and {trips} slow trips to the store taken by then)",
                failure.message
            ),
            ..failure
        })?;
        if creeps == 0 || trips == 0 {
            return Err(Failure {
                seed,
                transition: sim.world().transition(),
                message: format!("nothing tested: {creeps} creeps seen, {trips} slow trips to the store taken"),
                trace: sim.trace_hash(),
            });
        }
        Ok(sim.trace_hash())
    });
    match judged {
        Ok(trace) => Ending::passed(trace),
        Err(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
    }
}
