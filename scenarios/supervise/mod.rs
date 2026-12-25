//! A deployment's supervisor does to a node only what that node needs when it gets to it (C-09: the simulator injects
//! the faults it draws and names, and nothing else). `Sim::supervise_now` brings back each node that is down and
//! replaces each that is not live and has nothing on its way, one after another, and while one it brought back
//! recovers, the seed's faults go on for every node. One that takes down a node still to be replaced leaves no process
//! to replace, and one that loses it leaves no disk either. A harness that crashes it all the same fails the run by a
//! step of its own, which no fault asked for (t-v2-sim-supervise-sends-stale-revive-steps, "node never booted").
//!
//! Five nodes (the suite's `Things`) run under the seed's faults, all the simulator draws by default, with no workload.
//! Each round the schedule runs `STEPS_BETWEEN` steps, so that time passes, and the supervisor brings back what it can.
//! Then every node up but the first and not kept from the bucket reboots, the first write of its startup check told it
//! timed out (`Sim::reboot_with_one_startup_write_timed_out`), and the work on its way is driven to its end with no
//! time passing, so that each waits to ask its store again. Last, the first node goes down by the scenario's own crash, and the
//! supervisor looks: it has a node to bring back, and after it nodes to replace. The scenario loses no node itself: only
//! a fault the seed draws can. It holds the run to:
//! - the supervisor's look ends with no failure, in every round.
//!
//! A round counts if, during the look, the first step that took a waiting node down in the life it waited in was one
//! only a fault draws: it was lost with its disk (`LoseNode`), lost power (`PowerLoss`) or died inside disk work
//! (`CrashInWork`). A plain `Crash` can't count: it is the same step whether a fault drew it or the supervisor took it to
//! replace the node. A node the look has replaced is in another life by then, so a later fault on it doesn't count
//! either. The run ends at the first round that counts, and says which it was and what took the node. It tested nothing
//! if none of `ROUNDS` counts.
//!
//! check = "a_supervisor_replaces_only_a_node_still_there"
//! covers = ["C-09"]
//! route = "dst"

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

use crate::suite::mbt::ThingsMachine;
use crate::{Ending, Entry};
use temper_sim::{Failure, Options, Scenario, Sim, Step};

pub const SCENARIOS: &[Entry] = &[Entry {
    name: "a_supervisor_replaces_only_a_node_still_there",
    run: a_supervisor_replaces_only_a_node_still_there,
}];

/// The nodes of each run: one to bring back, and four after it to replace, fewer once faults have taken some for good.
const NODES: [u64; 5] = [1, 2, 3, 4, 5];
/// The steps of the seed's schedule between two rounds, for time to pass and what lasts to end.
const STEPS_BETWEEN: usize = 50;
/// The most rounds a run tries for one that counts. With the fix (Sim::supervise re-checking each planned step), on
/// seeds 0 to 31 at e2dee44283 the round that counted was at most 1,678 (seed 10, warm submit
/// v2-cred-cutoff-20261201T220325Z-18122, when only `LoseNode` counted), so this is about three times the most seen.
const ROUNDS: usize = 5_000;

/// The scenario's own part in the run: no workload and no checks of its own, as the look is judged between rounds.
struct Look;

impl Scenario for Look {}

/// The first step during the look that took this node down, if only a fault draws that step: what it was.
fn taken_by_a_fault(steps: &[Step], node: u64) -> Option<&'static str> {
    let down = steps.iter().find(|step| match step {
        Step::Crash(n) | Step::PowerLoss(n, _) | Step::LoseNode(n) | Step::Shutdown(n) | Step::CrashInWork(n, ..) => {
            *n == node
        }
        _ => false,
    })?;
    match down {
        Step::LoseNode(_) => Some("lost with its disk"),
        Step::PowerLoss(..) => Some("lost power"),
        Step::CrashInWork(..) => Some("died inside disk work"),
        _ => None,
    }
}

pub fn a_supervisor_replaces_only_a_node_still_there(seed: u64) -> Ending {
    match looked_at(seed) {
        Ok(trace) => Ending::passed(trace),
        Err(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
    }
}

/// Rounds under `seed` until one counts. Its trace hash.
fn looked_at(seed: u64) -> Result<String, Failure> {
    let options = Options {
        nodes: NODES.to_vec(),
        ..Options::default()
    };
    let mut look = Look;
    let mut sim = Sim::<ThingsMachine>::start(seed, options, &mut look)?;
    let mut waited = 0_usize;
    for round in 1..=ROUNDS {
        sim.run_for(STEPS_BETWEEN, &mut look)?;
        sim.supervise_now(&mut look)?;
        let mut later = up(&sim);
        let Some((first, _)) = later.pop_first() else {
            continue;
        };
        let mut rebooted = BTreeMap::new();
        for node in later.into_keys() {
            // Its reboot begins with a crash, which a node that is down by now has no process for. A node the partition in
            // force keeps from the bucket hears no answer from it, so its write can't be told it timed out.
            if up(&sim).contains_key(&node)
                && !sim.cut_off_from_the_bucket().contains(&node)
                && sim.reboot_with_one_startup_write_timed_out(node, &mut look)?
            {
                rebooted.extend(up(&sim).remove_entry(&node));
            }
        }
        sim.drive(&mut look, |_| true, |_| false)?;
        sim.apply(Step::Crash(first), &mut look)?;
        // A node's retry is not due while no time has passed on it since it booted, so one still in the life it rebooted
        // into, its clock at 0, waits.
        let now = up(&sim);
        let waiting: BTreeMap<u64, u64> = rebooted
            .into_iter()
            .filter(|(node, (life, _))| now.get(node) == Some(&(*life, Some(0))))
            .map(|(node, (life, _))| (node, life))
            .collect();
        if !waiting.is_empty() {
            waited += 1;
            if waited == 1 {
                eprintln!(
                    "note: seed {seed}: round {round} is the first with nodes waiting as the supervisor looks: \
                     {waiting:?} (node, life), node {first} down, by transition {}",
                    sim.world().transition()
                );
            }
        }
        let before = sim.took(|_| true);
        sim.supervise_now(&mut look)?;
        let at = Cell::new(0_usize);
        let during = RefCell::new(Vec::new());
        // `Sim::took` hands over every step of the run in order; only the steps are wanted here, not its count.
        let _ = sim.took(|step| {
            if at.get() >= before {
                during.borrow_mut().push(step.clone());
            }
            at.set(at.get() + 1);
            false
        });
        let during = during.into_inner();
        let taken = waiting
            .keys()
            .find_map(|node| taken_by_a_fault(&during, *node).map(|how| (*node, how)));
        if let Some((node, how)) = taken {
            eprintln!(
                "note: seed {seed}: round {round} counts, {waited} with nodes waiting: node {node} {how} in the look, \
                 by transition {}",
                sim.world().transition()
            );
            return Ok(sim.trace_hash());
        }
    }
    Err(Failure {
        seed,
        transition: sim.world().transition(),
        message: format!(
            "nothing tested: no fault took a waiting node down during a supervisor's look in {ROUNDS} rounds, \
             {waited} with nodes waiting"
        ),
        trace: sim.trace_hash(),
    })
}

/// The nodes up now, in the run's order: each one's life, and the time on its own clock since that life began.
fn up(sim: &Sim<ThingsMachine>) -> BTreeMap<u64, (u64, Option<u64>)> {
    let world = sim.world();
    let nodes = world.nodes();
    nodes
        .iter()
        .map(|node| (node.id(), (node.boots(), node.mono_ms())))
        .collect()
}
