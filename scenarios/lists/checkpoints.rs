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
//! covers = ["S-READ-09"]
//! route = "dst"

use std::collections::BTreeSet;

use super::starting::{listed, past_its_passes, read, restarted};
use super::{Waits, failure_of, moved, waits_of};
use crate::Ending;
use crate::suite::storm::Run;
use temper_ir::limits::INDEX_CHECKPOINT_AFTER;
use temper_kernel::commit::CommitRecord;
use temper_kernel::commit::index::{INDEX_ACTOR, entries_of};
use temper_kernel::log::LOG_PREFIX;
use temper_sim::Failure;

/// A commit of the index's log as the check reads it: its position, the entries it writes, and the checkpoint it names.
pub(super) type Read = (u64, Vec<(String, String)>, Option<u64>);

/// How many waits the scenario opens of its own: each start writes a place for each, so a few starts write more places
/// than the index holds entries.
const WAITS: usize = 8;
/// How many times every node starts again, each followed by a read of every wait and a pass.
pub(super) const STARTS: usize = 5;
/// [`STARTS`] for `started_again`.
pub(super) const STARTS_AGAIN: u64 = 5;
/// What an index's commits since its checkpoint write, as times what it holds, before the next is due.
pub(super) const AFTER: u64 = INDEX_CHECKPOINT_AFTER.value().0;
/// How many starts the checkpoint scenarios make: an index holds a copy and a place for each wait, and a start writes a
/// place for each, so a checkpoint comes about every `2 * AFTER` starts, and these see one after the first, with room
/// for the setup's own records.
pub(super) const CHECKPOINT_STARTS: u64 = AFTER.saturating_mul(2).saturating_add(4);

/// `AFTER` times this many entries.
pub(super) fn times_after(entries: usize) -> usize {
    entries.saturating_mul(usize::try_from(AFTER).unwrap_or(usize::MAX))
}

pub fn an_index_checkpoints_its_places_too(seed: u64) -> Ending {
    let mut run = match Run::start_set_up_before_the_faults(seed, vec![]) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let judged = checkpointed(&mut run, seed);
    run.ended(judged.err())
}

fn checkpointed(run: &mut Run, seed: u64) -> Result<(), Failure> {
    let waits = installed(run)?;
    run.sim.quiet(&mut run.judge)?;
    started_again(run, &waits, &format!("cw-{seed}"), CHECKPOINT_STARTS)?;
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
    let most = times_after(size);
    if since >= most {
        return Err(failure_of(
            run,
            format!(
                "after {CHECKPOINT_STARTS} starts the commits after the index's checkpoint at {checkpoint}, all but the \
                 last, write {since} entries, and a checkpoint now would hold {size}: the next take-up of the index \
                 folds more than the {most} the next checkpoint is due at, {AFTER} times what it holds ({} commits in \
                 its log)",
                log.len()
            ),
        ));
    }
    Ok(())
}

/// The waits app the setup installed through the front, or the failure that nothing is tested without it.
pub(super) fn installed(run: &Run) -> Result<Waits, Failure> {
    waits_of(run).ok_or_else(|| {
        failure_of(
            run,
            "nothing tested: the setup installed no waits through the front to list".to_owned(),
        )
    })
}

/// Once the faults have ended, opens and settles [`WAITS`] waits of its own, named from `tag`, and starts every node
/// again `starts` times, each followed by a list, a read of every wait and the index's passes: each start writes a
/// place for every wait, so the index's checkpoints come as its places pile up.
pub(super) fn started_again(run: &mut Run, waits: &Waits, tag: &str, starts: u64) -> Result<(), Failure> {
    run.drain()?;
    let ids: Vec<String> = (0..WAITS).map(|at| format!("{tag}-{at}")).collect();
    for id in &ids {
        moved(run, waits, (id, "open"), &format!("{id}-open"))?;
        moved(run, waits, (id, "settle"), &format!("{id}-settle"))?;
    }
    run.drain()?;
    for start in 0..usize::try_from(starts).unwrap_or(usize::MAX) {
        restarted(run)?;
        listed(run, waits, 1, start)?;
        for id in &ids {
            read(run, waits, id, start)?;
        }
        past_its_passes(run, start)?;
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
pub(super) fn stored_log(run: &Run, index: &str) -> Result<Vec<CommitRecord>, Failure> {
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
