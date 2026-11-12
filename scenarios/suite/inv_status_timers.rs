//! A timer declared on a status follows its record's status, in every log a node serves (S-WORK-01, decision 191 (p)
//! item 4). Of each applied commit that writes a record of a type with such a timer, whose status before it this log
//! shows: one that moves the record into the status holds an arming of the timer, one that moves it out holds its
//! cancel, and one that keeps it in the status, or out of it, holds neither. A fire of the timer that applies finds its
//! record still in the status, since a commit that left it cancelled the arming. Each arming ending once is
//! `each_arming_ends_once`'s.
//!
//! A record's status before a commit is what the last earlier commit of this log that wrote it left, or none for a
//! first move at the start of the log. Where compaction took the log's start and no earlier commit here wrote it, its
//! status before is unknown, and that commit is not judged. Between steps it keeps only the logs it could not read
//! (`Unread`).
//!
//! `fires_only_live_armings`, beside it, holds every timer of every app, on a status or not: a commit that ends an
//! arming (a fire, or a give-up, each naming the timer in `fired` and the arming's commit in `caused_by`) finds
//! that arming live, with no commit of the log between the two that cancels the timer or arms it again (S-WORK-02:
//! a fire applies only while its arming is live, not yet fired, cancelled or replaced). A move out of a timed
//! status cancels its timer, so a wait settled and then fired on its first arming breaks this. What armed it may be
//! gone from the log, which compaction takes, and then that end is not judged.
use std::collections::BTreeMap;

use super::invariant::{Broken, Invariant, Observed, Sees, Snapshot, SpecId};
use super::unread::Unread;
use temper_ir::kinds::App;
use temper_ir::kinds::timer::TimerWhen;
use temper_ir::values::{Name, OpaqueId, Value};
use temper_kernel::commit::CommitRecord;
use temper_step::Planned;

#[derive(Debug, Default)]
pub struct StatusTimersFollowTheirStatus {
    unread: Unread,
}

impl Invariant for StatusTimersFollowTheirStatus {
    fn name(&self) -> &'static str {
        "status_timers_follow_their_status"
    }
    fn covers(&self) -> &'static [SpecId] {
        &[]
    }
    fn check(&self, seen: &Observed<'_>) -> Result<(), Broken> {
        self.look(seen)
    }
    fn at_the_end(&self, seen: &Snapshot) -> Result<(), Broken> {
        self.look(seen)?;
        self.unread.none_left().map_err(|what| broken(self.name(), what))
    }
}

#[derive(Debug, Default)]
pub struct FiresOnlyLiveArmings {
    unread: Unread,
}

impl Invariant for FiresOnlyLiveArmings {
    fn name(&self) -> &'static str {
        "fires_only_live_armings"
    }
    fn covers(&self) -> &'static [SpecId] {
        &[]
    }
    fn check(&self, seen: &Observed<'_>) -> Result<(), Broken> {
        self.look(seen)
    }
    fn at_the_end(&self, seen: &Snapshot) -> Result<(), Broken> {
        self.look(seen)?;
        self.unread.none_left().map_err(|what| broken(self.name(), what))
    }
}

impl FiresOnlyLiveArmings {
    /// One look: each log that reads now, and each kept from an earlier look, judged.
    fn look(&self, seen: &dyn Sees) -> Result<(), Broken> {
        for (node, actor, rows) in self
            .unread
            .look(seen, |_| None)
            .map_err(|what| broken(self.name(), what))?
        {
            let mut log = Vec::with_capacity(rows.len());
            for (at, (_, row)) in rows.iter().enumerate() {
                log.push(CommitRecord::from_row(row).map_err(|why| {
                    broken(
                        self.name(),
                        format!("{actor} on node {node}: row {at} does not decode: {why:?}"),
                    )
                })?);
            }
            ends_only_live_armings(&log)
                .map_err(|what| broken(self.name(), format!("{what}, in {actor}'s log on node {node}")))?;
        }
        Ok(())
    }
}

/// An end of an arming that this log holds, whose arming a commit after it and before the end cancelled or replaced.
fn ends_only_live_armings(log: &[CommitRecord]) -> Result<(), String> {
    for end in log {
        let (Some(timer), Some(armed_at)) = (&end.fired, end.caused_by) else {
            continue;
        };
        // What armed it may be gone from the log, which compaction takes; then this end is not judged.
        if !log.iter().any(|one| one.position == armed_at) {
            continue;
        }
        let between = log
            .iter()
            .filter(|one| armed_at < one.position && one.position < end.position && one.refused.is_none());
        for one in between {
            let touches = one.follow_ons.iter().any(|planned| match planned {
                Planned::ArmTimer { timer: named, .. } | Planned::CancelTimer { timer: named } => named == timer,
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
    /// One look: each log that reads now, and each kept from an earlier look, of an actor whose app declares a
    /// timer on a status, judged.
    fn look(&self, seen: &dyn Sees) -> Result<(), Broken> {
        for (node, actor, rows) in self
            .unread
            .look(seen, |_| None)
            .map_err(|what| broken(self.name(), what))?
        {
            let Some(app) = seen.app_served(&actor) else {
                continue;
            };
            let on_status = timers_on_a_status(app);
            if on_status.is_empty() {
                continue;
            }
            let mut log = Vec::with_capacity(rows.len());
            for (at, (_, row)) in rows.iter().enumerate() {
                log.push(CommitRecord::from_row(row).map_err(|why| {
                    broken(
                        self.name(),
                        format!("{actor} on node {node}: row {at} does not decode: {why:?}"),
                    )
                })?);
            }
            follows_its_status(app, &on_status, &log)
                .map_err(|what| broken(self.name(), format!("{what}, in {actor}'s log on node {node}")))?;
        }
        Ok(())
    }
}

/// What broke, as this invariant names it.
const fn broken(invariant: &'static str, what: String) -> Broken {
    Broken { invariant, what }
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

fn follows_its_status(app: &App, on_status: &[(&Name, &Name, &Name)], log: &[CommitRecord]) -> Result<(), String> {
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
            let Some(before) = before else {
                continue;
            };
            for (timer, record, status) in on_status.iter().filter(|(_, record, _)| **record == written.record) {
                let (was, after) = (before.as_ref() == Some(*status), now.as_ref() == Some(*status));
                judge(commit, (*timer, *record, *status), &written.id, (was, after))?;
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
