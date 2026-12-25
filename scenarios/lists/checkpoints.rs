//! An index's checkpoint comes as often for its actors' places as for its copies (S-READ-04): a run that installs the
//! jots (heavy.rs's waits with a note) through the front with the seed's faults held
//! (`Run::start_set_up_before_the_faults`, decision 207), ends the faults (`Sim::quiet`), opens and settles one heavy
//! wait and jots `HEAVY_NOTE_BYTES` of text into its note, opens a few waits of its own and settles each, so no move is
//! left to them, and then restarts every node again and again, as a deploy does. After each start it lists the waits once, so a node takes up the app's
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
//! Why the heavy wait: a checkpoint is due by bytes as well, once the commits since write `AFTER` times the checkpoint's
//! row (DST-FINDINGS 255), and the places a start writes are small commits whose rows, beside a checkpoint of small
//! waits, reach that before their entries reach `AFTER` times what it holds, so a byte checkpoint would hide a rule that
//! counts no places. The heavy wait is read by no start, so it writes no place after its first, and its copy, in every
//! checkpoint from the one that first holds it, makes the checkpoint's row many times what every start's places come
//! to: only the entries rule can bring the checkpoint the starts' places are owed. Changed for t-v2-actor-db-cap: the
//! byte rule made a place-blind rule pass here (plant S-READ-09/a-place-counts-for-no-checkpoint missed at a0a4f16c18).
//!
//! check = "an_index_checkpoints_its_places_too"
//! covers = ["S-READ-09"]
//! route = "dst"

use std::collections::BTreeSet;

use super::heavy::{installed_jots, jots, jotted};
use super::starting::{listed, past_its_passes, read, restarted};
use super::{WAIT_SET, Waits, failure_of, moved, waits_of};
use crate::Ending;
use crate::suite::storm::Run;
use temper_ir::limits::INDEX_CHECKPOINT_AFTER;
use temper_kernel::commit::CommitRecord;
use temper_kernel::commit::index::{INDEX_ACTOR, entries_of};
use temper_kernel::log::LOG_PREFIX;
use temper_sim::Failure;

/// A commit of the index's log as the check reads it: its position, the entries it writes, and the checkpoint it names.
pub(super) type Read = (u64, Vec<(String, String)>, Option<u64>);

/// The entries a checkpoint holds, each a set and an id, named for clippy's type_complexity. Changed for
/// t-v2-actor-db-cap: new, for `since_the_checkpoint`'s answer.
type Entries = BTreeSet<(String, String)>;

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
/// How many starts `an_index_checkpoints_its_places_too` makes so the entries rule fires even with `HEAVY_WAITS`
/// unread heavy waits keeping the checkpoint row large under `INDEX_INLINE_VALUE_BYTES` TOAST.
const PLACE_CHECKPOINT_STARTS: u64 = AFTER.saturating_mul(3).saturating_add(4);
/// How many unread heavy waits keep the checkpoint row large without crossing `INDEX_INLINE_VALUE_BYTES` (4 KiB):
/// three `3_800`-byte inline notes make the checkpoint row ~14 KiB (~140 KiB at 10x), well above the ~40 KiB of
/// place commits written across `PLACE_CHECKPOINT_STARTS` starts, so only the entries rule can trigger the checkpoint.
const HEAVY_WAITS: usize = 3;
/// About how many bytes of text each heavy wait's note holds: just under `INDEX_INLINE_VALUE_BYTES` (4 KiB) so it
/// stays inline in the index checkpoint.
const HEAVY_NOTE_BYTES: usize = 3_800;

/// `AFTER` times this many entries.
pub(super) fn times_after(entries: usize) -> usize {
    entries.saturating_mul(usize::try_from(AFTER).unwrap_or(usize::MAX))
}

pub fn an_index_checkpoints_its_places_too(seed: u64) -> Ending {
    // Changed for t-v2-actor-db-cap: the jots installed beside the waits, for the heavy wait's note.
    let started = jots()
        .map_err(|why| Ending::failed(String::new(), why))
        .and_then(|jots| Run::start_set_up_before_the_faults(seed, vec![("jots", jots)]));
    let mut run = match started {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let judged = checkpointed(&mut run, seed);
    run.ended(judged.err())
}

fn checkpointed(run: &mut Run, seed: u64) -> Result<(), Failure> {
    // Changed for t-v2-actor-db-cap: the jots' index, with one heavy wait jotted before the starts.
    let waits = installed_jots(run)?;
    run.sim.quiet(&mut run.judge)?;
    run.drain()?;
    let note = "heavy ".repeat(HEAVY_NOTE_BYTES.checked_div(6).unwrap_or(1));
    let mut heavies = Vec::with_capacity(HEAVY_WAITS);
    for at in 0..HEAVY_WAITS {
        let heavy = format!("ch-{seed}-{at}");
        moved(run, &waits, (&heavy, "open"), &format!("{heavy}-open"))?;
        moved(run, &waits, (&heavy, "settle"), &format!("{heavy}-settle"))?;
        jotted(run, &waits, &heavy, (&note, &format!("{heavy}-jot")))?;
        heavies.push(heavy);
    }
    started_again(run, &waits, &format!("cw-{seed}"), PLACE_CHECKPOINT_STARTS)?;
    let index = waits.place.actor(INDEX_ACTOR);
    let log = stored_log(run, &index)?;
    let Some((checkpoint, size, since, held)) = since_the_checkpoint(&log) else {
        return Err(failure_of(
            run,
            format!(
                "nothing tested: the index's log ({} commits) names no checkpoint",
                log.len()
            ),
        ));
    };
    // Changed for t-v2-actor-db-cap: the premise held, or nothing is tested.
    for heavy in &heavies {
        let copy = (WAIT_SET.to_owned(), heavy.clone());
        if !held.contains(&copy) {
            return Err(failure_of(
                run,
                format!(
                    "nothing tested: the index's checkpoint at {checkpoint} holds no copy of the heavy wait {heavy}, so its \
                     row may be small enough for its places' bytes to bring the next ({} commits in its log)",
                    log.len()
                ),
            ));
        }
    }
    let most = times_after(size);
    if since >= most {
        return Err(failure_of(
            run,
            format!(
                "after {PLACE_CHECKPOINT_STARTS} starts the commits after the index's checkpoint at {checkpoint}, all but the \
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
/// any commit from the checkpoint on writes), how many entries the commits after it write, all but the last commit, and
/// the entries the checkpoint itself holds. Changed for t-v2-actor-db-cap: it says the checkpoint's own entries too.
fn since_the_checkpoint(log: &[CommitRecord]) -> Option<(u64, usize, usize, Entries)> {
    let read: Vec<Read> = log
        .iter()
        .map(|commit| {
            let (entries, named) = entries_of(commit);
            (commit.position, entries, named)
        })
        .collect();
    let checkpoint = read.last()?.2?;
    let own: Entries = read
        .iter()
        .filter(|(position, _, _)| *position == checkpoint)
        .flat_map(|(_, entries, _)| entries.iter().cloned())
        .collect();
    let from: Vec<&Read> = read.iter().filter(|(position, _, _)| *position >= checkpoint).collect();
    let held: BTreeSet<&(String, String)> = from.iter().flat_map(|(_, entries, _)| entries.iter()).collect();
    let after: Vec<&&Read> = from.iter().filter(|(position, _, _)| *position > checkpoint).collect();
    let all_but_the_last = after.len().saturating_sub(1);
    let since = after
        .iter()
        .take(all_but_the_last)
        .map(|(_, entries, _)| entries.len())
        .sum();
    Some((checkpoint, held.len(), since, own))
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
