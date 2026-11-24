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

use crate::suite::mbt::ThingsMachine;
use crate::{Ending, Entry};
use temper_sim::{Event, Failure, Options, Scenario, Sim, World};

pub const SCENARIOS: &[Entry] = &[Entry {
    name: "a_node_left_alone_keeps_its_lease",
    run: a_node_left_alone_keeps_its_lease,
}];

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
