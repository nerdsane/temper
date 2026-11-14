//! A log has no gap: on every node that serves an actor's log, its commits are at positions 0, 1, 2 and on, one after
//! another, as each commit and restore there shows it, as it comes (decision 208), and at the run's end. The simulator's assertion library holds the other half at each commit and restore, each
//! row under its own position's key (`a_commit_is_all_or_nothing`), and no property of it holds this one. It names no
//! SPEC promise until a plant shows it can fail (run/unit-notes/new-dst-design.md).
//!
//! While the run goes on it judges, after each transition, the node's log of each actor that a commit or a restore of
//! that transition showed, as that event read it (`Seen::logs`). A log shown by a commit whose rows did not read, and
//! every log shown on a node whose disk a fault changed where it lay (which shows nothing of what a commit left, as the
//! assertion library holds), is deferred, never skipped (scenarios/suite/unread.rs): read from its node again at every
//! later look and judged whole at the first that reads it. At the run's end, after the quiet phase, it judges every log
//! a node serves, and one still unread breaks this, a log that left its node before a read of it there succeeded among
//! them. What changes a log with no commit or restore, if anything did, is seen at that log's next commit or at the
//! end.
//!
//! It says how much it judged, for the seed's report (`judged`): the commits it held to their place, each once by its
//! node, actor and position, however many looks showed it.
use std::cell::RefCell;
use std::collections::BTreeMap;

use super::invariant::{Broken, Invariant, Observed, Sees, Seen, Snapshot, SpecId};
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
    fn saw(&self, new: &Seen<'_>, now: &Observed<'_>) -> Result<(), Broken> {
        self.look(Some(new), now)
    }
    fn check(&self, _seen: &Observed<'_>) -> Result<(), Broken> {
        Ok(())
    }
    fn at_the_end(&self, seen: &Snapshot) -> Result<(), Broken> {
        self.look(None, seen)?;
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

    /// One look: while the run goes on (`new`), each log this transition's events showed, and each kept from an earlier
    /// look, read now; at the run's end, each log every node serves, and each kept. Each judged.
    fn look(&self, new: Option<&Seen<'_>>, seen: &dyn Sees) -> Result<(), Broken> {
        let no_look = |node| seen.disk_damaged(node).then(|| damaged(node));
        let read = match new {
            None => self.unread.look(seen, no_look).map_err(|what| self.broken(what))?,
            Some(new) => {
                let mut read = vec![];
                for (node, actor, rows) in new.logs() {
                    let kept = match (rows, no_look(node)) {
                        (Some(rows), None) => {
                            read.push((node, actor.to_owned(), rows));
                            Ok(())
                        }
                        (None, _) => self.unread.keep(
                            (node, actor),
                            format!("{actor} on node {node}: a commit there was reported with its rows unread"),
                        ),
                        (Some(_), Some(why)) => self.unread.keep((node, actor), why),
                    };
                    kept.map_err(|what| self.broken(what))?;
                }
                read.extend(self.unread.look_kept(seen, no_look).map_err(|what| self.broken(what))?);
                read
            }
        };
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
