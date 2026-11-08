//! covers = ["C-09"]
//! route = "dst"
//!
//! For a small commit and a large one, a node dies at every write the commit makes: after none of them,
//! after one, and so on until the commit finishes before the disk fails. Each time the disk must really
//! have failed that write, the commit's pairs must show all together or not at all on every transition
//! after, and the write answered before it must survive. A large commit must take many writes, or this
//! says nothing about one.
use crate::Ending;
use crate::sample::{Sample, ids};
use crate::workload::folded;
use temper_sim::{Event, Failure, NodeView, Options, Scenario, Sim, Step, World, node_of};

const ACTOR: &str = "a";
const FIRST_ANSWERED: u64 = 1;
const BULK_FIRST: u64 = 100;
/// Commits of these sizes: pairs of rows, and the fewest writes that size must take.
const SHAPES: [(u64, u64); 2] = [(1, 3), (40, 40)];
/// A sweep past this many writes has not ended.
const MOST_WRITES: u64 = 2_000;
/// Past the longest lease a seed can draw.
const PAST_ANY_LEASE_MS: u64 = 25_000;

struct Together {
    count: u64,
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
        if rows != pairs || (bulk != 0 && bulk != self.count) {
            return Err(format!(
                "on node {} a commit of {} pairs shows rows {rows:?} and pairs {pairs:?}",
                node.id(),
                self.count
            ));
        }
        Ok(())
    }
}

/// Whether the commit's disk failed after this many of its writes, with the run's trace.
fn sweep_one(seed: u64, count: u64, writes: u64, checks: &mut Together) -> Result<(Sim<Sample>, bool), Failure> {
    let options = Options {
        faults: vec![],
        ..Options::default()
    };
    let mut sim = Sim::<Sample>::start(seed, options, checks)?;
    sim.send(1, ACTOR, format!("add {FIRST_ANSWERED}").as_bytes(), checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    let on_node_1 = |step: &Step| node_of(step).is_none_or(|node| node == 1);
    sim.send(1, ACTOR, format!("bulk {BULK_FIRST} {count}").as_bytes(), checks)?;
    sim.drive(checks, on_node_1, |world| world.commit_waiting(1).is_some())?;
    let Some(work) = sim.world().commit_waiting(1) else {
        return Err(Failure {
            seed,
            transition: 0,
            message: "the bulk write never reached its commit".to_owned(),
            trace: sim.trace_hash(),
        });
    };
    let budget = u32::try_from(writes).unwrap_or(u32::MAX);
    sim.apply(Step::CrashInWork(1, work, budget, None), checks)?;
    let landed = sim.commit_crashes().last().copied();
    sim.apply(Step::Boot(1), checks)?;
    sim.pass(PAST_ANY_LEASE_MS, &[1, 2, 3], checks)?;
    checks.read_back = None;
    sim.send(1, ACTOR, b"read", checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    if landed.is_some_and(|landed| landed != writes) {
        return Err(Failure {
            seed,
            transition: 0,
            message: format!("the budget was {writes} writes and {landed:?} landed"),
            trace: sim.trace_hash(),
        });
    }
    Ok((sim, landed.is_some()))
}

pub fn run(seed: u64) -> Ending {
    let mut hashes = vec![];
    for (count, fewest_writes) in SHAPES {
        let mut writes = 0;
        loop {
            let mut checks = Together {
                count,
                first_answered: false,
                read_back: None,
            };
            let (sim, failed_a_write) = match sweep_one(seed, count, writes, &mut checks) {
                Ok(done) => done,
                Err(failure) => {
                    hashes.push(failure.trace);
                    return Ending::failed(
                        folded(&hashes),
                        format!("{count} pairs, a crash after {writes} writes: {}", failure.message),
                    );
                }
            };
            hashes.push(sim.trace_hash());
            let held = checks.read_back.as_deref().map(String::from_utf8_lossy);
            let kept = held.is_some_and(|seen| seen.split(' ').any(|id| id == FIRST_ANSWERED.to_string()));
            if !checks.first_answered || !kept {
                return Ending::failed(
                    folded(&hashes),
                    format!("{count} pairs, a crash after {writes} writes: the answered write is gone"),
                );
            }
            if !failed_a_write {
                break;
            }
            writes += 1;
            if writes > MOST_WRITES {
                return Ending::failed(folded(&hashes), format!("{count} pairs took over {MOST_WRITES} writes"));
            }
        }
        if writes < fewest_writes {
            return Ending::failed(
                folded(&hashes),
                format!(
                    "the disk failed {writes} writes of a commit of {count} pairs, under the {fewest_writes} it must"
                ),
            );
        }
    }
    Ending::passed(folded(&hashes))
}
