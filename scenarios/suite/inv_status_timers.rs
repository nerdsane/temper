//! A timer declared on a status follows its record's status, in every log a node serves (S-WORK-01, decision 191 (p)
//! item 4). Of each applied commit that writes a record of a type with such a timer, whose status before it this log
//! shows: one that moves the record into the status holds an arming of the timer, one that moves it out holds its
//! cancel, and one that keeps it in the status, or out of it, holds neither. A fire of the timer that applies finds its
//! record still in the status, since a commit that left it cancelled the arming. Each arming ending once is
//! `each_arming_ends_once`'s.
//!
//! A record's status before a commit is what the last earlier commit of this log that wrote it left, or none for a
//! first move at the start of the log. Where compaction took the log's start and no earlier commit here wrote it, its
//! status before is unknown, and that commit is not judged. While the run goes on, each judges, after each transition,
//! each node's log of each actor a commit or a restore of that transition changed, read from that node as it serves it
//! (`Seen::shown`, `Unread::look_at`), and at the run's end every log a node serves (decision 208); between steps each
//! keeps only the logs it could not read (`Unread`).
//!
//! `fires_only_live_armings`, beside it, holds every timer of every app, on a status or not: a commit that ends an
//! arming (a fire, or a give-up, each naming the timer in `fired` and the arming's commit in `caused_by`) finds
//! that arming live, with no commit of the log between the two that cancels the timer or arms it again (S-WORK-02:
//! a fire applies only while its arming is live, not yet fired, cancelled or replaced). A move out of a timed
//! status cancels its timer, so a wait settled and then fired on its first arming breaks this. What armed it may be
//! gone from the log, which compaction takes, and then that end is not judged.
//!
//! Each says how much it judged, for the seed's report (`judged`, and `counted` beside it), each commit once however
//! many logs and looks showed it, by its actor and position: the first, each commit it judged as to a timer on a status
//! of a record it wrote, and each fire of such a timer it judged, and beside them each commit that moved a record into a
//! timed status, each that moved one out by a move of its own before the timer's fire, and each fire of such a timer
//! that applied; the second, each end of an arming it judged.
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use super::invariant::{Broken, Invariant, Observed, Seen, Sees, Snapshot, SpecId};
use super::unread::{Read, Unread};
use temper_ir::kinds::App;
use temper_ir::kinds::timer::TimerWhen;
use temper_ir::values::{Name, OpaqueId, Value};
use temper_kernel::commit::CommitRecord;
use temper_step::Planned;

#[derive(Debug, Default)]
pub struct StatusTimersFollowTheirStatus {
    unread: Unread,
    judged: RefCell<StatusTimesSeen>,
}

/// One commit, by its actor and position.
type CommitAt = (String, u64);

/// What `StatusTimersFollowTheirStatus` has judged, each commit once.
#[derive(Debug, Default)]
struct StatusTimesSeen {
    /// A commit judged as to a timer on a status of a record it wrote: its record's status before it shown.
    commits: BTreeSet<CommitAt>,
    /// A commit that moved a record into a timed status.
    entered: BTreeSet<CommitAt>,
    /// A commit that moved a record out of one by a move of its own, before the timer's fire.
    left_by_a_move: BTreeSet<CommitAt>,
    /// A fire of a timer on a status that applied, whether or not this log showed its record's status before it.
    fired: BTreeSet<CommitAt>,
    /// Of those, each fire judged: its record's status before it shown.
    fires_judged: BTreeSet<CommitAt>,
}

impl Invariant for StatusTimersFollowTheirStatus {
    fn name(&self) -> &'static str {
        "status_timers_follow_their_status"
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
        self.unread.none_left().map_err(|what| broken(self.name(), what))
    }
    fn judged(&self) -> Vec<(&'static str, u64)> {
        let Ok(judged) = self.judged.try_borrow() else {
            return vec![];
        };
        vec![
            (
                "commits as to a timer on their record's status",
                len_of(&judged.commits),
            ),
            ("fires of such a timer", len_of(&judged.fires_judged)),
        ]
    }
    fn counted(&self) -> Option<String> {
        let judged = self.judged.try_borrow().ok()?;
        Some(format!(
            "{} moves into a timed status, {} out of it by a move before its timer, {} fires applied",
            judged.entered.len(),
            judged.left_by_a_move.len(),
            judged.fired.len(),
        ))
    }
}

#[derive(Debug, Default)]
pub struct FiresOnlyLiveArmings {
    unread: Unread,
    /// Each end of an arming judged: its arming was in the log.
    ends_judged: RefCell<BTreeSet<CommitAt>>,
}

impl Invariant for FiresOnlyLiveArmings {
    fn name(&self) -> &'static str {
        "fires_only_live_armings"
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
        self.unread.none_left().map_err(|what| broken(self.name(), what))
    }
    fn judged(&self) -> Vec<(&'static str, u64)> {
        let Ok(ends) = self.ends_judged.try_borrow() else {
            return vec![];
        };
        vec![("ends of an arming", len_of(&ends))]
    }
}

impl FiresOnlyLiveArmings {
    /// One look: each log a commit or a restore of this transition changed (`new`), or at the run's end each log every
    /// node serves, and each kept from an earlier look, judged.
    fn look(&self, new: Option<&Seen<'_>>, seen: &dyn Sees) -> Result<(), Broken> {
        let mut ends = self
            .ends_judged
            .try_borrow_mut()
            .map_err(|_| broken(self.name(), in_use()))?;
        for (node, actor, rows) in read(new, seen, &self.unread).map_err(|what| broken(self.name(), what))? {
            let (log, failed) = seen.commits_of(node, &actor, &rows);
            if let Some((at, why)) = failed {
                return Err(broken(
                    self.name(),
                    format!("{actor} on node {node}: row {at} does not decode: {why:?}"),
                ));
            }
            ends_only_live_armings(&log, |end| {
                ends.insert((actor.clone(), end));
            })
            .map_err(|what| broken(self.name(), format!("{what}, in {actor}'s log on node {node}")))?;
        }
        Ok(())
    }
}

/// An end of an arming that this log holds, whose arming a commit after it and before the end cancelled or replaced;
/// each end judged is handed to `judged` by its position.
fn ends_only_live_armings(log: &[CommitRecord], mut judged: impl FnMut(u64)) -> Result<(), String> {
    for end in log {
        let (Some(timer), Some(armed_at)) = (&end.fired, end.caused_by) else {
            continue;
        };
        // What armed it may be gone from the log, which compaction takes; then this end is not judged.
        if !log.iter().any(|one| one.position == armed_at) {
            continue;
        }
        judged(end.position);
        // Approved: Rita via hub 26 Nov 11:20 PM ET overnight mandate. An arming is the record's that armed it
        // (`moved`), so only that record's arming or cancel of the timer ends it, and any arming or cancel of it ends
        // one a row of log schema 5 left, which names no record (S-WORK-01). By name alone a sibling's arming broke
        // this.
        let armed_on = log
            .iter()
            .find(|one| one.position == armed_at)
            .and_then(|one| one.moved.as_ref());
        let between = log
            .iter()
            .filter(|one| armed_at < one.position && one.position < end.position && one.refused.is_none());
        for one in between {
            let same = one.moved.as_ref() == armed_on;
            let touches = one.follow_ons.iter().any(|planned| match planned {
                Planned::ArmTimer { timer: named, .. } => named == timer && (same || armed_on.is_none()),
                Planned::CancelTimer { timer: named } => named == timer && (same || armed_on.is_none()),
                _ => false,
            });
            if touches {
                return Err(format!(
                    "the commit at {} ended the arming of {} made at {armed_at}, which the commit at {} had \
                     already cancelled or armed again",
                    end.position,
                    timer.as_str(),
                    one.position
                ));
            }
        }
    }
    Ok(())
}

impl StatusTimersFollowTheirStatus {
    /// One look: each log a commit or a restore of this transition changed (`new`), or at the run's end each log every
    /// node serves, and each kept from an earlier look, of an actor whose app declares a timer on a status, judged.
    fn look(&self, new: Option<&Seen<'_>>, seen: &dyn Sees) -> Result<(), Broken> {
        let mut judged = self
            .judged
            .try_borrow_mut()
            .map_err(|_| broken(self.name(), in_use()))?;
        for (node, actor, rows) in read(new, seen, &self.unread).map_err(|what| broken(self.name(), what))? {
            // A log whose app no node serves yet is read again at every look until one does, while the run goes on.
            let Some(app) = seen.app_served(&actor) else {
                if new.is_some() {
                    self.unread
                        .again(seen, (node, &actor))
                        .map_err(|what| broken(self.name(), what))?;
                }
                continue;
            };
            let on_status = timers_on_a_status(app);
            if on_status.is_empty() {
                continue;
            }
            let (log, failed) = seen.commits_of(node, &actor, &rows);
            if let Some((at, why)) = failed {
                return Err(broken(
                    self.name(),
                    format!("{actor} on node {node}: row {at} does not decode: {why:?}"),
                ));
            }
            follows_its_status(app, &on_status, &log, (&actor, &mut judged))
                .map_err(|what| broken(self.name(), format!("{what}, in {actor}'s log on node {node}")))?;
        }
        Ok(())
    }
}

/// The logs a look judges: while the run goes on, each a commit or a restore of this transition changed
/// (`Seen::shown`), and each kept; at the run's end, each every node serves, and each kept.
fn read(new: Option<&Seen<'_>>, seen: &dyn Sees, unread: &Unread) -> Result<Vec<Read>, String> {
    match new {
        Some(new) => unread.look_at(new, seen, |_| None),
        None => unread.look(seen, |_| None),
    }
}

/// What broke, as this invariant names it.
const fn broken(invariant: &'static str, what: String) -> Broken {
    Broken { invariant, what }
}

/// How many a set holds, as the report counts.
fn len_of(set: &BTreeSet<CommitAt>) -> u64 {
    u64::try_from(set.len()).unwrap_or(u64::MAX)
}

/// What a borrow of this check's state says when another look already holds it.
fn in_use() -> String {
    "this check's state is already in use by another look".to_owned()
}

/// Each timer the app declares on a status: its name, the record type and that status.
fn timers_on_a_status(app: &App) -> Vec<(&Name, &Name, &Name)> {
    app.timers
        .iter()
        .filter_map(|timer| match &timer.when {
            TimerWhen::WhileIn { status, .. } => Some((&timer.name, &timer.record, status)),
            TimerWhen::Wait { .. } | TimerWhen::Cron { .. } => None,
        })
        .collect()
}

/// The status a written record holds, by its type's status field.
fn status_of<'a>(app: &App, record: &Name, fields: &'a BTreeMap<Name, Value>) -> Option<&'a Name> {
    let field = &app.record(record)?.status;
    if let Value::Sum { variant, .. } = fields.get(field)? {
        Some(variant)
    } else {
        None
    }
}

fn follows_its_status(
    app: &App,
    on_status: &[(&Name, &Name, &Name)],
    log: &[CommitRecord],
    (actor, judged): (&str, &mut StatusTimesSeen),
) -> Result<(), String> {
    // The status each record of this log was left in by the last commit here that wrote it.
    let mut left: BTreeMap<(Name, OpaqueId), Option<Name>> = BTreeMap::new();
    let starts_at_zero = log.first().is_none_or(|first| first.position == 0);
    for commit in log.iter().filter(|commit| commit.refused.is_none()) {
        for written in &commit.written {
            let now = status_of(app, &written.record, &written.fields).cloned();
            // A first move at the start of the log found no record; past a compacted start, nothing says.
            let before = match left.insert((written.record.clone(), written.id.clone()), now.clone()) {
                Some(before) => Some(before),
                None if starts_at_zero => Some(None),
                None => None,
            };
            let on_it = || on_status.iter().filter(|(_, record, _)| **record == written.record);
            let one = (actor.to_owned(), commit.position);
            if on_it().any(|(timer, _, _)| commit.fired.as_ref() == Some(*timer)) {
                judged.fired.insert(one.clone());
            }
            let Some(before) = before else {
                continue;
            };
            for (timer, record, status) in on_it() {
                let (was, after) = (before.as_ref() == Some(*status), now.as_ref() == Some(*status));
                judge(commit, (*timer, *record, *status), &written.id, (was, after))?;
                judged.commits.insert(one.clone());
                let fires = commit.fired.as_ref() == Some(*timer);
                let counts = match (was, after) {
                    _ if fires => &mut judged.fires_judged,
                    (false, true) => &mut judged.entered,
                    (true, false) => &mut judged.left_by_a_move,
                    _ => continue,
                };
                counts.insert(one.clone());
            }
        }
    }
    Ok(())
}

/// One commit, as to one timer on a status of a record it wrote, whose status it found and left as these say.
fn judge(
    commit: &CommitRecord,
    (timer, _, status): (&Name, &Name, &Name),
    id: &OpaqueId,
    (was, after): (bool, bool),
) -> Result<(), String> {
    let arms = commit
        .follow_ons
        .iter()
        .any(|one| matches!(one, Planned::ArmTimer { timer: named, .. } if named == timer));
    let cancels = commit
        .follow_ons
        .iter()
        .any(|one| matches!(one, Planned::CancelTimer { timer: named } if named == timer));
    let fires = commit.fired.as_ref() == Some(timer);
    let (at, timer, status, id) = (commit.position, timer.as_str(), status.as_str(), id.as_str());
    if fires && !was {
        return Err(format!(
            "the fire of {timer} at {at} applied on {id}, which had left {status}"
        ));
    }
    match (was, after) {
        (false, true) if !arms || cancels => Err(format!(
            "the commit at {at} moved {id} into {status} and did not arm {timer} alone \
             (armed: {arms}, cancelled: {cancels})"
        )),
        (true, false) if !cancels || arms => Err(format!(
            "the commit at {at} moved {id} out of {status} and did not cancel {timer} alone \
             (armed: {arms}, cancelled: {cancels})"
        )),
        (true, true) | (false, false) if arms || cancels => Err(format!(
            "the commit at {at} kept {id} where it was as to {status}, and armed or cancelled {timer}"
        )),
        _ => Ok(()),
    }
}
