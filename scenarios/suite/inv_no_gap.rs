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
//! succeeded among them. That end look reads each log as its node would read it were it to let the actor go and claim it
//! again, never the node's file as it lies (`Observed::reopened_log_rows`): production's reuse opens a copy of the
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
//! It says how much it judged, for the seed's report (`judged`): the commits it held to their place, each once by its
//! node, actor and position, however many looks showed it.
use std::cell::RefCell;
use std::collections::BTreeMap;

use super::invariant::{Broken, Invariant, Observed, Seen, Sees, Snapshot, SpecId};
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
            let first = view_starts_at(actor, commits.as_slice())
                .map_err(|what| self.broken(format!("{actor} on node {node}: {what}")))?;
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
}

/// Where this log starts: 0, or, for an app's index, at its latest checkpoint, the one its last commit names, which its
/// first commit must be. A log of any other actor that starts past 0 is judged from 0, so its gap is named.
pub(super) fn view_starts_at(actor: &str, commits: &[CommitRecord]) -> Result<u64, String> {
    let running = mint_running(actor).ok();
    let Some(first) = commits.first().filter(|_| is_index_actor(running.as_ref())) else {
        return Ok(0);
    };
    if first.position == 0 {
        return Ok(0);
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
