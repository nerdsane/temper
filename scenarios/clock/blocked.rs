//! A caller blocked inside the simulator lets the run's clock reach its waits while a front's step is on the wire (C-09:
//! the simulator injects the faults it draws and names, and nothing else). A step of the outside world on the wire is a
//! clock wait due a turn from now (`WaitKind::Wire`), and an ordinary move of the clock goes no further than that: 1 ms.
//! A step a front polls, such as its shell's transfer of a file to or from a node's vault, ends only when the front
//! polls it again. While the front is blocked inside a call of the simulator that runs the schedule itself
//! (`Sim::run_task`, `Sim::send`, `Sim::before_a_request`: a caller waiting on a stalled node, at a starting node's
//! listener, or at its authorizer), nothing polls that step, so if it held the clock every ordinary move would go 1 ms, and a
//! wait of the blocked caller that needs the clock could not end within the steps any drive takes: the run would fail as
//! wedged, though nothing is wrong (the line review of 2f1bfb6b35: "can exhaust the listener drive while the front is
//! blocked and cannot poll a pending vault transfer"). A front's step is therefore a wait only in the transition of the
//! front's own turn (`Sim::a_fronts_turn`), whose next poll ends it.
//!
//! The cluster is production's machine for a transition table on two nodes (the suite's `Things`), with an outside
//! world (`Options::outside`), under the seed's faults. The front resolves the store's name in that world, beginning
//! each resolution within its poll (`World::as_the_front`), as a shell begins its steps, until a resolution is on the
//! wire (one its first poll leaves pending, which only a step on the wire does), at most `ASKS` times, and does not
//! poll it again. Its step is the run's, polled by no node, so no fault to a node takes it off the wire. The front then
//! blocks in a task of the simulator (`Sim::run_task`) until the run's clock has gone `BLOCKED_MS` on: further than
//! `DRIVE_STEPS` ordinary moves of 1 ms go, each with the most a slow trip adds to it, its own length again. A fault
//! that takes the task's node down takes the task, and the caller blocks again; each try ends once its tries together
//! have taken `DRIVE_STEPS` transitions. It holds the run to:
//! - the blocked caller's wait ends within `DRIVE_STEPS` transitions.
//!
//! It tested nothing if none of the front's resolutions was on the wire as the caller blocked.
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
use temper_io::net::Network;
use temper_sim::outside::Outside;
use temper_sim::{DRIVE_STEPS, Failure, Options, OutsideWork, Scenario, Sim, World};

/// The nodes of the run.
const NODES: [u64; 2] = [1, 2];
/// A name the run's outside world resolves.
const STORE_HOST: &str = "store.cluster.example";
const STORE_ADDRESS: IpAddr = IpAddr::V4(Ipv4Addr::new(93, 184, 216, 40));
/// How many resolutions the front begins, at most, before one is on the wire: each goes on the wire for some turns
/// only at the outside world's odds of a wait.
const ASKS: usize = 512;
/// How far the blocked caller waits the run's clock on: past `DRIVE_STEPS` moves of 1 ms, each with a slow trip's most.
const BLOCKED_MS: u64 = 2 * DRIVE_STEPS as u64 + 1;

/// The run's clock and transition, as each transition leaves them.
#[derive(Default)]
struct Clock {
    at: Rc<Cell<(u64, usize)>>,
}
impl Scenario for Clock {
    fn across_nodes(&mut self, world: &World<'_>) -> Result<(), String> {
        self.at.set((world.elapsed_ms(), world.transition()));
        Ok(())
    }
}

pub fn a_blocked_caller_lets_the_clock_reach_its_wait(seed: u64) -> Ending {
    let world = Outside::new(seed);
    world.name(STORE_HOST, vec![vec![STORE_ADDRESS]]);
    let options = Options {
        nodes: NODES.to_vec(),
        outside: Some(OutsideWork {
            world: world.clone(),
            integrations: vec![],
        }),
        ..Options::default()
    };
    let mut clock = Clock::default();
    let judged = Sim::<ThingsMachine>::start(seed, options, &mut clock)
        .and_then(|mut sim| blocked(&mut sim, (&mut clock, &world), seed).map(|()| sim.trace_hash()));
    match judged {
        Ok(trace) => Ending::passed(trace),
        Err(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
    }
}

fn blocked(sim: &mut Sim<ThingsMachine>, (clock, world): (&mut Clock, &Outside), seed: u64) -> Result<(), Failure> {
    let failed = |sim: &Sim<ThingsMachine>, message: String| Failure {
        seed,
        transition: sim.world().transition(),
        message,
        trace: sim.trace_hash(),
    };
    let mut on_the_wire = None;
    for _ in 0..ASKS {
        // The front begins it within its poll, as a shell does: a step is keyed by who polled as it began.
        let (resolving, first) = sim.world().as_the_front(|| {
            let mut resolving = world.resolve(STORE_HOST, 443);
            let first = resolving.as_mut().poll(&mut Context::from_waker(Waker::noop()));
            (resolving, first)
        });
        if first.is_pending() {
            on_the_wire = Some(resolving);
            break;
        }
    }
    let Some(_resolving) = on_the_wire else {
        return Err(failed(
            sim,
            format!("nothing tested: none of the front's {ASKS} resolutions went on the wire"),
        ));
    };
    let (from_ms, from) = {
        let world = sim.world();
        (world.elapsed_ms(), world.transition())
    };
    clock.at.set((from_ms, from));
    let until_ms = from_ms.saturating_add(BLOCKED_MS);
    loop {
        let at = Rc::clone(&clock.at);
        // Ends once the clock is there, or, its wait not over, once the caller's tries have taken all their transitions.
        let waited = core::future::poll_fn(move |_| {
            let (elapsed_ms, transition) = at.get();
            if elapsed_ms >= until_ms {
                Poll::Ready(true)
            } else if transition.saturating_sub(from) >= DRIVE_STEPS {
                Poll::Ready(false)
            } else {
                Poll::Pending
            }
        });
        match sim.run_task(waited, clock)? {
            Some(true) => return Ok(()),
            Some(false) => {
                let left_ms = until_ms.saturating_sub(clock.at.get().0);
                return Err(failed(
                    sim,
                    format!(
                        "a task was still going after {DRIVE_STEPS} steps in all its tries: the blocked caller's wait \
                         of {BLOCKED_MS} ms had {left_ms} ms left"
                    ),
                ));
            }
            None => {}
        }
    }
}
