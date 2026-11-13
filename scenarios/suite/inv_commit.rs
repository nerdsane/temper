//! What one commit holds of its move, read from every log a node serves, after every step. Two judges, each written
//! from its SPEC entry's words and naming that entry once another hand's plant of it is caught here (run/unit-notes/
//! suite-coverage.md); until then each names none.
//!
//! [`CommitTimeMovesOnlyForward`], written for S-COMMIT-01: a commit holds "its commit time, the later of its log
//! holder's wall clock and its actor's last commit time, so that commit time never goes backwards along an actor ...
//! since the seam's `now` can go back across a takeover or a clock step, and which is the move's "now" for its guards
//! and effects and the created or updated time of each record it writes"; "a commit the kernel makes on its own ... is
//! one such append too". In each log a look reads:
//! - each commit's time is at or after that of the commit before it, in every actor's log, a control actor's, a
//!   platform log's and a registry's among them, the kernel's own commits too;
//! - each record a commit writes, of a type the bundle it ran under declares, carries the commit's time as its
//!   `updated` stamp; and, in a log that starts at position 0, as its `created` stamp where no earlier commit of that
//!   log wrote it, and otherwise the time of the commit of that log that first wrote it.
//!
//! The storm draws clock skew, which steps a node's wall clock back or forward within the stated skew
//! (`FaultKind::ClockSkew`), and takeovers and crashes, which move an actor to a node whose clock may be behind, so a
//! holder whose clock reads before its actor's last commit time commits in the storm's setup and its own steps.
//!
//! What it doesn't judge, of S-COMMIT-01: that a commit's time is exactly the later of the two and no later (its
//! holder's clock at its step is no observer's); that it is the move's "now" for its guards and effects, beyond the
//! stamps it leaves (what a guard or an effect read of the time is no observer's); that each move is one append, that
//! the commit holds the whole move (its timers, intents, messages, claims and outcomes), that a move changes only its
//! own actor's records, and that no fact of it is written after the append; the stamps of the records a kernel-run
//! actor writes, which no bundle declares, and of a commit under a bundle the storm did not load, which it counts.
//!
//! [`RecordsBeginWithTheirFirstMove`], written for S-COMMIT-04: "No action creates a record implicitly: a record exists
//! only once a move of one of its type's declared initial actions commits ... any other action on an absent id is
//! refused as not found ... a move that would give a record an id ... that another record already holds (a create or
//! spawn onto an existing id included) is refused as a typed conflict ... and leaves every record untouched"; and "a
//! make if missing onto such an id is answered that the record is there already, commits only the message's key and
//! that answer, and changes nothing". In each log a look reads, a refused commit writes no record; and in each log that
//! starts at position 0, of each commit that was not refused, and each record it writes of a type the bundle it ran
//! under declares:
//! - a record no earlier commit of that log wrote is either the move's own record (the one it writes first, which names
//!   its action, decision 191 (o)), under an action its bundle declares on that type as initial or opening, or a record
//!   of a type that action spawns;
//! - the move's own record, under an action declared initial, is one no earlier commit of that log wrote.
//!
//! The storm's callers ask counters' `bump` and `stop` of records no `start` may have made, `start` of records one
//! already made, and runners' messages to desks no `open_desk` may have opened, so each kind of move reaches an absent
//! record and an initial one a present record, on today's storm.
//!
//! What it doesn't judge, of S-COMMIT-04: the answer the caller of a refused move hears (not found, or the typed
//! conflict naming the record that holds the id); a spawn onto an id its log already holds (a held record a move writes
//! that is not its own may be a child its action changes, which the log alone does not tell apart; no storm app
//! declares an entity group); unique keys and their claims in a registry actor (no storm app declares one); a make's
//! id, and a record of each of two types under one id each standing in its own actor; a log whose start compaction
//! took, and a commit under a bundle the storm did not load.
//!
//! Each judges each log from the first row no earlier look judged in it, when its rows begin with the rows judged
//! before, with what judging those left; any other log is judged again from its first row. A log a look can't read, and
//! every log of a node whose disk a fault changed where it lay, is kept and read again, never skipped (unread.rs), and
//! each still kept at the run's end breaks the judge that kept it. A row that does not decode breaks it.
//!
//! Each says how much it judged, for the seed's report (`counted`), each commit once however many logs and looks showed
//! it, by its actor and position.
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, Sources};
use temper_ir::kinds::record::STAMP_NAMES;
use temper_ir::values::{Name, OpaqueId, Time, Value};
use temper_kernel::commit::{CommitRecord, WrittenRecord};

use super::invariant::{Broken, Invariant, Observed, Sees, Snapshot, SpecId};
use super::unread::Unread;

/// One commit, by its actor and position.
type CommitAt = (String, u64);

/// One record, by its type and id.
type RecordAt = (Name, OpaqueId);

/// What judging a log's rows so far left, for judging the rows after them.
#[derive(Debug, Default)]
struct SoFar {
    /// The log's first row is at position 0, so what its commits wrote is all the log holds of its records.
    from_the_start: bool,
    /// The time of the last commit judged.
    last_time: Option<Time>,
    /// Each record a commit judged so far wrote, with the time of the first of them that wrote it.
    written: BTreeMap<RecordAt, Time>,
}

/// One log's rows as a look read them, each a key and a value, as `temper_kernel::Row` is, spelled out:
/// checks/dst-guards reads a type the end look holds by its last name, and inv_policy.rs has a `Row` of its own.
type KeptRows = Vec<(Vec<u8>, Vec<u8>)>;

/// Each log a look read, by its node and actor, with its rows judged so far and what judging them left.
type LogsKept = BTreeMap<(u64, String), (KeptRows, SoFar)>;

/// Each log a look reads, by its node and actor, with the rows judged so far and what judging them left.
#[derive(Debug, Default)]
struct LogWalk {
    unread: Unread,
    logs: RefCell<LogsKept>,
}

/// One commit of one log, with where it is and what the commits before it in that log left.
struct InALog<'a> {
    node: u64,
    actor: &'a str,
    commit: &'a CommitRecord,
    before: &'a SoFar,
}

impl LogWalk {
    /// One look: each log that reads now, and each kept from an earlier look, its commits handed to `judge` in order
    /// from the first no earlier look judged in it, each with what the commits before it left.
    fn look(&self, seen: &dyn Sees, mut judge: impl FnMut(&InALog<'_>) -> Result<(), String>) -> Result<(), String> {
        let mut logs = self.logs.try_borrow_mut().map_err(|_| in_use())?;
        let no_look = |node| seen.disk_damaged(node).then(|| damaged(node));
        for (node, actor, rows) in self.unread.look(seen, no_look)? {
            let (start, mut so_far) = match logs.remove(&(node, actor.clone())) {
                Some((judged, so_far)) if rows.starts_with(&judged) => (judged.len(), so_far),
                Some(_) | None => (0, SoFar::default()),
            };
            for (at, (_, row)) in rows.iter().enumerate().skip(start) {
                let commit = CommitRecord::from_row(row)
                    .map_err(|why| format!("{actor} on node {node}: row {at} does not decode: {why:?}"))?;
                if at == 0 {
                    so_far.from_the_start = commit.position == 0;
                }
                judge(&InALog {
                    node,
                    actor: &actor,
                    commit: &commit,
                    before: &so_far,
                })?;
                so_far.last_time = Some(commit.commit_time.clone());
                for record in &commit.written {
                    so_far
                        .written
                        .entry((record.record.clone(), record.id.clone()))
                        .or_insert_with(|| commit.commit_time.clone());
                }
            }
            logs.insert((node, actor), (rows, so_far));
        }
        Ok(())
    }

    /// The run's end, after its last look: no log is still kept.
    fn none_left(&self) -> Result<(), String> {
        self.unread.none_left()
    }
}

/// A move's time moves only forward along its actor, and is the time of each record it writes (S-COMMIT-01's commit
/// time): see the file's head.
#[derive(Debug, Default)]
pub struct CommitTimeMovesOnlyForward {
    walked: LogWalk,
    judged: RefCell<TimesJudged>,
}

/// What `CommitTimeMovesOnlyForward` has judged, each once.
#[derive(Debug, Default)]
struct TimesJudged {
    /// Each commit whose time was held to the one before it in its log.
    after_another: BTreeSet<CommitAt>,
    /// Each record a commit wrote, by that commit, whose stamps were held to its time.
    stamped: BTreeSet<(CommitAt, RecordAt)>,
    /// Each commit that wrote records under a bundle the storm did not load, whose stamps were not judged.
    unknown_bundle: BTreeSet<CommitAt>,
}

impl Invariant for CommitTimeMovesOnlyForward {
    fn name(&self) -> &'static str {
        "commit_time_moves_only_forward"
    }
    fn covers(&self) -> &'static [SpecId] {
        &[]
    }
    fn check(&self, seen: &Observed<'_>) -> Result<(), Broken> {
        self.look(seen)
    }
    fn at_the_end(&self, seen: &Snapshot) -> Result<(), Broken> {
        self.look(seen)?;
        self.walked.none_left().map_err(|what| self.broken(what))
    }
    fn counted(&self) -> Option<String> {
        let judged = self.judged.try_borrow().ok()?;
        Some(format!(
            "{}: {} commits held to the time of the one before, {} records' stamps held to their commit's time, {} \
             commits that wrote records under a bundle not loaded",
            self.name(),
            judged.after_another.len(),
            judged.stamped.len(),
            judged.unknown_bundle.len()
        ))
    }
}

impl CommitTimeMovesOnlyForward {
    fn broken(&self, what: String) -> Broken {
        Broken {
            invariant: self.name(),
            what,
        }
    }

    fn look(&self, seen: &dyn Sees) -> Result<(), Broken> {
        let mut judged = self.judged.try_borrow_mut().map_err(|_| self.broken(in_use()))?;
        self.walked
            .look(seen, |one| {
                let (commit, at) = (one.commit, (one.actor.to_owned(), one.commit.position));
                if let Some(before) = &one.before.last_time {
                    if commit.commit_time < *before {
                        return Err(format!(
                            "{} on node {}: the commit at {} has time {} ms, before {} ms, the time of the commit \
                             before it",
                            one.actor,
                            one.node,
                            commit.position,
                            commit.commit_time.0.to_decimal(),
                            before.0.to_decimal()
                        ));
                    }
                    judged.after_another.insert(at.clone());
                }
                let Some(app) = seen.app_of(&commit.bundle) else {
                    if !commit.written.is_empty() {
                        judged.unknown_bundle.insert(at);
                    }
                    return Ok(());
                };
                for record in commit.written.iter().filter(|record| declares(app, &record.record)) {
                    // Where the log starts at position 0, it holds when the record was made: by this commit, or by the
                    // first earlier one that wrote it.
                    let made = one.before.from_the_start.then(|| {
                        one.before
                            .written
                            .get(&(record.record.clone(), record.id.clone()))
                            .unwrap_or(&commit.commit_time)
                    });
                    stamped_at(record, &commit.commit_time, made).map_err(|what| {
                        format!(
                            "{} on node {}: the commit at {} at time {} ms {what}",
                            one.actor,
                            one.node,
                            commit.position,
                            commit.commit_time.0.to_decimal()
                        )
                    })?;
                    judged
                        .stamped
                        .insert((at.clone(), (record.record.clone(), record.id.clone())));
                }
                Ok(())
            })
            .map_err(|what| self.broken(what))
    }
}

/// A record a commit wrote carries the commit's time as its `updated` stamp, and, where its log shows when it was made,
/// that time as its `created` stamp; or what it carries instead.
fn stamped_at(record: &WrittenRecord, time: &Time, made: Option<&Time>) -> Result<(), String> {
    let [created, updated] = STAMP_NAMES;
    let stamp = |name: &str| {
        record
            .fields
            .iter()
            .find(|(field, _)| field.as_str() == name)
            .map(|(_, value)| value)
    };
    let at = |name: &str, time: &Time| matches!(stamp(name), Some(Value::Time(stamped)) if stamped == time);
    if !at(updated, time) {
        return Err(format!(
            "wrote {} {:?} with its {updated} stamp {:?}",
            record.record.as_str(),
            record.id,
            stamp(updated)
        ));
    }
    if let Some(made) = made
        && !at(created, made)
    {
        return Err(format!(
            "wrote {} {:?}, made at {} ms, with its {created} stamp {:?}",
            record.record.as_str(),
            record.id,
            made.0.to_decimal(),
            stamp(created)
        ));
    }
    Ok(())
}

/// A record exists only once its type's initial move commits, and an initial move never commits onto a record that
/// exists (S-COMMIT-04): see the file's head.
#[derive(Debug, Default)]
pub struct RecordsBeginWithTheirFirstMove {
    walked: LogWalk,
    judged: RefCell<FirstMovesJudged>,
}

/// What `RecordsBeginWithTheirFirstMove` has judged, each once.
#[derive(Debug, Default)]
struct FirstMovesJudged {
    /// Each record a commit wrote first in its log, by that commit.
    begun: BTreeSet<(CommitAt, RecordAt)>,
    /// Each commit under an initial action whose own record was held to be one its log did not hold yet.
    initial: BTreeSet<CommitAt>,
    /// Each commit not refused, in a log of an app's actor that starts at position 0, under a bundle the storm did not
    /// load.
    unknown_bundle: BTreeSet<CommitAt>,
}

impl Invariant for RecordsBeginWithTheirFirstMove {
    fn name(&self) -> &'static str {
        "records_begin_with_their_first_move"
    }
    fn covers(&self) -> &'static [SpecId] {
        &[]
    }
    fn check(&self, seen: &Observed<'_>) -> Result<(), Broken> {
        self.look(seen)
    }
    fn at_the_end(&self, seen: &Snapshot) -> Result<(), Broken> {
        self.look(seen)?;
        self.walked.none_left().map_err(|what| self.broken(what))
    }
    fn counted(&self) -> Option<String> {
        let judged = self.judged.try_borrow().ok()?;
        Some(format!(
            "{}: {} records begun, {} moves under an initial action held to an absent record, {} commits under a \
             bundle not loaded",
            self.name(),
            judged.begun.len(),
            judged.initial.len(),
            judged.unknown_bundle.len()
        ))
    }
}

impl RecordsBeginWithTheirFirstMove {
    fn broken(&self, what: String) -> Broken {
        Broken {
            invariant: self.name(),
            what,
        }
    }

    fn look(&self, seen: &dyn Sees) -> Result<(), Broken> {
        let mut judged = self.judged.try_borrow_mut().map_err(|_| self.broken(in_use()))?;
        self.walked
            .look(seen, |one| {
                let (commit, at) = (one.commit, (one.actor.to_owned(), one.commit.position));
                if commit.refused.is_some() && !commit.written.is_empty() {
                    return Err(format!(
                        "{} on node {}: the commit at {} is refused ({:?}), and writes {} records",
                        one.actor,
                        one.node,
                        commit.position,
                        commit.refused,
                        commit.written.len()
                    ));
                }
                // A platform log is no app's, and its commits write no record a bundle declares.
                if !one.before.from_the_start || commit.refused.is_some() || seen.app_served(one.actor).is_none() {
                    return Ok(());
                }
                let Some(app) = seen.app_of(&commit.bundle) else {
                    judged.unknown_bundle.insert(at);
                    return Ok(());
                };
                let said = |what: String| {
                    format!(
                        "{} on node {}: the commit at {} under {}, {what}",
                        one.actor,
                        one.node,
                        commit.position,
                        commit.action.as_str()
                    )
                };
                // The move's own record is the one it writes first, and names its action (decision 191 (o)).
                let action = commit.written.first().and_then(|own| {
                    app.actions
                        .iter()
                        .find(|action| action.name == commit.action && action.record == own.record)
                });
                for (place, record) in commit.written.iter().enumerate() {
                    if !declares(app, &record.record) {
                        continue;
                    }
                    let named = (record.record.clone(), record.id.clone());
                    let held = one.before.written.contains_key(&named);
                    let own = place == 0;
                    if held {
                        if own && action.is_some_and(|action| matches!(action.sources, Sources::Absent)) {
                            return Err(said(format!(
                                "an initial action of {}, committed onto {:?}, which an earlier commit of this log \
                                 already wrote",
                                record.record.as_str(),
                                record.id
                            )));
                        }
                        continue;
                    }
                    let begins = action.is_some_and(|action| {
                        (own && matches!(action.sources, Sources::Absent | Sources::Opening(_)))
                            || spawns(action, &record.record)
                    });
                    if !begins {
                        let how = match (action, own) {
                            (None, _) => "an action its bundle does not declare on it",
                            (Some(_), true) => "an action of its type that is neither initial nor opening",
                            (Some(_), false) => "an action that spawns no record of its type",
                        };
                        return Err(said(format!(
                            "wrote {} {:?}, which no earlier commit of this log wrote, under {how}",
                            record.record.as_str(),
                            record.id
                        )));
                    }
                    judged.begun.insert((at.clone(), named));
                    if own && action.is_some_and(|action| matches!(action.sources, Sources::Absent)) {
                        judged.initial.insert(at.clone());
                    }
                }
                Ok(())
            })
            .map_err(|what| self.broken(what))
    }
}

/// The bundle declares a record type of this name.
fn declares(app: &App, record: &Name) -> bool {
    app.records.iter().any(|declared| declared.name == *record)
}

/// This action spawns a record of this type in its move's entity group.
fn spawns(action: &Action, record: &Name) -> bool {
    action
        .effects
        .iter()
        .any(|effect| matches!(effect, Effect::Spawn { record: spawned, .. } if spawned == record))
}

/// Why a node's log is no look now: a fault changed its disk where it lay.
fn damaged(node: u64) -> String {
    format!("node {node}'s disk was changed by a fault where it lay, so its rows show nothing of what a commit left")
}

/// What a borrow of a judge's state says when another look already holds it.
fn in_use() -> String {
    "this check's state is already in use by another look".to_owned()
}
