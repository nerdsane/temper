//! A log has no gap: on every node that serves an actor's log, its commits are at positions 0, 1, 2 and on, one after
//! another, after every step. The simulator's assertion library holds the other half at each commit and restore, each
//! row under its own position's key (`a_commit_is_all_or_nothing`), and no property of it holds this one. It names no
//! SPEC promise until a plant shows it can fail (run/unit-notes/new-dst-design.md).
//!
//! A log a look can't read, whatever failed, and every log of a node whose disk a fault changed where it lay (which shows
//! nothing of what a commit left, as the assertion library holds), is deferred, never skipped (scenarios/suite/unread.rs):
//! read again at every later look and judged whole at the first that reads it, and at the run's end, after the quiet
//! phase, one still unread breaks this, a log that left its node before a read of it there succeeded among them. Known
//! gap: a commit compaction takes from a log before any look reads it is never seen.
//!
//! It says how much it judged, for the seed's report (`judged`): the commits it held to their place, each once by its
//! node, actor and position, however many looks showed it.
use std::cell::RefCell;
use std::collections::BTreeMap;

use super::invariant::{Broken, Invariant, Observed, Sees, Snapshot, SpecId};
use super::unread::{Read, Unread};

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
    fn check(&self, seen: &Observed<'_>) -> Result<(), Broken> {
        self.look(seen)
    }
    fn at_the_end(&self, seen: &Snapshot) -> Result<(), Broken> {
        self.look(seen)?;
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

    /// One look: each log that reads now, and each kept from an earlier look, judged.
    fn look(&self, seen: &dyn Sees) -> Result<(), Broken> {
        let no_look = |node| seen.disk_damaged(node).then(|| damaged(node));
        let read = self.unread.look(seen, no_look).map_err(|what| self.broken(what))?;
        self.judge(seen, &read)
    }

    /// Each log read now has its commits at 0, 1, 2 and on; a row that does not decode is broken. Every row read is
    /// decoded, through what the run's looks decoded before (`Sees::commits_of`), and judged in order: each row before
    /// the first that does not decode at its place, then that one.
    fn judge(&self, seen: &dyn Sees, read: &[Read]) -> Result<(), Broken> {
        for (node, actor, rows) in read {
            let (commits, failed) = seen.commits_of(*node, actor, rows);
            for (at, commit) in commits.iter().enumerate() {
                let at = u64::try_from(at).unwrap_or(u64::MAX);
                if commit.position != at {
                    return Err(self.broken(format!(
                        "{actor} on node {node}: the commit after {} others is at position {}",
                        at, commit.position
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

/// Why a node's log is no look now: a fault changed its disk where it lay.
fn damaged(node: u64) -> String {
    format!("node {node}'s disk was changed by a fault where it lay, so its rows show nothing of what a commit left")
}
