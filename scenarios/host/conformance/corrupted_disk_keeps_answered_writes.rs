//! Known failing on the pinned runtime, so it declares no covers line until the lead rules on it.
//! fact = "every answered write is in every later restore, on a disk that returns what no one wrote"
//!
//! Nothing in the seam says a local disk may return what no one wrote, and the standard for the simulator
//! says it must be tried, so what the pinned runtime does with it is news either way. First it is tried at
//! random, among crashes, and it must land. Then on one script: node 1 writes enough to reach its database
//! file, and that write is answered. One byte of a key changes in the file. More writes follow, each
//! answered, until a snapshot has been stored from that file. Node 1 dies, and the node that restores the
//! actor must hold every answered write. The harness's audit may end the run sooner, for a file that holds
//! what its owner never committed.
use super::scripted::{ACTOR, held_by_node_1, lease_runs_out};
use crate::Ending;
use crate::sample::{Sample, ids_in_reply, request, row_key, written};
use crate::workload::{Writes, ending, folded, run_seed};
use std::collections::BTreeSet;
use temper_sim::{Event, Failure, FaultKind, JobKind, Options, Request, Scenario, Schedule, Sim, Step, World, node_of};

const BULK_FIRST: u64 = 100;
const BULK_PAIRS: u64 = 40;
const DAMAGED: u64 = BULK_FIRST + 7;
const NEXT_WRITE: u64 = 1_000;
/// A snapshot comes well within this many more files.
const MOST_WRITES: u64 = 24;
const SEEDS_AT_RANDOM: u64 = 16;

struct Load(Writes);
impl Scenario for Load {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.0.next(rng)
    }
}

#[derive(Default)]
struct Watch {
    answered: BTreeSet<u64>,
    restored: Option<(u64, u64, Vec<u64>)>,
}
impl Scenario for Watch {
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Answered { reply, .. } => self.answered.extend(ids_in_reply(reply)),
            Event::Restored { node, epoch, rows, .. } if *epoch > 1 => {
                self.restored = Some((*node, *epoch, written(rows)))
            }
            _ => {}
        }
        Ok(())
    }
}

fn scripted(seed: u64, checks: &mut Watch) -> Result<Sim<Sample>, Failure> {
    let mut sim = held_by_node_1(seed, checks)?;
    sim.send(1, ACTOR, format!("bulk {BULK_FIRST} {BULK_PAIRS}").as_bytes(), checks)?;
    let on_node_1 = |step: &Step| node_of(step).is_none_or(|node| node == 1);
    sim.drive(checks, on_node_1, |world| {
        world.job_waiting(1, JobKind::Checkpoint).is_some()
    })?;
    sim.drive(checks, |_| true, |_| false)?;
    sim.apply(Step::CorruptDiskBytes(1, row_key(DAMAGED)), checks)?;
    for write in NEXT_WRITE..NEXT_WRITE + MOST_WRITES {
        sim.send(1, ACTOR, &request("add", write), checks)?;
        sim.drive(checks, |_| true, |_| false)?;
    }
    sim.apply(Step::Crash(1), checks)?;
    lease_runs_out(&mut sim, &[2, 3], checks)?;
    sim.send(2, ACTOR, b"read", checks)?;
    sim.drive(checks, |step| node_of(step) != Some(1), |_| false)?;
    Ok(sim)
}

/// The fault at random: it must land within a few seeds from this one, and a run it lands in is held to everything
/// every run is, so what such a run breaks fails this as it does any scenario.
fn at_random(seed: u64) -> (Vec<String>, Result<bool, String>) {
    let mut hashes = vec![];
    for s in seed..seed.saturating_add(SEEDS_AT_RANDOM) {
        let options = Options {
            faults: vec![FaultKind::DiskCorrupted, FaultKind::CrashRestart],
            ..Options::default()
        };
        let (sim, failure) = run_seed::<Sample>(s, options, &mut Load(Writes::new()));
        hashes.push(sim.trace_hash());
        if let Some(failure) = failure {
            let said = format!(
                "seed {s} at random, transition {}: {}",
                failure.transition, failure.message
            );
            return (hashes, Err(said));
        }
        if sim.landed().contains_key(&FaultKind::DiskCorrupted) {
            return (hashes, Ok(true));
        }
    }
    (hashes, Ok(false))
}

pub fn run(seed: u64) -> Ending {
    let (hashes, landed) = at_random(seed);
    let random_trace = folded(&hashes);
    match landed {
        Err(said) => return Ending::failed(random_trace, said),
        Ok(false) => return Ending::failed(random_trace, "no byte changed at random: nothing tested"),
        Ok(true) => {}
    }
    let mut checks = Watch::default();
    let sim = match scripted(seed, &mut checks) {
        Ok(sim) => sim,
        Err(failure) => {
            return Ending::failed(folded(&[random_trace, failure.trace]), failure.message);
        }
    };
    let last = match &checks.restored {
        _ if !sim.landed().contains_key(&FaultKind::DiskCorrupted) => {
            Err("no byte changed on the disk: nothing tested".to_owned())
        }
        None => Err("no node restored the actor: nothing tested".to_owned()),
        Some((node, epoch, held)) => match checks.answered.iter().find(|id| !held.contains(id)) {
            Some(id) => Err(format!(
                "{ACTOR} restored on node {node} at epoch {epoch} without write {id}, which was answered"
            )),
            None if checks.answered.contains(&DAMAGED) => Ok(()),
            None => Err(format!("write {DAMAGED} was never answered: nothing tested")),
        },
    };
    let mut end = ending(&sim, None, last);
    end.trace = folded(&[random_trace, end.trace]);
    end
}
