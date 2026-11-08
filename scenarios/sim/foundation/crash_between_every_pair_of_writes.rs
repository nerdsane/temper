//! covers = ["C-09"]
//! route = "dst"
//!
//! For each kind of disk work, a node dies at every change that work makes to its disk: after none of
//! them, after one, and so on until the work finishes before the disk fails. It dies once as a process and
//! once as a machine losing power. Each time the disk must really have failed that change, a commit's
//! pairs must show all together or not at all on every transition after, and the write answered before it
//! must survive. A large commit must take many changes, or this says nothing about one. A capture and a
//! rollback change nothing on the disk as things stand, and they are swept all the same, so that if that
//! changes the sweep goes on through what they do.
use crate::Ending;
use crate::sample::{Sample, ids, ids_in_reply};
use crate::workload::folded;
use temper_sim::{Event, Failure, JobKind, NodeView, Options, Scenario, Sim, Step, World, node_of};

const ACTOR: &str = "a";
const ANSWERED: u64 = 1;
const BULK_FIRST: u64 = 100;
/// A sweep past this many changes has not ended.
const MOST_WRITES: u64 = 2_000;
/// Past the longest lease a seed can draw.
const PAST_ANY_LEASE_MS: u64 = 25_000;
/// What a power loss keeps of what was not synced.
const KEPT_SECTORS: u64 = 7;
/// A log this short fills with one large commit, and the actor's handlers wait for a compaction.
const SHORT_LOG_FRAMES: u64 = 16;

/// One kind of work to crash in, with what leads up to it.
struct Shape {
    name: &'static str,
    kind: JobKind,
    /// The fewest changes this work must make.
    fewest_writes: u64,
    /// How many pairs of rows must show together, if a bulk write is what it crashes in.
    pairs: u64,
    /// How many parts of the work run before the part it crashes in.
    parts_before: u32,
    /// How long the actor's log may grow, if a run needs it short.
    log_limit_frames: Option<u64>,
    lead_up: fn(&mut Sim<Sample>, &mut Together) -> Result<(), Failure>,
}

const SHAPES: [Shape; 9] = [
    Shape {
        name: "an empty actor's install",
        kind: JobKind::Install,
        fewest_writes: 2,
        pairs: 0,
        parts_before: 0,
        log_limit_frames: None,
        lead_up: |sim, checks| sim.send(1, ACTOR, format!("add {ANSWERED}").as_bytes(), checks),
    },
    Shape {
        name: "the install of an actor with a history",
        kind: JobKind::Install,
        fewest_writes: 2,
        pairs: 0,
        parts_before: 0,
        log_limit_frames: None,
        lead_up: |sim, checks| {
            sim.send(2, ACTOR, format!("add {ANSWERED}").as_bytes(), checks)?;
            sim.drive(checks, |_| true, |_| false)?;
            sim.apply(Step::Crash(2), checks)?;
            sim.pass(PAST_ANY_LEASE_MS, &[1, 3], checks)?;
            sim.send(1, ACTOR, b"read", checks)
        },
    },
    Shape {
        name: "a small commit",
        kind: JobKind::Commit,
        fewest_writes: 3,
        pairs: 1,
        parts_before: 0,
        log_limit_frames: None,
        lead_up: |sim, checks| answered_then(sim, checks, format!("bulk {BULK_FIRST} 1").as_bytes()),
    },
    Shape {
        name: "a large commit",
        kind: JobKind::Commit,
        fewest_writes: 40,
        pairs: 40,
        parts_before: 0,
        log_limit_frames: None,
        lead_up: |sim, checks| answered_then(sim, checks, format!("bulk {BULK_FIRST} 40").as_bytes()),
    },
    Shape {
        name: "a checkpoint",
        kind: JobKind::Checkpoint,
        fewest_writes: 3,
        pairs: 40,
        parts_before: 0,
        log_limit_frames: None,
        lead_up: |sim, checks| answered_then(sim, checks, format!("bulk {BULK_FIRST} 40").as_bytes()),
    },
    Shape {
        name: "the first part of a capture",
        kind: JobKind::Capture,
        fewest_writes: 0,
        pairs: 1,
        parts_before: 0,
        log_limit_frames: None,
        lead_up: |sim, checks| answered_then(sim, checks, format!("bulk {BULK_FIRST} 1").as_bytes()),
    },
    Shape {
        name: "the last part of a capture",
        kind: JobKind::Capture,
        fewest_writes: 0,
        pairs: 1,
        parts_before: 2,
        log_limit_frames: None,
        lead_up: |sim, checks| answered_then(sim, checks, format!("bulk {BULK_FIRST} 1").as_bytes()),
    },
    Shape {
        name: "a rollback",
        kind: JobKind::Rollback,
        fewest_writes: 0,
        pairs: 0,
        parts_before: 0,
        log_limit_frames: None,
        lead_up: |sim, checks| answered_then(sim, checks, format!("fail {BULK_FIRST}").as_bytes()),
    },
    Shape {
        name: "a compaction",
        kind: JobKind::Compact,
        fewest_writes: 1,
        pairs: 40,
        parts_before: 0,
        log_limit_frames: Some(SHORT_LOG_FRAMES),
        lead_up: |sim, checks| answered_then(sim, checks, format!("bulk {BULK_FIRST} 40").as_bytes()),
    },
];

fn answered_then(sim: &mut Sim<Sample>, checks: &mut Together, next: &[u8]) -> Result<(), Failure> {
    sim.send(1, ACTOR, format!("add {ANSWERED}").as_bytes(), checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    sim.send(1, ACTOR, next, checks)
}

struct Together {
    pairs: u64,
    first_answered: bool,
    read_back: Option<Vec<u8>>,
}
impl Scenario for Together {
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        if let Event::Answered { body, reply, .. } = event {
            self.first_answered |= body.starts_with(b"add");
            if body.starts_with(b"read") {
                self.read_back = Some(reply.clone());
            }
        }
        Ok(())
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        let (Some(rows), Some(pairs)) = (node.rows(ACTOR, b"row/")?, node.rows(ACTOR, b"pair/")?) else {
            return Ok(());
        };
        let (rows, pairs) = (ids(&rows), ids(&pairs));
        let bulk = u64::try_from(rows.iter().filter(|id| **id >= BULK_FIRST).count()).unwrap_or(u64::MAX);
        if rows != pairs || (bulk != 0 && bulk != self.pairs) {
            return Err(format!(
                "on node {} a commit of {} pairs shows rows {rows:?} and pairs {pairs:?}",
                node.id(),
                self.pairs
            ));
        }
        Ok(())
    }
}

/// Node 1 dies in this work after this many changes, and comes back. Returns whether the disk failed.
fn sweep_one(
    seed: u64,
    shape: &Shape,
    writes: u64,
    power_loss: Option<u64>,
    checks: &mut Together,
) -> Result<(Sim<Sample>, bool), Failure> {
    let defaults = Options::default();
    let options = Options {
        faults: vec![],
        log_limit_frames: shape.log_limit_frames.unwrap_or(defaults.log_limit_frames),
        ..defaults
    };
    let mut sim = Sim::<Sample>::start(seed, options, checks)?;
    (shape.lead_up)(&mut sim, checks)?;
    let on_node_1 = |step: &Step| node_of(step).is_none_or(|node| node == 1);
    sim.drive(checks, on_node_1, |world| world.job_waiting(1, shape.kind).is_some())?;
    let Some(work) = sim.world().job_waiting(1, shape.kind) else {
        return Err(Failure {
            seed,
            transition: 0,
            message: format!("{} never came", shape.name),
            trace: sim.trace_hash(),
        });
    };
    for _ in 0..shape.parts_before {
        sim.apply(Step::Work(1, work), checks)?;
    }
    let budget = u32::try_from(writes).unwrap_or(u32::MAX);
    sim.apply(Step::CrashInWork(1, work, budget, power_loss), checks)?;
    let crash = sim.work_crashes().last().copied();
    sim.apply(Step::Boot(1), checks)?;
    if !sim.world().nodes().iter().any(|n| n.id() == 2) {
        sim.apply(Step::Boot(2), checks)?;
    }
    sim.pass(PAST_ANY_LEASE_MS, &[1, 2, 3], checks)?;
    checks.read_back = None;
    sim.send(1, ACTOR, b"read", checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    if crash.is_some_and(|crash| crash != (shape.kind, writes)) {
        return Err(Failure {
            seed,
            transition: 0,
            message: format!(
                "the budget was {writes} changes in {:?} and {crash:?} landed",
                shape.kind
            ),
            trace: sim.trace_hash(),
        });
    }
    Ok((sim, crash.is_some()))
}

/// Every change this work makes, with a process dying or a machine losing power. Returns how many.
fn sweep(seed: u64, shape: &Shape, power_loss: Option<u64>, hashes: &mut Vec<String>) -> Result<u64, String> {
    for writes in 0..=MOST_WRITES {
        let mut checks = Together {
            pairs: shape.pairs,
            first_answered: false,
            read_back: None,
        };
        let at = format!("{}, a crash after {writes} changes", shape.name);
        let (sim, failed_a_write) = match sweep_one(seed, shape, writes, power_loss, &mut checks) {
            Ok(done) => done,
            Err(failure) => {
                hashes.push(failure.trace);
                return Err(format!("{at}: {}", failure.message));
            }
        };
        hashes.push(sim.trace_hash());
        let held = checks.read_back.as_deref().map(ids_in_reply).unwrap_or_default();
        if checks.first_answered && !held.contains(&ANSWERED) {
            return Err(format!("{at}: the answered write is gone, and {held:?} is left"));
        }
        if !failed_a_write {
            return Ok(writes);
        }
    }
    Err(format!("{} took over {MOST_WRITES} changes", shape.name))
}

pub fn run(seed: u64) -> Ending {
    let mut hashes = vec![];
    for shape in &SHAPES {
        for power_loss in [None, Some(KEPT_SECTORS)] {
            match sweep(seed, shape, power_loss, &mut hashes) {
                Err(message) => return Ending::failed(folded(&hashes), message),
                Ok(writes) if writes < shape.fewest_writes => {
                    return Ending::failed(
                        folded(&hashes),
                        format!(
                            "the disk failed {writes} changes of {}, under the {} it must",
                            shape.name, shape.fewest_writes
                        ),
                    );
                }
                Ok(_) => {}
            }
        }
    }
    Ending::passed(folded(&hashes))
}
