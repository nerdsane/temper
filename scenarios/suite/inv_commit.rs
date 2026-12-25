//! What one commit holds of its move, read from each node's log once each commit or restore there changes it, as it
//! comes (decision 208), and from every log a node serves at the run's end. Three judges, each written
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
//!   log wrote it, and otherwise the time of the commit of that log that first wrote it;
//! - but the record an import action brings in (S-EVOLVE-05's default: "an import action alone may set a record's first
//!   and last move times from the export") carries, as its `created` and `updated` stamps, exactly the first and last
//!   move times its import's ask carried (`first_at`, `last_at`), with the time it entered its status (`entered_at`)
//!   between them and the last at or before the commit's own time, which still moves only forward; a later commit of
//!   its log holds its `created` stamp to that first move time. Which commits are imports is read from the action the
//!   bundle declares (`Sources::Imported`, which the one loader checks), never from a stamp or anything a caller sent.
//!   An import's commit no finished ask carried times for breaks it at the run's end.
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
//! It names S-COMMIT-01, in part, on plant writer 2's `a-commit-is-stamped-with-its-holders-clock-alone`
//! (plants/S-COMMIT-01), which stamps every commit of an app actor's log with its holder's clock alone, on the commits
//! storm, its home. That storm follows one takeover of a counter's record in two with a commit at the new holder, that
//! holder's clock stepped back and another commit there (storm.rs `Run::a_new_holders_clock_steps_back`), the written
//! schedule `a_commit_after_its_new_holders_clock_steps_back`'s order, and with the plant in, this judge broke first on
//! 18 of the 61 clean seeds of 0-63 at 1513833c0: each of the 17 where that race placed, and seed 11, where it placed
//! none on the clean tree (run/logs/storms/clockback-commits-1513833c0-64.log in the records). Before, on the schedule
//! alone, it broke at the commit the schedule placed on seeds 2, 6, 16 and 19 at c1d3c8b0c, and 2 and 6 at 26951de46
//! (run/logs/clock-back/), where `temper-v2 plant` answered "error", the schedule failing clean on most of its seeds.
//! What the race is not shown to reach of what it names: the "across a takeover" half, a new holder's first commit
//! behind its old holder's last, which a claim after a handoff, or a clock stepped back between a takeover and the new
//! holder's first commit, could give; the race draws neither, and the claims after a roll's handoffs the storm reaches
//! are not shown to commit behind the old holder; and a registry actor's commits, on this same machine, since no suite
//! app declares a unique key. Nor does it judge the `now` of reads, who-holds, history and asked moves on these
//! logs, which commit nothing.
//! check = "commits_and_logs_hold_through_a_storm"
//! invariant = "commit_time_moves_only_forward"
//! covers = ["S-COMMIT-01"] owner = "suite-commit-log"
//! route = "dst"
//!
//! Its import arm runs only where an app declares an import action, which no storm app does: the run that brings V1
//! records in through one, scenarios/migrate/imports.rs, under the suite's judge at every step, is where a plant of it
//! is caught.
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
//! id, and a record of each of two types under one id each standing in its own actor; a log whose start a trim
//! took before a look walked it from position 0, and a commit under a bundle the storm did not load.
//!
//! It names S-COMMIT-04 in `covers()` on v2-dst-claims's plant
//! (plants/S-COMMIT-04/a-first-move-onto-a-held-id-updates-it), an initial action asked onto an id a record already
//! holds run as an update of that record, keeping its created stamp: it broke first on the commits storm's clean seeds
//! 0 and 2 at f53e94bf (`temper-v2 plant`, 21 November). An earlier plant that overwrote the held record outright was
//! cut short on those seeds by commit_time_moves_only_forward, which reads the new created stamp, and was not filed.
//! check = "commits_and_logs_hold_through_a_storm"
//! invariant = "records_begin_with_their_first_move"
//! covers = ["S-COMMIT-04"] owner = "suite-commit-log"
//! route = "dst"
//!
//! [`ARepeatGetsItsFirstReceipt`], written for S-COMMIT-03: "Every write carries an idempotency key ... kept in its
//! commit record with its action, a digest of its resolved params and its principal ... a repeat that matches all three
//! returns the first receipt ... the same key with a different action, params or principal is a typed conflict;
//! duplicates are decided from the dedup index of the log of the actor the write reaches ... a key is scoped to that
//! actor"; follow-on keys "stored in the commit that creates its work ... never derived again". In each log a look reads,
//! no key, a caller's or the kernel's, is in two commits; and of the answers the client heard, each receipt (`Applied`
//! or `Replayed`) under one key on one actor names one position, for one write (its record type, action, record,
//! principal and input, as its asker sent them), the first receipt's; and the commit a log shows at that position under
//! that key is that write's, by its action, its principal and the record it writes first. SPEC lets a key apply again
//! once its 30-day window has passed; no storm runs a day of its clock, so a key twice is broken here with no exception,
//! which would have to trust the times production stored.
//!
//! The storm of every invariant asks a key again only for the same write (a front's tries, the quiet phase's repeat);
//! the commits storm's key-again step (decision 208) also asks another write under a key the client heard commit, which
//! must be a typed conflict: each such ask answered is counted as a key's reuse held to no receipt of its own, and one
//! told a receipt breaks this. What it doesn't judge: the params' digest a commit keeps
//! (the kernel's own, which a judge would have to compute again), a repeat refused where it should have its receipt, a
//! repeat past If-Match or a pin, and a caller's key that equals a follow-on's.
//!
//! It names S-COMMIT-02 and S-COMMIT-03 in `covers` on the commits storm, each on a plant another hand wrote that breaks
//! it there, by a key in two commits of one log (the seeds each is caught on are in run/logs/storms/plant7a-*.log in the
//! records, rerun at the landing's tip): plants/S-COMMIT-02/a-key-conflict-that-commits-anyway.patch, a write answered
//! as its key's typed conflict whose move commits under that key anyway (S-COMMIT-02: "a write is refused or failed only
//! when nothing of its move was committed"), and plants/S-COMMIT-03/a-key-reused-with-other-params-is-a-new-write.patch,
//! a key whose dedup entry names another write taken as no repeat, so a write under it with other params commits as a
//! new one (S-COMMIT-03: "the same key with a different action, params or principal is a typed conflict").
//! check = "commits_and_logs_hold_through_a_storm"
//! invariant = "a_repeat_gets_its_first_receipt"
//! covers = ["S-COMMIT-02", "S-COMMIT-03"] owner = "suite-commit-log"
//! route = "dst"
//!
//! While the run goes on, each judges, after each transition, the node's log of each actor that a commit or a restore
//! of that transition changed or may have (a run's transaction about to commit there, rolled back, its node's report
//! that it committed, or a restore: `Seen::changed`), read from that node as it serves it (`Seen::shown`,
//! `Unread::look_at`), not every log after every step. Each judges each such log from the first row no earlier look
//! judged in it, with what judging those left, when its rows go on from the rows judged before (`walk_goes_on`): they
//! overlap them, each byte for byte and none judged past their last, or start just past them, at a checkpoint at their
//! first, as a node serves its log once it took out the rows before its checkpoint (S-LOG-10). So a log the walk read
//! from position 0 is still read so past a trim, every key and record its commits before the trim held kept. Any other
//! log is judged again from its first row.
//! A log a look can't read, and every log of a node whose disk a fault changed where it lay,
//! is kept and read again at every later look, never skipped (unread.rs). At the run's end, after the quiet phase, each
//! judges every log a node serves, as a look after every step did before, and each still kept then breaks the judge
//! that kept it. A row that does not decode breaks it. A log changed with no commit or restore heard, by a restore
//! before its report or by a fault on its node's disk, is read at every look while that lasts (`Seen::changed`).
//!
//! Each says how much it judged, for the seed's report (`judged`, and `counted` beside it), each commit once however
//! many logs and looks showed it, by its actor and position.
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Sources};
use temper_ir::kinds::principal::Principal;
use temper_ir::kinds::record::{STAMP_NAMES, Stamp};
use temper_ir::values::{Name, OpaqueId, Time, Value};
use temper_kernel::claims::GrantedMove;
use temper_kernel::commit::{AskedOfASet, CommitKey, CommitRecord, Conditional, MoveReply, MoveRequest, WrittenRecord};
use temper_sim::Event;
use temper_step::interpret::reads_and_writes::ActionParts;

use super::invariant::{
    Broken, Heard, Invariant, Observed, Seen, Sees, Snapshot, SpecId, checkpoints_of, log_position, walk_goes_on,
};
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
    /// Each key a commit judged so far holds, with the position of the first that holds it.
    keys: BTreeMap<CommitKey, u64>,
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
    /// One look: the logs it reads, their commits handed to `judge` in order from the first no earlier look judged in
    /// each, each with what the commits before it left. While the run goes on, those are the logs a commit or a restore
    /// of this transition changed (`Seen::shown`), and each kept from an earlier look, read from their nodes now; at
    /// the run's end (`new` none), every log the snapshot holds, and each kept.
    fn look(
        &self,
        new: Option<&Seen<'_>>,
        seen: &dyn Sees,
        mut judge: impl FnMut(&InALog<'_>) -> Result<(), String>,
    ) -> Result<(), String> {
        let mut logs = self.logs.try_borrow_mut().map_err(|_| in_use())?;
        let no_look = |_| None;
        let read = match new {
            None => self.unread.look(seen, no_look)?,
            Some(new) => self.unread.look_at(new, seen, no_look)?,
        };
        for (node, actor, rows) in read {
            // What judging the rows walked left goes on only where it is the same as judging them up to the rows now,
            // none walked past them: a walk can't be taken back.
            let (judged, so_far) = logs.remove(&(node, actor.clone())).unwrap_or_default();
            let first = || rows.first().and_then(|(_, row)| CommitRecord::from_row(row).ok());
            let at = |(key, _): &(Vec<u8>, Vec<u8>)| log_position(key);
            let goes_on = walk_goes_on(
                (&judged, &rows[..]),
                (at, at),
                |walked, now| walked == now,
                || checkpoints_of(seen, (node, &actor), first().as_ref()),
            );
            let (start, mut so_far, again) = match goes_on {
                Some((kept, from)) if kept == judged.len() => (from, so_far, false),
                Some(_) | None => (0, SoFar::default(), true),
            };
            for (at, (_, row)) in rows.iter().enumerate().skip(start) {
                let commit = CommitRecord::from_row(row)
                    .map_err(|why| format!("{actor} on node {node}: row {at} does not decode: {why:?}"))?;
                if at == 0 && again {
                    so_far.from_the_start = commit.position == 0;
                }
                judge(&InALog {
                    node,
                    actor: &actor,
                    commit: &commit,
                    before: &so_far,
                })?;
                so_far.last_time = Some(commit.commit_time.clone());
                let imports = seen.app_of(&commit.bundle).is_some_and(|app| imports(app, &commit));
                for (place, record) in commit.written.iter().enumerate() {
                    // A record an import brought in was made when its import says: its created stamp, which
                    // `CommitTimeMovesOnlyForward` holds to what the import's caller sent.
                    let made = (imports && place == 0)
                        .then(|| time_stamp(record, Stamp::Created))
                        .flatten()
                        .unwrap_or_else(|| commit.commit_time.clone());
                    so_far
                        .written
                        .entry((record.record.clone(), record.id.clone()))
                        .or_insert(made);
                }
                so_far.keys.entry(commit.key.clone()).or_insert(commit.position);
            }
            logs.insert((node, actor), (rows.to_vec(), so_far));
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

/// An import's commit not yet held to what its ask carried: where it is, the record it brought in and its created and
/// updated stamps.
type Importing = (CommitAt, RecordAt, Option<Time>, Option<Time>);

/// What `CommitTimeMovesOnlyForward` has judged, each once.
#[derive(Debug, Default)]
struct TimesJudged {
    /// Each commit whose time was held to the one before it in its log.
    after_another: BTreeSet<CommitAt>,
    /// Each record a commit wrote, by that commit, whose stamps were held to its time.
    stamped: BTreeSet<(CommitAt, RecordAt)>,
    /// Each commit that wrote records under a bundle the storm did not load, whose stamps were not judged.
    unknown_bundle: BTreeSet<CommitAt>,
    /// How many of the client's finished asks it has read, from the first.
    heard: usize,
    /// What each finished ask of an import carried, by its actor and key: its first move time, the time it entered its
    /// status and its last move time.
    carried: BTreeMap<(String, String), (Value, Value, Value)>,
    /// Each import's commit not yet held to what its ask carried, by its actor and key: where it is, the record it
    /// brought in and its created and updated stamps.
    importing: BTreeMap<(String, String), Importing>,
    /// Each import's commit held to what its ask carried.
    imported: BTreeSet<CommitAt>,
}

impl Invariant for CommitTimeMovesOnlyForward {
    fn name(&self) -> &'static str {
        "commit_time_moves_only_forward"
    }
    fn covers(&self) -> &'static [SpecId] {
        &["S-COMMIT-01"]
    }
    fn saw(&self, new: &Seen<'_>, now: &Observed<'_>) -> Result<(), Broken> {
        self.look(Some(new), now)
    }
    fn check(&self, _seen: &Observed<'_>) -> Result<(), Broken> {
        Ok(())
    }
    fn at_the_end(&self, seen: &Snapshot) -> Result<(), Broken> {
        self.look(None, seen)?;
        let judged = self.judged.try_borrow().map_err(|_| self.broken(in_use()))?;
        if let Some(((actor, key), ((_, position), (set, id), ..))) = judged.importing.iter().next() {
            return Err(self.broken(format!(
                "{actor}: the import of {} {id:?} at {position} under the key {key:?}, which no ask the client finished \
                 carried",
                set.as_str()
            )));
        }
        drop(judged);
        self.walked.none_left().map_err(|what| self.broken(what))
    }
    fn counted(&self) -> Option<String> {
        let judged = self.judged.try_borrow().ok()?;
        Some(format!(
            "{} commits that wrote records under a bundle not loaded",
            judged.unknown_bundle.len()
        ))
    }
    fn judged(&self) -> Vec<(&'static str, u64)> {
        let Ok(judged) = self.judged.try_borrow() else {
            return vec![];
        };
        let count = |len: usize| u64::try_from(len).unwrap_or(u64::MAX);
        vec![
            (
                "commits held to the time of the one before",
                count(judged.after_another.len()),
            ),
            (
                "records' stamps held to their commit's time",
                count(judged.stamped.len()),
            ),
            (
                "imports' stamps held to the times their asks carried",
                count(judged.imported.len()),
            ),
        ]
    }
}

impl CommitTimeMovesOnlyForward {
    fn broken(&self, what: String) -> Broken {
        Broken {
            invariant: self.name(),
            what,
        }
    }

    fn look(&self, new: Option<&Seen<'_>>, seen: &dyn Sees) -> Result<(), Broken> {
        let mut judged = self.judged.try_borrow_mut().map_err(|_| self.broken(in_use()))?;
        self.walked
            .look(new, seen, |one| {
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
                let imports = imports(app, commit);
                for (place, record) in commit.written.iter().enumerate() {
                    if !declares(app, &record.record) {
                        continue;
                    }
                    let named = (record.record.clone(), record.id.clone());
                    if imports && place == 0 && !one.before.written.contains_key(&named) {
                        // An import's own record carries the times its caller sent, none after the commit's own:
                        // first move, then last, at or before the commit. Which times those were, its ask says.
                        let (created, updated) =
                            (time_stamp(record, Stamp::Created), time_stamp(record, Stamp::Updated));
                        let in_order = matches!((&created, &updated), (Some(created), Some(updated))
                            if created <= updated && *updated <= commit.commit_time);
                        if !in_order {
                            return Err(format!(
                                "{} on node {}: the import at {} at time {} ms wrote {} {:?} with created {created:?} \
                                 and updated {updated:?}",
                                one.actor,
                                one.node,
                                commit.position,
                                commit.commit_time.0.to_decimal(),
                                record.record.as_str(),
                                record.id
                            ));
                        }
                        if let CommitKey::Caller(key) = &commit.key {
                            judged
                                .importing
                                .entry((one.actor.to_owned(), key.clone()))
                                .or_insert_with(|| (at.clone(), named, created, updated));
                        }
                        continue;
                    }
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
            .map_err(|what| self.broken(what))?;
        // What each import's ask carried, from the asks finished since the last look, and each import's commit held to
        // it exactly: its created stamp the first move time it was sent, its updated stamp the last.
        let heard = seen.heard();
        for one in heard.get(judged.heard..).unwrap_or_default() {
            let Some(asked) = request_of(&one.body) else {
                continue;
            };
            let input = |name: &str| {
                asked
                    .input
                    .iter()
                    .find(|(field, _)| field == name)
                    .map(|(_, value)| value.clone())
            };
            if let (Some(first), Some(entered), Some(last)) =
                (input(IMPORT_FIRST_AT), input(IMPORT_ENTERED_AT), input(IMPORT_LAST_AT))
            {
                judged
                    .carried
                    .insert((one.actor.clone(), asked.key), (first, entered, last));
            }
        }
        judged.heard = heard.len();
        let held: Vec<(String, String)> = judged
            .importing
            .keys()
            .filter(|at| judged.carried.contains_key(*at))
            .cloned()
            .collect();
        for at in held {
            let (Some((commit, (set, id), created, updated)), Some((first, entered, last))) =
                (judged.importing.remove(&at), judged.carried.get(&at).cloned())
            else {
                continue;
            };
            let carried = |stamp: &Option<Time>, sent: &Value| matches!((stamp, sent_time(sent)), (Some(stamp), Some(sent)) if *stamp == sent);
            // Its status was entered between its first move and its last (the stamps' own order, and the last at or
            // before the commit's time, held when the log showed the commit).
            let entered_between = matches!((sent_time(&entered), &created, &updated), (Some(entered), Some(created), Some(updated))
                if *created <= entered && entered <= *updated);
            if !carried(&created, &first) || !carried(&updated, &last) || !entered_between {
                return Err(self.broken(format!(
                    "{}: the import at {} under the key {:?} brought in {} {id:?} with created {created:?} and updated \
                     {updated:?}, where its ask carried first move {first:?}, entry {entered:?} and last move {last:?}",
                    at.0,
                    commit.1,
                    at.1,
                    set.as_str()
                )));
            }
            judged.imported.insert(commit);
        }
        Ok(())
    }
}

/// The inputs an import action carries its record's first and last move times in (S-EVOLVE-05), as the one loader
/// requires every import action to declare them.
/// A time as an ask's body carried it: a request's JSON holds a time as its number of milliseconds, which reads back as
/// a whole number before its schema types it.
fn sent_time(sent: &Value) -> Option<Time> {
    match sent {
        Value::Time(time) => Some(time.clone()),
        Value::Int(millis) => Some(Time(millis.clone())),
        _ => None,
    }
}

const IMPORT_FIRST_AT: &str = "first_at";
const IMPORT_LAST_AT: &str = "last_at";
const IMPORT_ENTERED_AT: &str = "entered_at";

/// The commit's action is its record's import action, by the bundle it ran under.
fn imports(app: &App, commit: &CommitRecord) -> bool {
    let own = commit.written.first();
    app.actions.iter().any(|action| {
        action.name == commit.action
            && own.is_some_and(|own| own.record == action.record)
            && matches!(action.sources, Sources::Imported)
    })
}

/// The time a record a commit wrote holds as this stamp, if it holds one.
fn time_stamp(record: &WrittenRecord, which: Stamp) -> Option<Time> {
    let name = which.name();
    record.fields.iter().find_map(|(field, value)| match value {
        Value::Time(time) if *field == name => Some(time.clone()),
        _ => None,
    })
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
        &["S-COMMIT-04"]
    }
    fn saw(&self, new: &Seen<'_>, now: &Observed<'_>) -> Result<(), Broken> {
        self.look(Some(new), now)
    }
    fn check(&self, _seen: &Observed<'_>) -> Result<(), Broken> {
        Ok(())
    }
    fn at_the_end(&self, seen: &Snapshot) -> Result<(), Broken> {
        self.look(None, seen)?;
        self.walked.none_left().map_err(|what| self.broken(what))
    }
    fn judged(&self) -> Vec<(&'static str, u64)> {
        let Ok(judged) = self.judged.try_borrow() else {
            return vec![];
        };
        vec![
            ("records begun", u64::try_from(judged.begun.len()).unwrap_or(u64::MAX)),
            (
                "moves under an initial action held to an absent record",
                u64::try_from(judged.initial.len()).unwrap_or(u64::MAX),
            ),
        ]
    }
    fn counted(&self) -> Option<String> {
        let judged = self.judged.try_borrow().ok()?;
        Some(format!(
            "{} commits under a bundle not loaded",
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

    fn look(&self, new: Option<&Seen<'_>>, seen: &dyn Sees) -> Result<(), Broken> {
        let mut judged = self.judged.try_borrow_mut().map_err(|_| self.broken(in_use()))?;
        self.walked
            .look(new, seen, |one| {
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
                        if own
                            && action
                                .is_some_and(|action| matches!(action.sources, Sources::Absent | Sources::Imported))
                        {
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
                        (own && matches!(
                            action.sources,
                            Sources::Absent | Sources::Imported | Sources::Opening(_)
                        )) || spawns(action, &record.record)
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
                    if own && action.is_some_and(|action| matches!(action.sources, Sources::Absent | Sources::Imported))
                    {
                        judged.initial.insert(at.clone());
                    }
                }
                Ok(())
            })
            .map_err(|what| self.broken(what))
    }
}

/// A key commits once, and every repeat of a write under it gets that write's first receipt (S-COMMIT-03): see the
/// file's head.
#[derive(Debug, Default)]
pub struct ARepeatGetsItsFirstReceipt {
    walked: LogWalk,
    judged: RefCell<RepeatsJudged>,
}

/// A caller's write, as S-COMMIT-03 compares a repeat with it: its action, by its record type and name, the record it
/// moves, its principal and its input as asked: the input the authorizer says it was asked (`MoveRequest::asked`), each
/// person it names by subject in an input not typed `User` standing as their id, or the input where it says none.
#[derive(Clone, Debug, PartialEq)]
struct KeyedWrite {
    set: Name,
    action: Name,
    record: OpaqueId,
    principal: Principal,
    input: Vec<(String, temper_ir::values::Value)>,
}

/// A receipt the client heard, by its actor, the key its write was sent under and the position it names.
type ReceiptAt = (String, String, u64);

/// What `ARepeatGetsItsFirstReceipt` has judged, and what it holds for later looks.
#[derive(Debug, Default)]
struct RepeatsJudged {
    /// How many of the client's finished asks it has read, from the first.
    heard: usize,
    /// Each commit whose key was held to no earlier commit of its log.
    keys: BTreeSet<CommitAt>,
    /// The first receipt heard under each key on each actor, by the position it names and the write it was for.
    first: BTreeMap<(String, String), (u64, KeyedWrite)>,
    /// Each receipt after the first under its key on its actor, held to that first one.
    repeats: usize,
    /// Each ask of another write under a key whose first receipt it holds, answered with no receipt of its own: a key's
    /// reuse, which S-COMMIT-03 answers with a typed conflict, held to no second receipt.
    reuses: usize,
    /// Each commit a log a look read holds under a caller's key, by its actor, key and position: what it was the write
    /// of, its own record (the one it writes first) by its type and id.
    commits: BTreeMap<ReceiptAt, (Name, Principal, Option<RecordAt>)>,
    /// Each receipt not yet held to the commit it names, with the write it was for.
    waiting: BTreeMap<ReceiptAt, KeyedWrite>,
    /// Each receipt held to the commit it names.
    matched: BTreeSet<ReceiptAt>,
}

impl Invariant for ARepeatGetsItsFirstReceipt {
    fn name(&self) -> &'static str {
        "a_repeat_gets_its_first_receipt"
    }
    fn covers(&self) -> &'static [SpecId] {
        &["S-COMMIT-02", "S-COMMIT-03"]
    }
    fn saw(&self, new: &Seen<'_>, now: &Observed<'_>) -> Result<(), Broken> {
        self.look(Some(new), now)
    }
    fn check(&self, _seen: &Observed<'_>) -> Result<(), Broken> {
        Ok(())
    }
    fn at_the_end(&self, seen: &Snapshot) -> Result<(), Broken> {
        self.look(None, seen)?;
        self.walked.none_left().map_err(|what| self.broken(what))
    }
    fn judged(&self) -> Vec<(&'static str, u64)> {
        let Ok(judged) = self.judged.try_borrow() else {
            return vec![];
        };
        vec![
            (
                "commits' keys held to their logs",
                u64::try_from(judged.keys.len()).unwrap_or(u64::MAX),
            ),
            (
                "repeats held to their key's first receipt",
                u64::try_from(judged.repeats).unwrap_or(u64::MAX),
            ),
            (
                "key reuses by another write held to no receipt of their own",
                u64::try_from(judged.reuses).unwrap_or(u64::MAX),
            ),
            (
                "receipts held to the commit they name",
                u64::try_from(judged.matched.len()).unwrap_or(u64::MAX),
            ),
        ]
    }
    fn counted(&self) -> Option<String> {
        let judged = self.judged.try_borrow().ok()?;
        Some(format!("{} receipts whose commit no look read", judged.waiting.len()))
    }
}

impl ARepeatGetsItsFirstReceipt {
    fn broken(&self, what: String) -> Broken {
        Broken {
            invariant: self.name(),
            what,
        }
    }

    fn look(&self, new: Option<&Seen<'_>>, seen: &dyn Sees) -> Result<(), Broken> {
        let mut judged = self.judged.try_borrow_mut().map_err(|_| self.broken(in_use()))?;
        // Each log: no key in two of its commits, and what each commit under a caller's key was the write of.
        self.walked
            .look(new, seen, |one| {
                let commit = one.commit;
                if let Some(earlier) = one.before.keys.get(&commit.key) {
                    return Err(format!(
                        "{} on node {}: its log holds the key {:?} at {earlier} and at {}",
                        one.actor, one.node, commit.key, commit.position
                    ));
                }
                judged.keys.insert((one.actor.to_owned(), commit.position));
                if let CommitKey::Caller(key) = &commit.key {
                    let own = commit.written.first().map(|own| (own.record.clone(), own.id.clone()));
                    judged
                        .commits
                        .entry((one.actor.to_owned(), key.clone(), commit.position))
                        .or_insert_with(|| (commit.action.clone(), commit.principal.clone(), own));
                }
                Ok(())
            })
            .map_err(|what| self.broken(what))?;
        // Each receipt heard since the last look: one position for one write under its key, its first's.
        let heard = seen.heard();
        for one in heard.get(judged.heard..).unwrap_or_default() {
            let Some((position, write, key)) = receipt_of(one) else {
                // Another write under a key whose first receipt this holds, answered: told no receipt, as S-COMMIT-03's
                // typed conflict tells none.
                if a_reuse_of(one, &judged.first) {
                    judged.reuses = judged.reuses.saturating_add(1);
                }
                continue;
            };
            let under = (one.actor.clone(), key.clone());
            match judged.first.get(&under) {
                None => {
                    judged.first.insert(under, (position, write.clone()));
                }
                Some((first, written)) if *first == position && *written == write => {
                    judged.repeats = judged.repeats.saturating_add(1);
                }
                Some((first, written)) => {
                    return Err(self.broken(format!(
                        "under the key {key:?} on {}, a receipt at {first} for {written:?}, and one at {position} for \
                         {write:?}",
                        one.actor
                    )));
                }
            }
            judged.waiting.insert((one.actor.clone(), key, position), write);
        }
        judged.heard = heard.len();
        // Each receipt whose commit a log has shown: that commit is its write's, by its action, principal and record.
        let shown: Vec<ReceiptAt> = judged
            .waiting
            .keys()
            .filter(|at| judged.commits.contains_key(*at))
            .cloned()
            .collect();
        for at in shown {
            let (Some(write), Some((action, principal, own))) = (judged.waiting.remove(&at), judged.commits.get(&at))
            else {
                continue;
            };
            let its_own = own
                .as_ref()
                .is_none_or(|(set, record)| *set == write.set && *record == write.record);
            if *action != write.action || *principal != write.principal || !its_own {
                return Err(self.broken(format!(
                    "{}: a receipt at {} under the key {:?} for {write:?}, where the commit there under that key is \
                     {} by {principal:?}, of {own:?}",
                    at.0,
                    at.2,
                    at.1,
                    action.as_str()
                )));
            }
            judged.matched.insert(at);
        }
        Ok(())
    }
}

/// The receipt this ask heard, if it asked a caller's write and was told it committed: the position it names, the
/// write and its key.
fn receipt_of(heard: &Heard) -> Option<(u64, KeyedWrite, String)> {
    let asked = request_of(&heard.body)?;
    let Some(Event::Answered { reply, .. }) = heard.ended.as_ref() else {
        return None;
    };
    let position = match MoveReply::from_bytes(reply).ok()? {
        MoveReply::Applied { position } | MoveReply::Replayed { position } => position,
        MoveReply::Refused { .. } | MoveReply::BeforeItsKey { .. } => return None,
    };
    let write = KeyedWrite {
        set: asked.set,
        action: asked.action,
        record: asked.record,
        principal: asked.principal,
        input: asked.asked.unwrap_or(asked.input),
    };
    Some((position, write, asked.key))
}

/// Whether this ask was answered, and is another write than the first receipt under its key on its actor was for.
fn a_reuse_of(one: &Heard, first: &BTreeMap<(String, String), (u64, KeyedWrite)>) -> bool {
    if !matches!(one.ended, Some(Event::Answered { .. })) {
        return false;
    }
    let Some(asked) = request_of(&one.body) else {
        return false;
    };
    let write = KeyedWrite {
        set: asked.set,
        action: asked.action,
        record: asked.record,
        principal: asked.principal,
        input: asked.asked.unwrap_or(asked.input),
    };
    first
        .get(&(one.actor.clone(), asked.key))
        .is_some_and(|(_, written)| *written != write)
}

/// The caller's move this body asks, in each of the kernel's forms for one: as it came, under a condition, with the
/// grants of its claims, or asked of its record's set.
fn request_of(body: &[u8]) -> Option<MoveRequest> {
    if let Ok(asked) = MoveRequest::from_bytes(body) {
        return Some(asked);
    }
    if let Ok(asked) = Conditional::from_bytes(body) {
        return Some(asked.request);
    }
    if let Ok(asked) = GrantedMove::from_bytes(body) {
        return Some(asked.request);
    }
    AskedOfASet::from_bytes(body)
        .ok()
        .and_then(|asked| request_of(&asked.asked))
}

/// The bundle declares a record type of this name.
fn declares(app: &App, record: &Name) -> bool {
    app.records.iter().any(|declared| declared.name == *record)
}

/// This action spawns a record of this type in its move's entity group, by what the one step reads of it.
fn spawns(action: &Action, record: &Name) -> bool {
    ActionParts::of(action)
        .spawns
        .iter()
        .any(|(spawned, _)| spawned == record)
}

/// What a borrow of a judge's state says when another look already holds it.
fn in_use() -> String {
    "this check's state is already in use by another look".to_owned()
}
