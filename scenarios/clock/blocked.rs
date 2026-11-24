//! A caller blocked inside the simulator lets the run's clock reach its waits while a front's step is on the wire (C-09:
//! the simulator injects the faults it draws and names, and nothing else). A step of the outside world on the wire is a
//! clock wait due a turn from now (`WaitKind::Wire`), and an ordinary move of the clock goes no further than that: 1 ms.
//! A step a front polls, such as its shell's put of a file on a node's vault, ends only when the front polls it again.
//! While the front is blocked inside a call of the simulator that runs the schedule itself (`Sim::run_task`,
//! `Sim::send`, `Sim::before_a_request`: a caller waiting on a stalled node, at a starting node's listener, or at its
//! door), nothing polls that step, so if it held the clock every ordinary move would go 1 ms, and a wait of the blocked
//! caller that needs the clock could not end within the steps any drive takes: the run would fail as wedged, though
//! nothing is wrong (the line review of 2f1bfb6b35: "can exhaust the listener drive while the front is blocked and
//! cannot poll a pending vault transfer"). A front's step is therefore a wait only in the transition of the front's own
//! turn (`Sim::a_fronts_turn`), whose next poll ends it.
//!
//! The cluster is production's machine for a transition table on two nodes (the suite's `Things`), each with a vault on
//! a store in the run's outside world, under the seed's faults. The front begins a put of `BYTES` bytes on the first node's vault
//! (`World::fronts_polling`), whose first step goes on the wire, and does not poll it again. It then blocks in a task of
//! the simulator (`Sim::run_task`) until the run's clock has gone `BLOCKED_MS` on from there: more than the 1 ms moves
//! of the steps a drive takes (`DRIVE_STEPS`) could go. A fault that takes the task's node down takes the task, and the
//! caller blocks again, up to `TRIES` times. It holds the run to:
//! - each task ends within the drive's steps, and one of them once the clock has gone `BLOCKED_MS` on.
//!
//! It tested nothing if the put's first step was not on the wire when the task began (its first poll ended it).
//!
//! check = "a_blocked_caller_lets_the_clock_reach_its_wait"
//! covers = ["C-09"]
//! route = "dst"

use core::cell::Cell;
use core::net::{IpAddr, Ipv4Addr};
use core::task::{Context, Poll, Waker};
use std::rc::Rc;

use crate::Ending;
use crate::suite::mbt::ThingsMachine;
use temper_sim::outside::Outside;
use temper_sim::{DRIVE_STEPS, Failure, Options, Scenario, Sim, VaultAt, World};

/// The nodes of the run.
const NODES: [u64; 2] = [1, 2];
/// Where the run's store is, in its outside world, and the cluster's name in it.
const STORE_HOST: &str = "store.cluster.example";
const STORE_ADDRESS: IpAddr = IpAddr::V4(Ipv4Addr::new(93, 184, 216, 40));
const STORE: &str = "http://store.cluster.example/vault";
const CLUSTER: &str = "blocked-cluster";
/// How many bytes the front puts: many pieces on the wire.
const BYTES: usize = 8_192;
/// How far the blocked caller waits the run's clock on: half again the drive's steps, each a 1 ms move.
const BLOCKED_MS: u64 = DRIVE_STEPS as u64 * 3 / 2;

/// How many times the caller blocks again after a fault took its task's node down.
const TRIES: usize = 8;

/// The run's clock, as each transition leaves it.
#[derive(Default)]
struct Clock {
    elapsed_ms: Rc<Cell<u64>>,
}
impl Scenario for Clock {
    fn across_nodes(&mut self, world: &World<'_>) -> Result<(), String> {
        self.elapsed_ms.set(world.elapsed_ms());
        Ok(())
    }
}

pub fn a_blocked_caller_lets_the_clock_reach_its_wait(seed: u64) -> Ending {
    let world = Outside::new(seed);
    world.name(STORE_HOST, vec![vec![STORE_ADDRESS]]);
    world.keeps_objects(STORE_ADDRESS);
    let options = Options {
        nodes: NODES.to_vec(),
        root_key: Some([7; 32]),
        vault: Some(VaultAt {
            store: STORE.to_owned(),
            cluster: CLUSTER.to_owned(),
            world,
        }),
        ..Options::default()
    };
    let mut clock = Clock::default();
    let judged = Sim::<ThingsMachine>::start(seed, options, &mut clock)
        .and_then(|mut sim| blocked(&mut sim, &mut clock, seed).map(|()| sim.trace_hash()));
    match judged {
        Ok(trace) => Ending::passed(trace),
        Err(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
    }
}

fn blocked(sim: &mut Sim<ThingsMachine>, clock: &mut Clock, seed: u64) -> Result<(), Failure> {
    let failed = |sim: &Sim<ThingsMachine>, message: String| Failure {
        seed,
        transition: sim.world().transition(),
        message,
        trace: sim.trace_hash(),
    };
    let (vault, from_ms) = {
        let world = sim.world();
        (world.vault(NODES[0]), world.elapsed_ms())
    };
    let Some(vault) = vault else {
        return Err(failed(sim, format!("nothing tested: node {} keeps no vault", NODES[0])));
    };
    let mut put = vault.storing("blocked/file".to_owned(), vec![0x5a; BYTES]);
    let first = {
        let world = sim.world();
        world.fronts_polling(true);
        let first = put.as_mut().poll(&mut Context::from_waker(Waker::noop()));
        world.fronts_polling(false);
        first
    };
    if first.is_ready() {
        return Err(failed(
            sim,
            "nothing tested: the front's put ended at its first poll, with no step on the wire".to_owned(),
        ));
    }
    clock.elapsed_ms.set(from_ms);
    let elapsed_ms = Rc::clone(&clock.elapsed_ms);
    let until_ms = from_ms.saturating_add(BLOCKED_MS);
    for _ in 0..TRIES {
        let elapsed_ms = Rc::clone(&elapsed_ms);
        let waited = core::future::poll_fn(move |_| {
            if elapsed_ms.get() >= until_ms {
                Poll::Ready(())
            } else {
                Poll::Pending
            }
        });
        if sim.run_task(waited, clock)?.is_some() {
            return Ok(());
        }
    }
    Err(failed(
        sim,
        format!("a fault took down the node of each of the blocked caller's {TRIES} tasks"),
    ))
}
