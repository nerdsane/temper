//! An index keeps no log before its latest checkpoint, so its database stays bounded by what it holds (S-READ-04): a run
//! that installs the waits through the front with the seed's faults held (`Run::start_set_up_before_the_faults`, decision
//! 207), ends the faults (`Sim::quiet`), opens a few waits of its own and settles each, and then starts every node again
//! and again, as a deploy does, each start followed by a list, a read of every wait and the index's passes, as
//! checkpoints.rs drives it: each start writes a place for every wait, so the index writes a checkpoint every
//! `2 * INDEX_CHECKPOINT_AFTER` starts or so.
//!
//! What it holds the run to, as the index's log stands in the bucket, which is what its next take-up restores: no commit
//! before its latest checkpoint is left, and the entries of all its commits are at most 1 + `INDEX_CHECKPOINT_AFTER`
//! times what that checkpoint holds and the last commit's, with a latest checkpoint past the index's first commit. A
//! take-up folds from the latest checkpoint, so a commit before it is read by nothing, and an index that keeps every one
//! grows by a whole checkpoint each time it writes one, until its database reaches the runtime's cap on an actor's
//! database and every feed to it fails (DST-FINDINGS 255: Axia's index on staging, at 256 MiB).
//!
//! check = "an_index_keeps_no_log_before_its_checkpoint"
//! covers = ["S-READ-09"]
//! route = "dst"

use std::collections::BTreeSet;

use super::checkpoints::{AFTER, CHECKPOINT_STARTS, Read, installed, started_again, stored_log, times_after};
use super::failure_of;
use crate::Ending;
use crate::suite::storm::Run;
use temper_kernel::commit::index::{INDEX_ACTOR, entries_of};
use temper_sim::Failure;

pub fn an_index_keeps_no_log_before_its_checkpoint(seed: u64) -> Ending {
    let mut run = match Run::start_set_up_before_the_faults(seed, vec![]) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let judged = trimmed(&mut run, seed);
    run.ended(judged.err())
}

fn trimmed(run: &mut Run, seed: u64) -> Result<(), Failure> {
    let waits = installed(run)?;
    run.sim.quiet(&mut run.judge)?;
    started_again(run, &waits, &format!("tw-{seed}"), CHECKPOINT_STARTS)?;
    let index = waits.place.actor(INDEX_ACTOR);
    let log = stored_log(run, &index)?;
    let read: Vec<Read> = log
        .iter()
        .map(|commit| {
            let (entries, named) = entries_of(commit);
            (commit.position, entries, named)
        })
        .collect();
    let Some((_, last_entries, Some(checkpoint))) = read.last() else {
        return Err(failure_of(
            run,
            format!(
                "nothing tested: the index's log ({} commits) names no checkpoint",
                log.len()
            ),
        ));
    };
    let checkpoint = *checkpoint;
    if checkpoint == 0 {
        return Err(failure_of(
            run,
            format!(
                "nothing tested: after {CHECKPOINT_STARTS} starts the index's latest checkpoint is its first commit \
                 ({} commits in its log), so no log before a checkpoint was left to take out",
                log.len()
            ),
        ));
    }
    let before: Vec<u64> = read
        .iter()
        .map(|(position, _, _)| *position)
        .filter(|position| *position < checkpoint)
        .collect();
    // What a checkpoint holds as the log stands: every key a commit from the checkpoint on writes.
    let held: BTreeSet<&(String, String)> = read
        .iter()
        .filter(|(position, _, _)| *position >= checkpoint)
        .flat_map(|(_, entries, _)| entries.iter())
        .collect();
    let entries: usize = read.iter().map(|(_, entries, _)| entries.len()).sum();
    let ceiling = times_after(held.len())
        .saturating_add(held.len())
        .saturating_add(last_entries.len());
    if !before.is_empty() || entries > ceiling {
        return Err(failure_of(
            run,
            format!(
                "after {CHECKPOINT_STARTS} starts the index's log in the bucket keeps {} commits before its latest \
                 checkpoint at {checkpoint} (first {:?}), and its {} commits write {entries} entries, against a ceiling \
                 of {ceiling}: 1 + {AFTER} times the {} a checkpoint holds and the last commit's {}",
                before.len(),
                before.first(),
                log.len(),
                held.len(),
                last_entries.len()
            ),
        ));
    }
    Ok(())
}
