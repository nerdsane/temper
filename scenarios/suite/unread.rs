//! A log a look can't read is deferred, never skipped (the lead's rule for the suite's invariants, about 3:25 pm, 11
//! November). A read of a node's log that fails, whatever failed, is no look at that log: it is kept, with why, and read
//! again at every later look, and what it holds is judged at the first look that reads it, the commits made while it was
//! kept among them. At the run's end, after the quiet phase, every log still kept must read: one whose read fails there
//! breaks the invariant that kept it. No cause of a failure is read here but one, production's own type: a read that
//! fails on a lock a handler's panic poisoned (`LogUnread::Poisoned`) breaks the invariant at once, as a handler's
//! panic is a bug whoever sees it (the lead's ruling on this file's first review, 11 November). A caller may also name nodes whose logs show
//! nothing now (`no_look`), which are kept the same way; none names any today. The run's end looks at a snapshot taken
//! after the quiet phase (`Snapshot`), which reads as a look does.
//!
//! A log leaves the list only when a look reads it. One whose node shows no log of it at a look (the node is down, the
//! actor has left it, or a handler has its database open) stays on it, as inv_authz keeps one: that node has shown none
//! of what the log held, so a copy that left its node before a read of it there succeeded breaks at the run's end,
//! but for a copy gone for good (`Sees::let_go_for_good`), which leaves the list: one its node's next claim cannot
//! reuse, by production's own rule (`Storage::reuses`), so that claim restores from the bucket over it and no caller
//! can have that node read it again (hub for Rita, 28 November 2026, widening her 23 November rulings, a copy dropped
//! as bad and one left on a stop once another node holds the actor later, to the rule they were cases of). A copy that
//! left which its node's next claim would reuse still breaks.
//! Known gap: a commit compaction takes from a log before any look reads it is never seen.
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use super::invariant::{LogUnread, RowsRead, Seen, Sees};

/// One node's log of one actor, as a look read it: the node, the actor, and each row as the node serves it.
pub type Read = (u64, String, RowsRead);

/// A read of one node's log of one actor, by node and actor, as a look makes it: its rows, none when the node holds no
/// log of it, or how the read failed.
pub type ReadsALog<'a> = dyn Fn(u64, &str) -> Result<Option<RowsRead>, LogUnread> + 'a;

/// Each node's log of an actor that a look could not read, with why, for every later look and the run's end.
#[derive(Debug, Default)]
pub struct Unread {
    kept: RefCell<BTreeMap<(u64, String), String>>,
    changed: Changed,
}

/// Which logs a look reads (decision 208): while the run goes on, each node's log of an actor that the transition
/// changed or may have (`Seen::shown`), and each such log whose node showed none of it at an earlier look (a handler
/// had its database open) or that its invariant could not judge yet (`Unread::again`), while its node has a place for
/// its actor, as a look after every step read every log a node had a place for; at the run's end, each log every node
/// has a place for.
#[derive(Debug, Default)]
pub struct Changed {
    showing: RefCell<BTreeSet<(u64, String)>>,
}

impl Changed {
    /// The logs a look reads now: while the run goes on (`new`), those this transition changed and those still to be
    /// shown; at the run's end, each log every node has a place for.
    pub fn to_read(&self, new: Option<&Seen<'_>>, seen: &dyn Sees) -> Result<BTreeSet<(u64, String)>, String> {
        let showing = self.showing.try_borrow().map_err(|_| in_use())?;
        let mut to_read = BTreeSet::new();
        match new {
            Some(new) => {
                to_read.extend(new.shown());
                to_read.extend(showing.iter().cloned());
            }
            None => {
                for node in seen.nodes() {
                    to_read.extend(seen.held(node).into_iter().map(|actor| (node, actor)));
                }
            }
        }
        Ok(to_read)
    }

    /// What a read of this log came to, while the run goes on: it showed the log, or its node showed none of it, when
    /// it is read again at a later look while its node has a place for its actor.
    pub fn read(&self, seen: &dyn Sees, (node, actor): (u64, &str), shown: bool) -> Result<(), String> {
        let mut showing = self.showing.try_borrow_mut().map_err(|_| in_use())?;
        if !shown && seen.held(node).iter().any(|held| held == actor) {
            showing.insert((node, actor.to_owned()));
        } else {
            showing.remove(&(node, actor.to_owned()));
        }
        Ok(())
    }
}

impl Unread {
    /// One look: each log each node holds now, and each one an earlier look could not read, read now. A log that reads
    /// is handed back to be judged. One whose read fails is kept, and so is every log of a node that `no_look` says
    /// shows nothing now, with its why; but a read that fails on a lock a handler's panic poisoned is `Err` at once.
    /// One kept whose node shows none of it now stays kept: it has been read nowhere.
    pub fn look(&self, seen: &dyn Sees, no_look: impl Fn(u64) -> Option<String>) -> Result<Vec<Read>, String> {
        self.read(None, seen, no_look, &|node, actor| seen.log_rows(node, actor))
    }

    /// A look as `look` makes, each log read by `rows` rather than as its node serves it now: at the run's end, as its
    /// node would read it on its next claim (inv_no_gap.rs).
    pub fn look_reading(&self, seen: &dyn Sees, rows: &ReadsALog<'_>) -> Result<Vec<Read>, String> {
        self.read(None, seen, |_| None, rows)
    }

    /// A look at the logs this transition's events changed (`new`), as `Changed` names them, and each one an earlier
    /// look could not read, read now as `look` reads them: for an invariant that reads a log once each commit or
    /// restore changes it (decision 208), not every log after every step.
    pub fn look_at(
        &self,
        new: &Seen<'_>,
        seen: &dyn Sees,
        no_look: impl Fn(u64) -> Option<String>,
    ) -> Result<Vec<Read>, String> {
        self.read(Some(new), seen, no_look, &|node, actor| seen.log_rows(node, actor))
    }

    /// A log a look read that its invariant can't judge yet, as its app is not known yet: read again at every later
    /// look while its node has a place for its actor, as a look after every step read every log, until it is judged.
    pub fn again(&self, seen: &dyn Sees, (node, actor): (u64, &str)) -> Result<(), String> {
        self.changed.read(seen, (node, actor), false)
    }

    /// A log a look read whose judging needs another read of its node beside it, which failed: kept with why, as a log
    /// whose own read failed is, so it is read again at every later look and breaks the run's end if it never reads.
    /// Added for t-v2-actor-db-cap: a record actor's checkpoint rows, read beside its log (inv_no_gap.rs).
    pub fn keep(&self, (node, actor): (u64, &str), why: String) -> Result<(), String> {
        let mut kept = self.kept.try_borrow_mut().map_err(|_| in_use())?;
        kept.insert((node, actor.to_owned()), why);
        Ok(())
    }

    /// The logs kept, and those `Changed` names, read.
    fn read(
        &self,
        new: Option<&Seen<'_>>,
        seen: &dyn Sees,
        no_look: impl Fn(u64) -> Option<String>,
        rows: &ReadsALog<'_>,
    ) -> Result<Vec<Read>, String> {
        let mut kept = self.kept.try_borrow_mut().map_err(|_| in_use())?;
        let mut to_read: BTreeSet<(u64, String)> = kept.keys().cloned().collect();
        to_read.extend(self.changed.to_read(new, seen)?);
        let mut read = vec![];
        for (node, actor) in to_read {
            if let Some(why) = no_look(node) {
                kept.insert((node, actor), why);
                continue;
            }
            match rows(node, actor.as_str()) {
                Ok(Some(rows)) => {
                    kept.remove(&(node, actor.clone()));
                    self.changed.read(seen, (node, &actor), true)?;
                    read.push((node, actor, rows));
                }
                // A node showing no log of it now has shown none of what it held: a kept log stays kept, unless that
                // node's copy is gone for good. One an event changed is read again at a
                // later look, while its node has a place for its actor (`Changed`).
                Ok(None) => {
                    if seen.let_go_for_good(node, &actor) {
                        kept.remove(&(node, actor.clone()));
                    }
                    if new.is_some() {
                        self.changed.read(seen, (node, &actor), false)?;
                    }
                }
                Err(LogUnread::Poisoned(why)) => return Err(why),
                Err(LogUnread::Failed(why)) => {
                    kept.insert((node, actor), why);
                }
            }
        }
        Ok(read)
    }

    /// The run's end, after its last look: no log is still kept.
    pub fn none_left(&self) -> Result<(), String> {
        let kept = self.kept.try_borrow_mut().map_err(|_| in_use())?;
        match kept.iter().next() {
            Some(((node, actor), why)) => Err(format!(
                "{actor} on node {node}: its log never read again before the run's end, so what it holds was never \
                 judged: {why} ({} log(s) unread in all)",
                kept.len()
            )),
            None => Ok(()),
        }
    }
}

/// What a borrow of this check's state says when another look already holds it.
fn in_use() -> String {
    "this check's state is already in use by another look".to_owned()
}
