//! A log a look can't read is deferred, never skipped (the lead's rule for the suite's invariants, about 3:25 pm, 11
//! November). A read of a node's log that fails, whatever failed, is no look at that log: it is kept, with why, and read
//! again at every later look, and what it holds is judged at the first look that reads it, the commits made while it was
//! kept among them. At the run's end, after the quiet phase, every log still kept must read: one whose read fails there
//! breaks the invariant that kept it. No cause of a failure is read here but one, production's own type: a read that
//! fails on a lock a handler's panic poisoned (`LogUnread::Poisoned`) breaks the invariant at once, as a handler's
//! panic is a bug whoever sees it (the lead's ruling on this file's first review, 11 November). A caller may also name nodes whose logs show
//! nothing now (`no_look`), which are kept the same way: inv_no_gap and inv_tenant name a node whose disk a fault changed
//! where it lay, by the run's record of it (`Sees::disk_damaged`), and inv_timers_messages names none. The run's end
//! looks at a snapshot taken after the quiet phase (`Snapshot`), which reads as a look does.
//!
//! A log leaves the list only when a look reads it. One whose node shows no log of it at a look (the node is down, the
//! actor has left it, or a handler has its database open) stays on it, as inv_door keeps one: that node has shown none
//! of what the log held, so a copy that left its node before a read of it there succeeded breaks at the run's end.
//! Known gap: a commit compaction takes from a log before any look reads it is never seen.
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use temper_kernel::Row;

use super::invariant::{LogUnread, Sees};

/// One node's log of one actor, as a look read it: the node, the actor, and each row as the node serves it.
pub type Read = (u64, String, Vec<Row>);

/// Each node's log of an actor that a look could not read, with why, for every later look and the run's end.
#[derive(Debug, Default)]
pub struct Unread {
    kept: RefCell<BTreeMap<(u64, String), String>>,
    /// Each log a commit or a restore changed whose node showed none of it at the look after (a handler had its
    /// database open), read again at every later look while its node has a place for its actor, as a look after every
    /// step read every log a node had a place for (`look_at`).
    showing: RefCell<BTreeSet<(u64, String)>>,
}

impl Unread {
    /// One look: each log each node holds now, and each one an earlier look could not read, read now. A log that reads is
    /// handed back to be judged. One whose read fails is kept, and so is every log of a node that `no_look` says shows
    /// nothing now, with its why; but a read that fails on a lock a handler's panic poisoned is `Err` at once. One kept
    /// whose node shows none of it now stays kept: it has been read nowhere.
    pub fn look(&self, seen: &dyn Sees, no_look: impl Fn(u64) -> Option<String>) -> Result<Vec<Read>, String> {
        self.read(seen, no_look, None)
    }

    /// A look at these logs, each a node's log of an actor an event of this transition changed (`Seen::shown`), each one
    /// an earlier look could not read, and each an earlier event changed whose node showed none of it since and still has
    /// a place for its actor, read now as `look` reads them: for an invariant that reads a log once each commit or
    /// restore changes it (decision 208), not every log after every step.
    pub fn look_at(
        &self,
        seen: &dyn Sees,
        no_look: impl Fn(u64) -> Option<String>,
        these: BTreeSet<(u64, String)>,
    ) -> Result<Vec<Read>, String> {
        self.read(seen, no_look, Some(these))
    }

    /// The logs kept, and those named (`these`), or, with none named, each log each node holds now, read.
    fn read(
        &self,
        seen: &dyn Sees,
        no_look: impl Fn(u64) -> Option<String>,
        these: Option<BTreeSet<(u64, String)>>,
    ) -> Result<Vec<Read>, String> {
        let mut kept = self.kept.try_borrow_mut().map_err(|_| in_use())?;
        let mut showing = self.showing.try_borrow_mut().map_err(|_| in_use())?;
        let mut to_read: BTreeSet<(u64, String)> = kept.keys().cloned().collect();
        let named = these.is_some();
        match these {
            Some(these) => {
                to_read.extend(these);
                to_read.extend(showing.iter().cloned());
            }
            None => {
                for node in seen.nodes() {
                    to_read.extend(seen.held(node).into_iter().map(|actor| (node, actor)));
                }
            }
        }
        let mut read = vec![];
        for (node, actor) in to_read {
            if let Some(why) = no_look(node) {
                kept.insert((node, actor), why);
                continue;
            }
            match seen.log_rows(node, &actor) {
                Ok(Some(rows)) => {
                    kept.remove(&(node, actor.clone()));
                    showing.remove(&(node, actor.clone()));
                    read.push((node, actor, rows));
                }
                // A node showing no log of it now has shown none of what it held: a kept log stays kept. One an event
                // changed is read again at a later look, while its node has a place for its actor.
                Ok(None) if named && seen.held(node).contains(&actor) => {
                    showing.insert((node, actor));
                }
                Ok(None) => {
                    showing.remove(&(node, actor));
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
