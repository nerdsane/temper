//! An index's checkpoint comes as often for its actors' places as for its copies (S-READ-04): a run that installs the
//! waits through the front with the seed's faults held (`Run::start_set_up_before_the_faults`, decision 207), ends the
//! faults (`Sim::quiet`), opens a few waits of its own and settles each, so no move is left to them, and then restarts
//! every node again and again, as a deploy does. After each start it lists the waits once, so a node takes up the app's
//! index and its passes over the app list the store, then reads every one of its waits once. A read takes its wait up
//! under a new epoch, whose first file is newer than the place the index holds for it, so the next pass writes that
//! place, with no copy, since no move changed the wait.
//!
//! What it holds the run to, as the index's log stands in the bucket, which is what its next take-up folds: the entries the commits
//! after its latest checkpoint write, all but the last commit's, are fewer than the entries a checkpoint would hold now,
//! a copy for each record and a place for each actor. A rule that counts only copies toward the next checkpoint never
//! writes one for places, so each take-up of the index folds every place written since, as many as the restarts made
//! (DST-FINDINGS 249).
//!
//! check = "an_index_checkpoints_its_places_too"
//! covers = ["S-READ-04"]
//! route = "dst"

use std::collections::BTreeSet;

use super::{failure_of, got, moved, read_one, waits_of};
use crate::Ending;
use crate::suite::front;
use crate::suite::storm::Run;
use temper_ir::limits::{INDEX_PASS_AFTER_START, INDEX_PASS_EVERY};
use temper_kernel::commit::CommitRecord;
use temper_kernel::commit::index::{INDEX_ACTOR, entries_of};
use temper_kernel::log::LOG_PREFIX;
use temper_sim::{Failure, Step};

/// A commit of the index's log as the check reads it: its position, the entries it writes, and the checkpoint it names.
type Read = (u64, Vec<(String, String)>, Option<u64>);

/// The record type the waits app keeps.
const WAIT_SET: &str = "Wait";
/// How many waits the scenario opens of its own: each start writes a place for each, so a few starts write more places
/// than the index holds entries.
const WAITS: usize = 8;
/// How many times every node starts again, each followed by a read of every wait and a pass.
const STARTS: usize = 5;
/// How long on the run's clock past a start a pass may take to list the store and ask what it found behind.
const A_PASS_MS: u64 = 60_000;
/// How many steps of the run go by between looks at its clock.
const BETWEEN_LOOKS: usize = 60;
/// How many looks in a row the run's clock may stand still before the scenario says the run stopped: a take-up of eight
/// waits and a node's turns over them take one look's steps with no time on seeds 1-3, and the clock goes on after.
const STILL_LOOKS: usize = 20;
/// How many tries a read or a list gets after a start before the scenario says no node answered it.
const TRIES: usize = 20;

pub fn an_index_checkpoints_its_places_too(seed: u64) -> Ending {
    let mut run = match Run::start_set_up_before_the_faults(seed, vec![]) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let judged = checkpointed(&mut run, seed);
    run.ended(judged.err())
}

fn checkpointed(run: &mut Run, seed: u64) -> Result<(), Failure> {
    let Some(waits) = waits_of(run) else {
        return Err(failure_of(
            run,
            "nothing tested: the setup installed no waits through the front to list".to_owned(),
        ));
    };
    run.sim.quiet(&mut run.judge)?;
    run.drain()?;
    let ids: Vec<String> = (0..WAITS).map(|at| format!("cw-{seed}-{at}")).collect();
    for id in &ids {
        moved(run, &waits, (id, "open"), &format!("{id}-open"))?;
        moved(run, &waits, (id, "settle"), &format!("{id}-settle"))?;
    }
    run.drain()?;
    for start in 0..STARTS {
        restarted(run)?;
        listed(run, &waits, start)?;
        for id in &ids {
            read(run, &waits, id, start)?;
        }
        past_its_passes(run, start)?;
    }
    let index = waits.place.actor(INDEX_ACTOR);
    let log = stored_log(run, &index)?;
    let Some((checkpoint, size, since)) = since_the_checkpoint(&log) else {
        return Err(failure_of(
            run,
            format!(
                "nothing tested: the index's log ({} commits) names no checkpoint",
                log.len()
            ),
        ));
    };
    if since >= size {
        return Err(failure_of(
            run,
            format!(
                "after {STARTS} starts the commits after the index's checkpoint at {checkpoint}, all but the last, \
                 write {since} entries, and a checkpoint now would hold {size}: the next take-up of the index folds \
                 more than a checkpoint would ({} commits in its log)",
                log.len()
            ),
        ));
    }
    Ok(())
}

/// The latest checkpoint the log's last commit names, the entries a checkpoint would hold as the log stands (every key
/// any commit from the checkpoint on writes), and how many entries the commits after it write, all but the last commit.
fn since_the_checkpoint(log: &[CommitRecord]) -> Option<(u64, usize, usize)> {
    let read: Vec<Read> = log
        .iter()
        .map(|commit| {
            let (entries, named) = entries_of(commit);
            (commit.position, entries, named)
        })
        .collect();
    let checkpoint = read.last()?.2?;
    let from: Vec<&Read> = read.iter().filter(|(position, _, _)| *position >= checkpoint).collect();
    let held: BTreeSet<&(String, String)> = from.iter().flat_map(|(_, entries, _)| entries.iter()).collect();
    let after: Vec<&&Read> = from.iter().filter(|(position, _, _)| *position > checkpoint).collect();
    let all_but_the_last = after.len().saturating_sub(1);
    let since = after
        .iter()
        .take(all_but_the_last)
        .map(|(_, entries, _)| entries.len())
        .sum();
    Some((checkpoint, held.len(), since))
}

/// The index's log as its files in the bucket hold it, each commit read as the kernel reads it: what a node that takes the
/// index up next restores and folds.
fn stored_log(run: &Run, index: &str) -> Result<Vec<CommitRecord>, Failure> {
    let rows = run
        .sim
        .world()
        .rebuilt_rows(index)
        .map_err(|why| failure_of(run, format!("the index's files did not rebuild: {why}")))?
        .unwrap_or_default();
    let mut log = Vec::new();
    for (key, row) in &rows {
        if !key.starts_with(LOG_PREFIX) {
            continue;
        }
        let commit = CommitRecord::from_row(row)
            .map_err(|why| failure_of(run, format!("a row of the index's log reads as {why:?}")))?;
        log.push(commit);
    }
    Ok(log)
}

/// Every node stopped and booted again, one after another, as a deploy restarts them, each stop sudden.
fn restarted(run: &mut Run) -> Result<(), Failure> {
    let nodes: Vec<u64> = run.sim.world().nodes().iter().map(temper_sim::NodeView::id).collect();
    for node in nodes {
        run.apply(Step::Crash(node))?;
        run.apply(Step::Boot(node))?;
    }
    run.drain()
}

/// One single read of this wait answered, which takes it up under a new epoch if no node holds it.
fn read(run: &mut Run, waits: &super::Waits, id: &str, start: usize) -> Result<(), Failure> {
    for _ in 0..TRIES {
        if read_one(run, waits, id)?.is_some() {
            return Ok(());
        }
        run.steps(BETWEEN_LOOKS)?;
    }
    Err(failure_of(
        run,
        format!("after start {start}, a read of {id} was not answered in {TRIES} tries"),
    ))
}

/// One list of the waits answered, so a node holds the app's index and its passes list the store.
fn listed(run: &mut Run, waits: &super::Waits, start: usize) -> Result<(), Failure> {
    let path = format!("/apps/{}/tdata/{WAIT_SET}?$top=1", waits.app);
    for _ in 0..TRIES {
        if got(run, waits, &path)?.is_some_and(|answer| front::done(&answer)) {
            return Ok(());
        }
        run.steps(BETWEEN_LOOKS)?;
    }
    Err(failure_of(
        run,
        format!("after start {start}, no list was answered in {TRIES} tries"),
    ))
}

/// The run's clock past this start's first pass and one whole period of them, with time for each to end.
fn past_its_passes(run: &mut Run, start: usize) -> Result<(), Failure> {
    let wait = INDEX_PASS_AFTER_START
        .value()
        .0
        .saturating_add(INDEX_PASS_EVERY.value().0)
        .saturating_add(A_PASS_MS);
    let until = run.sim.world().elapsed_ms().saturating_add(wait);
    let mut still = 0;
    while run.sim.world().elapsed_ms() < until {
        let before = run.sim.world().elapsed_ms();
        run.steps(BETWEEN_LOOKS)?;
        still = if run.sim.world().elapsed_ms() == before {
            still + 1
        } else {
            0
        };
        if still >= STILL_LOOKS {
            return Err(failure_of(
                run,
                format!("the run's clock stood still for {still} looks after start {start}"),
            ));
        }
    }
    run.drain()
}
