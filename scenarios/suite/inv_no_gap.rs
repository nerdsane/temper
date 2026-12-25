//! A log has no gap: on every node that serves an actor's log, its commits are at positions 0, 1, 2 and on, one after
//! another, read once each commit or restore there changes it, as it comes (decision 208), and at the run's end. The
//! simulator's assertion library holds the other half at each commit and restore, each row under its own position's key
//! (`a_commit_is_all_or_nothing`), and no property of it holds this one. It names no SPEC promise until a plant shows
//! it can fail (run/unit-notes/new-dst-design.md).
//!
//! While the run goes on it judges, after each transition, the node's log of each actor that a commit or a restore of
//! that transition changed, read from that node as it serves it (`Seen::shown`, `Unread::look_at`). A log a look can't
//! read, whatever failed, and every log of a node whose disk a fault changed where it lay (which shows nothing of what
//! a commit left, as the assertion library holds), is deferred, never skipped (scenarios/suite/unread.rs): read again
//! at every later look and judged whole at the first that reads it. At the run's end, after the quiet phase, it judges
//! every log a node serves, and one still unread breaks this, a log that left its node before a read of it there
//! succeeded among them. That end look reads each log as its node would read it on its next claim of the actor, never
//! the node's file as it lies (`Observed::reopened_log_rows`): production's reuse opens a copy of the
//! node's files, and where that reads as damage, production's install restores the actor from the bucket, as the next
//! claim does. So a page that rotted where it lay on a quiet actor is judged as the bucket holds it, as the node would
//! serve it; a reuse that fails any other way, or a bucket whose copy does not restore whole, still breaks this (hub for
//! Rita, 28 November; t-v2-corrupt-is-damage). A log changed with no commit or restore heard, by a restore before its report or by a fault on
//! its node's disk, is read at every look while that lasts (`Seen::changed`).
//!
//! An app's index is a view the kernel runs, and its log starts at its latest checkpoint: each of its commits takes out
//! the log before that checkpoint (DST-FINDINGS 255), as S-LOG-10 lets a view's log do. So an index's log may start
//! past 0, only at a commit that is a checkpoint, the one its last commit names, and runs on from there one after
//! another.
//!
//! Every other actor that keeps a checkpoint (a record actor, S-LOG-10) keeps it as a row beside its log, under
//! `checkpoint/` and the position of the commit that stored it, and that commit took out every commit and checkpoint
//! before it. So its log may start past 0 too, only at a position P where its store holds `checkpoint/P` and no other
//! checkpoint row, read from its node in the same look as its log (`Sees::checkpoints`); a checkpoint read that fails is
//! deferred as a failed log read is. Any other start past 0 is judged from 0, so its gap is named. (t-v2-actor-db-cap:
//! record actors keep the index's checkpoint and trim rule.)
//!
//! A checkpoint takes out the commits before it only once a file its holder stored holds them all; until then they
//! stay, under the checkpoint's wait, a `trim-wait/P` row beside `checkpoint/P` (S-LOG-10, release A). The checkpoint
//! before P goes at once, so the rows themselves no longer say where such a log may start. So a record actor's log may
//! also start at F below its one checkpoint P when its store holds `trim-wait/P` (`view_starts_at`, which every judge
//! that asks where a log starts shares), and this judge holds F to a position where it read a checkpoint of that actor
//! before, on any node: the start of a log a later wait keeps is always an earlier checkpoint's. A log that starts at F
//! with no wait at P, or at an F this judge never read as a checkpoint (a trim that took out a row too many among
//! them), is judged from 0, so its gap is named. To know every checkpoint, it reads a record actor's checkpoint rows at
//! each look that reads its log, past 0 or not; one that fails to read for a log at 0 leaves nothing learned, and the
//! log is judged from 0 as before. It runs before every judge that walks a log or asks where one starts
//! (`invariant::every`), so none of them reads a start it refuses.
//!
//! It says how much it judged, for the seed's report (`judged`): the commits it held to their place, each once by its
//! node, actor and position, however many looks showed it.
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use super::invariant::{
    Broken, CHECKPOINT_ROWS, Invariant, LogUnread, Observed, Seen, Sees, Snapshot, SpecId, checkpoint_key,
    checkpoint_position, checkpoints_and_waits, trim_wait_key,
};
use super::unread::{Read, Unread};
use temper_kernel::commit::CommitRecord;
use temper_kernel::commit::index::{entries_of, is_index_actor};
use temper_kernel::scope::mint_running;

#[derive(Debug, Default)]
pub struct NoGap {
    unread: Unread,
    /// How many commits from its start each node's log of each actor has had held to their place: their positions,
    /// from 0, are each judged once.
    judged: RefCell<BTreeMap<(u64, String), usize>>,
    /// The positions of each record actor's checkpoints this judge has read, on any node: where a log that a later
    /// checkpoint's wait keeps may start.
    checkpoints_read: RefCell<BTreeMap<String, BTreeSet<u64>>>,
}

impl Invariant for NoGap {
    fn name(&self) -> &'static str {
        "a_log_has_no_gap"
    }
    fn covers(&self) -> &'static [SpecId] {
        &[]
    }
    fn saw(&self, new: &Seen<'_>, now: &Observed<'_>) -> Result<(), Broken> {
        self.look(new, now)
    }
    fn check(&self, _seen: &Observed<'_>) -> Result<(), Broken> {
        Ok(())
    }
    fn at_the_end(&self, seen: &Snapshot) -> Result<(), Broken> {
        let read = self
            .unread
            .look_reading(seen, &|node, actor| seen.reopened_log_rows(node, actor))
            .map_err(|what| self.broken(what))?;
        self.judge(seen, &read)?;
        self.unread.none_left().map_err(|what| self.broken(what))
    }
    fn judged(&self) -> Vec<(&'static str, u64)> {
        let Ok(judged) = self.judged.try_borrow() else {
            return vec![];
        };
        let all = judged.values().fold(0_u64, |all, count| {
            all.saturating_add(u64::try_from(*count).unwrap_or(u64::MAX))
        });
        vec![("commits held to their place in their log", all)]
    }
}

impl NoGap {
    fn broken(&self, what: String) -> Broken {
        Broken {
            invariant: self.name(),
            what,
        }
    }

    /// One look while the run goes on: each log a commit or a restore of this transition changed, and each kept from an
    /// earlier look, read from their nodes now. Each judged. The run's end looks as `at_the_end` says.
    fn look(&self, new: &Seen<'_>, seen: &dyn Sees) -> Result<(), Broken> {
        let read = self
            .unread
            .look_at(new, seen, |_| None)
            .map_err(|what| self.broken(what))?;
        self.judge(seen, &read)
    }

    /// Each log read now has its commits at 0, 1, 2 and on; a row that does not decode is broken. Every row read is
    /// decoded, through what the run's looks decoded before (`Sees::commits_of`), and judged in order: each row before
    /// the first that does not decode at its place, then that one.
    fn judge(&self, seen: &dyn Sees, read: &[Read]) -> Result<(), Broken> {
        for (node, actor, rows) in read {
            let (commits, failed) = seen.commits_of(*node, actor, rows);
            let Some(checkpoints) = self.checkpoints_beside(seen, (*node, actor), commits.as_slice())? else {
                continue;
            };
            let first = view_starts_at(actor, commits.as_slice(), &checkpoints)
                .map_err(|what| self.broken(format!("{actor} on node {node}: {what}")))?;
            let by_a_wait = first != 0
                && !is_index_actor(mint_running(actor).ok().as_ref())
                && !checkpoints.contains(&checkpoint_key(first));
            let read_before = self.checkpoints_read.try_borrow().is_ok_and(|read| {
                read.get(actor.as_str())
                    .is_some_and(|positions| positions.contains(&first))
            });
            let first = if by_a_wait && !read_before { 0 } else { first };
            for (at, commit) in commits.iter().enumerate() {
                let at = u64::try_from(at).unwrap_or(u64::MAX).saturating_add(first);
                if commit.position != at {
                    return Err(self.broken(format!(
                        "{actor} on node {node}: the commit after {} others from {first} is at position {}",
                        at.saturating_sub(first),
                        commit.position
                    )));
                }
            }
            if let Some((at, why)) = failed {
                return Err(self.broken(format!("{actor} on node {node}: row {at} does not decode: {why:?}")));
            }
            if let Ok(mut judged) = self.judged.try_borrow_mut() {
                let held = judged.entry((*node, actor.clone())).or_default();
                *held = (*held).max(commits.len());
            }
        }
        Ok(())
    }

    /// The keys of the checkpoint rows and their waits this node holds beside a log whose first commit is past 0, of an
    /// actor that is no app's index (`checkpoints_and_waits`), and none for any other log. Each checkpoint read is
    /// remembered, past 0 or not, for where a log a later wait keeps may start. `None` when that read failed for a log
    /// past 0: the log is kept, as one whose own read failed is (`Unread::keep`), and judged at the first later look
    /// that reads both; for a log at 0 a failed read leaves nothing learned. A lock a handler's panic poisoned breaks
    /// this at once. Added for t-v2-actor-db-cap.
    fn checkpoints_beside(
        &self,
        seen: &dyn Sees,
        (node, actor): (u64, &str),
        commits: &[CommitRecord],
    ) -> Result<Option<Vec<Vec<u8>>>, Broken> {
        let past_0 = commits.first().is_some_and(|first| first.position != 0);
        if commits.is_empty() || is_index_actor(mint_running(actor).ok().as_ref()) {
            return Ok(Some(vec![]));
        }
        match checkpoints_and_waits(seen, (node, actor)) {
            Ok(keys) => {
                let keys = keys.unwrap_or_default();
                if let Ok(mut read) = self.checkpoints_read.try_borrow_mut() {
                    let positions = read.entry(actor.to_owned()).or_default();
                    positions.extend(keys.iter().filter_map(|key| checkpoint_position(key)));
                }
                Ok(Some(if past_0 { keys } else { vec![] }))
            }
            Err(LogUnread::Poisoned(why)) => Err(self.broken(why)),
            Err(LogUnread::Failed(_)) if !past_0 => Ok(Some(vec![])),
            Err(LogUnread::Failed(why)) => {
                self.unread.keep((node, actor), why).map_err(|what| self.broken(what))?;
                Ok(None)
            }
        }
    }
}

/// Where this log starts: 0, or, for an app's index, at its latest checkpoint, the one its last commit names, which its
/// first commit must be; or, for any other actor, at its first commit's position F when `checkpoints`, the keys of the
/// checkpoint rows and their waits its store holds beside the log (`checkpoints_and_waits`), hold `checkpoint/F` and no
/// other checkpoint row (S-LOG-10, t-v2-actor-db-cap), or `checkpoint/P` alone for a P past F with `trim-wait/P`, the
/// wait that keeps the commits from F for a file to hold them (release A's trim). Any other log that starts past 0 is
/// judged from 0, so its gap is named. a_log_has_no_gap holds the F below a wait to a checkpoint it read.
pub(super) fn view_starts_at(actor: &str, commits: &[CommitRecord], checkpoints: &[Vec<u8>]) -> Result<u64, String> {
    let Some(first) = commits.first().filter(|first| first.position != 0) else {
        return Ok(0);
    };
    if !is_index_actor(mint_running(actor).ok().as_ref()) {
        let rows: Vec<&Vec<u8>> = checkpoints
            .iter()
            .filter(|key| key.starts_with(CHECKPOINT_ROWS))
            .collect();
        let starts_here = match rows.as_slice() {
            [only] if **only == checkpoint_key(first.position) => true,
            [only] => checkpoint_position(only)
                .is_some_and(|at| at > first.position && checkpoints.contains(&trim_wait_key(at))),
            _ => false,
        };
        return Ok(if starts_here { first.position } else { 0 });
    }
    let names = |commit: &CommitRecord| entries_of(commit).1;
    let latest = commits.last().and_then(names);
    if names(first) != Some(first.position) || latest != Some(first.position) {
        return Err(format!(
            "its log starts at position {}, which is not its latest checkpoint: that commit names {:?}, and its last \
             commit names {latest:?}",
            first.position,
            names(first)
        ));
    }
    Ok(first.position)
}
