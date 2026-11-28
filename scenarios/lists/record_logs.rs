//! A record's actor keeps its log within its checkpoints, and a repeat of a key committed before the log was taken out
//! still returns its first receipt (S-COMMIT-03): a run that installs the jots (heavy.rs: the waits app with an indexed
//! text field `note` and a move `jot` that rewrites it on a settled wait) through the front with the seed's faults held
//! (`Run::start_set_up_before_the_faults`, decision 207), ends the faults (`Sim::quiet`), opens one wait under a key K0
//! and settles it, and rewrites its note `JOTS` times, each time with about `NOTE_BYTES` of text that differs from the
//! last.
//!
//! What it holds the run to:
//! - as the wait's log stands in the bucket, which is what its next take-up restores and what the runtime's cap on an
//!   actor's database counts, its rows hold at most `INDEX_CHECKPOINT_AFTER` + 2 times its largest row: a checkpoint,
//!   the commits after it until their bytes reach `INDEX_CHECKPOINT_AFTER` times the checkpoint's, and the last commit;
//!   at a release that writes no checkpoint (`WRITES_CHECKPOINTS`, so that a rollback lands on a reader), it holds
//!   every commit from 0 and no checkpoint instead: nothing is taken out;
//! - once every node has started again, the open asked again under K0 is answered with its first receipt, at the
//!   position the first answer named, marked replayed, never a new commit or a conflict: the checkpoint carries the
//!   dedup index of the 30-day window S-COMMIT-03 keeps through compaction (S-LOG-10);
//! - and a single read then finds the last note written.
//!
//! A record's actor that never takes out its log, with every move writing the whole record again, grows by the whole
//! record on every move until it reaches the runtime's cap on an actor's database, and every handler on it fails
//! "database or disk is full". On the node of 27 November (a production node) one World actor of about 130 KiB, moving 227 times an
//! hour, reached the 256 MiB cap in 18 hours with 4,023 commits (DST-FINDINGS 255, which found the same of an index).
//! S-LOG-10's route is proven, so this run claims S-COMMIT-03, whose repeat across the taken-out log it asks.
//!
//! check = "an_actor_s_log_stays_within_its_checkpoints"
//! covers = ["S-COMMIT-03"]
//! route = "dst"

use super::checkpoints::AFTER;
use super::heavy::{
    ASKS, BETWEEN_ASKS, NOTE_BYTES, installed_jots, jots, jotted, note_of, posted, stored_rows, text_of,
};
use super::starting::restarted;
use super::{WAIT_SET, failure_of, moved, read_one, value_after};
use crate::Ending;
use crate::suite::apps;
use crate::suite::front;
use crate::suite::storm::Run;
use temper_kernel::commit::WRITES_CHECKPOINTS;
use temper_kernel::read_models::CHECKPOINT_PREFIX;
use temper_sim::Failure;

/// How many times the wait's note is rewritten: enough that its log, kept whole, holds many times
/// `INDEX_CHECKPOINT_AFTER` + 2 of its rows.
const JOTS: usize = 40;

pub fn an_actor_s_log_stays_within_its_checkpoints(seed: u64) -> Ending {
    let started = jots()
        .map_err(|why| Ending::failed(String::new(), why))
        .and_then(|jots| Run::start_set_up_before_the_faults(seed, vec![("jots", jots)]));
    let mut run = match started {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let judged = kept_within(&mut run, seed);
    run.ended(judged.err())
}

fn kept_within(run: &mut Run, seed: u64) -> Result<(), Failure> {
    let jots = installed_jots(run)?;
    run.sim.quiet(&mut run.judge)?;
    run.drain()?;
    let id = format!("rj-{seed}");
    let first_key = format!("{id}-open");
    let body = apps::json_of(&[]).unwrap_or_default();
    let first = posted(run, &jots, (&id, "open"), (&body, &first_key))?
        .filter(front::done)
        .and_then(|answer| front::number(&answer, "position"));
    let Some(first) = first else {
        return Err(failure_of(
            run,
            format!(
                "nothing tested: the open of {id} under {first_key} was told no receipt, once the faults had ended"
            ),
        ));
    };
    moved(run, &jots, (&id, "settle"), &format!("{id}-settle"))?;
    let mut last = (first, String::new());
    for at in 0..JOTS {
        let note = note_of(at);
        let position = jotted(run, &jots, &id, (&note, &format!("{id}-jot-{at}")))?;
        last = (position, note);
    }
    let actor = jots.place.record(WAIT_SET, &id);
    let log = stored_rows(run, &actor)?;
    let end = log.iter().map(|(commit, _)| commit.position).max().unwrap_or_default();
    if end < last.0 {
        return Err(failure_of(
            run,
            format!(
                "nothing tested: {id}'s log in the bucket ends at {end}, short of its last jot's receipt at {}",
                last.0
            ),
        ));
    }
    let total: usize = log.iter().map(|(_, bytes)| *bytes).sum();
    let largest = log.iter().map(|(_, bytes)| *bytes).max().unwrap_or_default();
    let most = largest.saturating_mul(usize::try_from(AFTER.saturating_add(2)).unwrap_or(usize::MAX));
    if !WRITES_CHECKPOINTS {
        let whole = log.iter().map(|(commit, _)| commit.position).eq(0..=end);
        let rows = run
            .sim
            .world()
            .rebuilt_rows(&actor)
            .map_err(|why| failure_of(run, format!("{actor}'s files did not rebuild: {why}")))?
            .unwrap_or_default();
        let checkpoints = rows
            .iter()
            .filter(|(key, _)| key.starts_with(CHECKPOINT_PREFIX))
            .count();
        if !whole || checkpoints > 0 {
            return Err(failure_of(
                run,
                format!(
                    "after {JOTS} jots {id}'s log in the bucket keeps {} commits from {:?} to {end} and {checkpoints} \
                     checkpoints, at a release that writes none: every commit from 0 is to stay, and no checkpoint",
                    log.len(),
                    log.first().map(|(commit, _)| commit.position)
                ),
            ));
        }
    } else if total > most {
        return Err(failure_of(
            run,
            format!(
                "after {JOTS} jots of about {NOTE_BYTES} bytes {id}'s log in the bucket keeps {} commits of {total} \
                 bytes, past {most}: {} times its largest row of {largest}, a checkpoint, {AFTER} times it after, and \
                 the last commit (first {:?}, last at {end})",
                log.len(),
                AFTER.saturating_add(2),
                log.iter().map(|(commit, _)| commit.position).min()
            ),
        ));
    }
    restarted(run)?;
    repeated_first(run, (&jots, &id), (&first_key, &body), first)?;
    read_last(run, (&jots, &id), &last)
}

/// The open asked again under its first key once every node has started again: answered with its first receipt, at
/// `first`, marked replayed.
fn repeated_first(
    run: &mut Run,
    (jots, id): (&super::Waits, &str),
    (key, body): (&str, &str),
    first: u64,
) -> Result<(), Failure> {
    let Some(answer) = posted(run, jots, (id, "open"), (body, key))? else {
        return Err(failure_of(
            run,
            format!(
                "after every node started again the open of {id} asked again under {key} was told no end in {ASKS} asks"
            ),
        ));
    };
    let position = front::number(&answer, "position");
    let mark = front::said(&answer, "mark");
    if !front::done(&answer) || position != Some(first) || mark.as_deref() != Some("replayed") {
        return Err(failure_of(
            run,
            format!(
                "after every node started again the open of {id} asked again under {key} was answered {} at {position:?} \
                 marked {mark:?}, not its first receipt at {first} replayed: {}",
                answer.status,
                text_of(&answer)
            ),
        ));
    }
    Ok(())
}

/// A single read of the wait, asked until one is answered: it finds the last note written, at its jot's position or
/// later.
fn read_last(
    run: &mut Run,
    (jots, id): (&super::Waits, &str),
    (position, note): &(u64, String),
) -> Result<(), Failure> {
    for _ in 0..ASKS {
        let Some(seen) = read_one(run, jots, id)? else {
            run.steps(BETWEEN_ASKS)?;
            continue;
        };
        let read = value_after(&seen.fields, "note");
        if seen.position < *position || read.as_deref() != Some(format!("\"{note}\"").as_str()) {
            return Err(failure_of(
                run,
                format!(
                    "after every node started again a single read of {id} is at {} with a note of {} bytes, not the \
                     last jot's at {position} of {} bytes",
                    seen.position,
                    read.map_or(0, |text| text.len().saturating_sub(2)),
                    note.len()
                ),
            ));
        }
        return Ok(());
    }
    Err(failure_of(
        run,
        format!("after every node started again a single read of {id} was not answered in {ASKS} asks"),
    ))
}
