//! What a node's code draws through the determinism SDK is its own (C-17: a seed gives one trace, and nothing on a node
//! reaches randomness the seed does not drive). The simulator gives each life of each node a stream of its own, from the
//! run's seed, the node and the life, and a draw goes on from the one before it, as a process's generator does. A
//! harness that seeds every node alike, or every poll afresh, hands two nodes, two draws or two lives the same values,
//! which no machine would, and code keyed by them (a nonce, a jitter, a seeded map's order) then agrees where production
//! never does; one that seeds from the machine gives a run two traces.
//!
//! Three nodes boot under `seed` and its faults, each draws `DRAWS` values; node 1 crashes and boots again and draws
//! `DRAWS` more; then the same under `seed + 1`. A node the faults left down when it is to draw boots first. It holds
//! the runs to:
//! - every value drawn in a run differs from every other: across nodes, across draws, and across lives;
//! - no value drawn under `seed` is drawn under `seed + 1`.
//!
//! Each value is 64 bits from a seeded generator, so two equal values among the 24 a check compares come by chance about
//! once in 2^56 runs, and a run that shows one has found a harness that hands the same stream twice.
//!
//! check = "what_a_node_draws_is_its_own"
//! covers = ["C-17"]
//! route = "dst"

use std::collections::BTreeMap;

use crate::suite::mbt::ThingsMachine;
use crate::{Ending, Entry};
use temper_sim::{Failure, Options, Scenario, Sim, Step};

pub const SCENARIOS: &[Entry] = &[Entry {
    name: "what_a_node_draws_is_its_own",
    run: what_a_node_draws_is_its_own,
}];

/// How many values each node draws in each of its lives.
const DRAWS: usize = 3;
/// The nodes of each run.
const NODES: [u64; 3] = [1, 2, 3];
/// The node that crashes and boots again, so that a second life draws.
const RESTARTED: u64 = 1;

/// Nothing this run hears changes what it checks.
struct Draws;
impl Scenario for Draws {}

/// Where a value was drawn: under which seed, on which node, in which life, and which draw of that life it was.
type Drawn = BTreeMap<(u64, u64, u64, usize), u64>;

pub fn what_a_node_draws_is_its_own(seed: u64) -> Ending {
    let mut drawn = Drawn::new();
    let mut last = String::new();
    for run_seed in [seed, seed.wrapping_add(1)] {
        match drawn_in_a_run(run_seed, &mut drawn) {
            Ok(trace) => last = trace,
            Err(failure) => {
                return Ending::failed(
                    failure.trace,
                    format!("transition {}: {}", failure.transition, failure.message),
                );
            }
        }
    }
    let mut first_place: BTreeMap<u64, (u64, u64, u64, usize)> = BTreeMap::new();
    for (place, value) in &drawn {
        if let Some(before) = first_place.insert(*value, *place) {
            return Ending::failed(last, said_twice(before, *place, *value));
        }
    }
    Ending::passed(last)
}

/// One run under `seed`: each node's draws in its first life, then the restarted node's in its second. Its trace hash.
fn drawn_in_a_run(seed: u64, drawn: &mut Drawn) -> Result<String, Failure> {
    let options = Options {
        nodes: NODES.to_vec(),
        ..Options::default()
    };
    let mut draws = Draws;
    let mut sim = Sim::<ThingsMachine>::start(seed, options, &mut draws)?;
    let failed = |sim: &Sim<ThingsMachine>, message: String| Failure {
        seed,
        transition: sim.world().transition(),
        message,
        trace: sim.trace_hash(),
    };
    for life in [1, 2] {
        if life == 2 {
            sim.apply(Step::Crash(RESTARTED), &mut draws)?;
            sim.apply(Step::Boot(RESTARTED), &mut draws)?;
        }
        let nodes = if life == 1 { &NODES[..] } else { &[RESTARTED][..] };
        for node in nodes {
            for draw in 0..DRAWS {
                let value = match sim.drawn_on(*node) {
                    Some(value) => value,
                    None => {
                        sim.apply(Step::Boot(*node), &mut draws)?;
                        let Some(value) = sim.drawn_on(*node) else {
                            return Err(failed(
                                &sim,
                                format!("node {node} was down after it booted, at draw {draw}"),
                            ));
                        };
                        value
                    }
                };
                drawn.insert((seed, *node, life, draw), value);
            }
        }
    }
    Ok(sim.trace_hash())
}

fn said_twice(before: (u64, u64, u64, usize), now: (u64, u64, u64, usize), value: u64) -> String {
    let at = |(seed, node, life, draw): (u64, u64, u64, usize)| {
        format!("seed {seed}'s node {node}, life {life}, draw {draw}")
    };
    format!(
        "{} drew {value:#018x}, as {} did: the simulator handed two places one stream",
        at(now),
        at(before)
    )
}
