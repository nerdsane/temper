//! A read's answer holds what its record's log gives at the position it names, written for S-LOG-03: "Every snapshot,
//! projection, index ... and cache names, for each actor it holds, the position in that actor's log it reflects and holds
//! exactly what applying that log up to that position gives".
//!
//! It names S-LOG-03 in `covers()` on v2-dst-claims's plant
//! (plants/S-LOG-03/a-read-names-the-position-before-its-last), a record read that names the position before its log's
//! last, so a read of a record the last commit wrote shows that commit's fields under a position whose log holds the
//! record as an earlier commit left it. That plant is not SPEC's own defect, which the storm can't reach (below).
//! check = "commits_and_logs_hold_through_a_storm"
//! invariant = "a_read_holds_its_log_at_its_position"
//! covers = ["S-LOG-03"] owner = "suite-commit-log"
//! route = "dst"
//!
//! Of each record read the client heard answered (`ReadRequest`, its shell's ask of the record's actor): one found at a
//! position holds, in each field it shows, what the last commit at or before that position that wrote the record left in
//! that field, and some commit there wrote it; one absent at a position has no commit at or before it that wrote the
//! record. A record's fields as a commit wrote them are all its fields (`WrittenRecord`), so no fold is computed here: a
//! later commit that writes the record replaces what an earlier one left. A read shows only the fields its caller may
//! read, so a field the answer leaves out is not judged.
//!
//! A field that commit left out, the record untouched since a deploy that declared it, shows its declared start under
//! the bundle the read ran under (S-EVOLVE-02), which the read's reply names (`bundle_named`): it holds that start
//! there exactly, and a read that names no bundle, or one the run never loaded, holds none. (Focus, a Forum post
//! and a Forum post, for t-v2-index-copies-default-at-read: this judge held every shown field to the last commit,
//! and broke on a correct read of such a record.)
//!
//! A read is judged when it is answered, not later: at the look after the step its client heard it answered, against
//! each node's log of its actor up to the read's position, and compared across the nodes that hold that range. A record
//! actor's log starts at its one checkpoint once that checkpoint has taken out the commits before it (S-LOG-10), so the
//! judge keeps what the looks saw of each log: as each look reads the logs its transition changed (`Seen`,
//! `Unread::look_at`), decoded through what the run's looks decoded of them before (`Sees::commits_of`), so only the
//! rows new since are decoded, the rows a checkpoint took out of a node's log since the last look that read it are kept
//! behind it, each linked to the row after it by its chain head (S-LOG-07). A node holds the range when its log now,
//! with the rows kept behind it, runs from 0 to the read's position with no gap; the read is held to the last commit
//! there that wrote its record. The nodes that hold it show the same row at the read's position, whose chain head
//! names all before it; logs that differ there (a replaced holder's tail not yet dropped), or that no node shows that
//! far, leave the answer for a later look, and at the run's end the bucket's rows decide it, as temperd's own reader
//! rebuilds them (`Snapshot::rebuilt`), with the rows kept behind them. A read whose log every node shows starting past
//! its position, with nothing kept behind it that reaches back to 0, is tried no more until then, since a log only
//! moves forward. Nothing here reads a checkpoint's fold: what the judge holds a read to is what the logs' own rows
//! said, as the looks saw them.
//!
//! An answer no look could hold to a log by then is counted, as 'reads not judged: N', and one or more breaks this at
//! the run's end: a read left unjudged is a gap in what S-LOG-03 holds, never a pass. Rows a checkpoint took out before
//! any look read them (a handler held the log's database open at every look between) leave such a gap, and are
//! counted so. (Focus, a Forum post and the 30 Nov ruling (b) on release 2's gate, for
//! t-v2-judge-decodes-only-new-rows: once record actors wrote checkpoints, at 261d728943, every record actor's log came to start
//! past 0, and this judge, which held a read only to a log from 0, kept each such read waiting for good, copied and
//! decoded its log from 0 again at every look, and passed it uncounted at the end: every_cap_holds_under_small_caps
//! seed 69 went from 780 s to past 2400 s.)
//!
//! What it doesn't judge, of S-LOG-03: a history's or a list's answer, an index actor's rows (S-READ-04), a view over
//! several actors, a read that names a minimum position (the kernel's `ReadRequest` names none yet), a record not yet
//! converted after a deploy (the storm deploys one version), a view that keeps serving its last complete positions while
//! a rebuild fails, and that each position only moves forward. SPEC's planted defects (a projection row with no position
//! guard, and a view over several actors under one position) need a delete and a minimum-position read, which the storm
//! has neither of.
//!
//! It says how much it judged, for the seed's report (`judged`, and `counted` beside it).
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use temper_ir::values::{Name, OpaqueId, Value};
use temper_kernel::chain::chain_head;
use temper_kernel::commit::CommitRecord;
use temper_kernel::commit::index::is_index_actor;
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::outcome::{ReadOutcome, ReadRequest, bundle_named};
use temper_kernel::scope::mint_running;

use super::invariant::{
    Broken, CommitsOf, Heard, Invariant, Observed, RowsRead, Seen, Sees, Snapshot, SpecId, commits_of,
};
use super::unread::Unread;

/// One row of a log, a key and a value, as `temper_kernel::Row` is, spelled out: checks/dst-guards reads a type the end
/// look holds by its last name, and inv_policy.rs has a `Row` of its own.
type KeptRow = (Vec<u8>, Vec<u8>);

#[derive(Debug, Default)]
pub struct AReadHoldsItsLogAtItsPosition {
    judged: RefCell<ReadsJudged>,
    /// The logs each look's transition changed, and each an earlier look could not read, read as `Unread` reads them.
    unread: Unread,
    /// What the looks saw of each node's log of each actor, by the node and the actor.
    logs: RefCell<BTreeMap<(u64, String), SeenLog>>,
}

/// What a read was answered: its record found, with the fields it shows, or absent.
#[derive(Clone, Debug)]
enum ReadSaid {
    Found(BTreeMap<Name, Value>),
    Absent,
}

/// One record read the client heard answered at a position of its actor's log.
#[derive(Clone, Debug)]
struct AnsweredRead {
    actor: String,
    record: Name,
    id: OpaqueId,
    position: u64,
    answer: ReadSaid,
    /// The bundle its reply says it was read under, if it says one.
    bundle: Option<String>,
}

/// What `AReadHoldsItsLogAtItsPosition` has judged, and the reads it holds for a later look.
#[derive(Debug, Default)]
struct ReadsJudged {
    /// How many of the client's finished asks it has read, from the first.
    heard: usize,
    /// Each read no look could hold to its log yet, while some node may still show that log: tried again at each look.
    waiting: Vec<AnsweredRead>,
    /// Each read whose log no node shows that far back any more: every node that shows its actor's log shows it starting
    /// past the read's position, with nothing kept behind it back to 0, and a log only moves forward, so no later look's
    /// nodes can hold it. Tried once more, against the bucket's rows, at the run's end.
    passed: Vec<AnsweredRead>,
    /// Each read found, held to its log.
    found: usize,
    /// Each read absent, held to its log.
    absent: usize,
}

/// What the looks saw of one node's log of one actor: its rows and their commits as the last look that read it showed
/// them, and the rows a checkpoint took out of it since looks read them, kept behind it in order, each linked to the
/// one after it by its chain head (`links`). A run of kept rows that does not link to the next is let go, so what is
/// behind is one history, whatever restores or replaced holders came between.
#[derive(Debug, Default)]
struct SeenLog {
    last: Option<(RowsRead, Rc<Vec<CommitRecord>>)>,
    behind: Vec<(KeptRow, CommitRecord)>,
}

impl SeenLog {
    /// What a look read of this log now: each row of the last read, before the first row now, was taken out by a
    /// checkpoint since, and goes behind. A log read empty keeps the last one read.
    fn read(&mut self, rows: RowsRead, commits: Rc<Vec<CommitRecord>>) {
        let Some(first) = commits.first().map(|commit| commit.position) else {
            return;
        };
        if let Some((was_rows, was)) = &self.last {
            let taken: Vec<(KeptRow, CommitRecord)> = was_rows
                .iter()
                .zip(was.iter())
                .filter(|(_, commit)| commit.position < first)
                .map(|(row, commit)| (row.clone(), commit.clone()))
                .collect();
            if let Some((_, next)) = taken.first() {
                let joins = self
                    .behind
                    .last()
                    .is_some_and(|(row, commit)| links((row, commit), next));
                if !joins {
                    self.behind.clear();
                }
                self.behind.extend(taken);
            }
        }
        self.last = Some((rows, commits));
    }
}

/// Whether this row and its commit come just before `next` in one log: at the position before it, with the chain head
/// `next` names as the one before it (S-LOG-07).
fn links((row, commit): (&KeptRow, &CommitRecord), next: &CommitRecord) -> bool {
    commit.position.checked_add(1) == Some(next.position)
        && chain_head(&commit.previous_hash, &row.1) == next.previous_hash
}

impl Invariant for AReadHoldsItsLogAtItsPosition {
    fn name(&self) -> &'static str {
        "a_read_holds_its_log_at_its_position"
    }
    fn covers(&self) -> &'static [SpecId] {
        &["S-LOG-03"]
    }
    /// Each log this transition changed, read now, and what a checkpoint took out of it since the last look that read
    /// it kept behind it.
    fn saw(&self, new: &Seen<'_>, now: &Observed<'_>) -> Result<(), Broken> {
        let read = self
            .unread
            .look_at(new, now, |_| None)
            .map_err(|what| self.broken(what))?;
        self.keep(now, read)
    }
    fn check(&self, seen: &Observed<'_>) -> Result<(), Broken> {
        self.look(seen)
    }
    /// Every log each node has a place for, read once more, then the run's last look, and then each read still waiting,
    /// and each whose log no node showed that far back, held to the bucket's rows, as temperd's own reader rebuilt them
    /// when the end look's snapshot was taken, with the rows the looks kept behind them; a read none of them could hold
    /// breaks it (`counted` says how many).
    fn at_the_end(&self, seen: &Snapshot) -> Result<(), Broken> {
        let read = self.unread.look(seen, |_| None).map_err(|what| self.broken(what))?;
        self.keep(seen, read)?;
        self.look(seen)?;
        let mut judged = self.judged.try_borrow_mut().map_err(|_| self.broken(in_use()))?;
        let logs = self.logs.try_borrow().map_err(|_| self.broken(in_use()))?;
        let mut left = core::mem::take(&mut judged.waiting);
        left.append(&mut judged.passed);
        for read in left {
            let rows = seen
                .rebuilt(&read.actor)
                .map_err(|why| self.broken(format!("{}: the bucket's files do not rebuild: {why}", read.actor)))?
                .unwrap_or_default();
            let log: Vec<KeptRow> = rows
                .into_iter()
                .filter(|(key, _)| key.starts_with(LOG_PREFIX))
                .collect();
            let commits = commits_of(None, 0, &read.actor, &log);
            let rows: RowsRead = Rc::new(log);
            let behind = logs
                .iter()
                .filter(|((_, actor), _)| *actor == read.actor)
                .map(|(_, log)| log.behind.as_slice());
            let none: &[(KeptRow, CommitRecord)] = &[];
            let mut shows = vec![];
            for behind in core::iter::once(none).chain(behind) {
                let store = shown(&read, (&rows, &commits), behind).map_err(|what| self.broken(what))?;
                if let Store::Shows(one) = store {
                    shows.push(one);
                    break;
                }
            }
            match verdict(&shows) {
                Some(last) => self.hold(seen, &read, last, &mut judged)?,
                None => judged.waiting.push(read),
            }
        }
        match judged.waiting.first() {
            Some(read) => Err(self.broken(format!(
                "reads not judged: {}, the first of them of {} {:?} on {} at position {}: no node's log and not the \
                 bucket's, with the rows the looks kept behind them, held its actor's log from 0 to that position",
                judged.waiting.len(),
                read.record.as_str(),
                read.id,
                read.actor,
                read.position
            ))),
            None => Ok(()),
        }
    }
    fn judged(&self) -> Vec<(&'static str, u64)> {
        let Ok(judged) = self.judged.try_borrow() else {
            return vec![];
        };
        vec![
            (
                "reads found held to their log at the position they name",
                u64::try_from(judged.found).unwrap_or(u64::MAX),
            ),
            (
                "reads absent held to their log at the position they name",
                u64::try_from(judged.absent).unwrap_or(u64::MAX),
            ),
        ]
    }
    fn counted(&self) -> Option<String> {
        let judged = self.judged.try_borrow().ok()?;
        let left = judged.waiting.len().saturating_add(judged.passed.len());
        Some(format!("reads not judged: {left}"))
    }
}

impl AReadHoldsItsLogAtItsPosition {
    fn broken(&self, what: String) -> Broken {
        Broken {
            invariant: self.name(),
            what,
        }
    }

    /// Each log a look read, decoded through what the run's looks decoded of it before, kept as the looks saw it
    /// (`SeenLog::read`): but an app's index's, which no record read is asked of (S-READ-04 is not judged here).
    fn keep(&self, seen: &dyn Sees, read: Vec<(u64, String, RowsRead)>) -> Result<(), Broken> {
        let mut logs = self.logs.try_borrow_mut().map_err(|_| self.broken(in_use()))?;
        for (node, actor, rows) in read {
            if is_index_actor(mint_running(&actor).ok().as_ref()) {
                continue;
            }
            let (commits, _) = seen.commits_of(node, &actor, &rows);
            logs.entry((node, actor)).or_default().read(rows, commits);
        }
        Ok(())
    }

    /// One look: each read heard since the last, judged now, at the look after the step it was answered, and each still
    /// waiting, held to its log where the nodes that hold it that far show it alike.
    fn look(&self, seen: &dyn Sees) -> Result<(), Broken> {
        let mut judged = self.judged.try_borrow_mut().map_err(|_| self.broken(in_use()))?;
        let heard = seen.heard();
        let new: Vec<AnsweredRead> = heard
            .get(judged.heard..)
            .unwrap_or_default()
            .iter()
            .filter_map(read_of)
            .collect();
        judged.heard = heard.len();
        let mut waiting = core::mem::take(&mut judged.waiting);
        waiting.extend(new);
        for read in waiting {
            let (shows, past) = self.served_to(seen, &read)?;
            match verdict(&shows) {
                Some(last) => self.hold(seen, &read, last, &mut judged)?,
                None if past => judged.passed.push(read),
                None => judged.waiting.push(read),
            }
        }
        Ok(())
    }

    /// What each node that serves this read's actor's log now shows of it up to the read's position, with the rows the
    /// looks kept behind it (`shown`); and whether no node shows it that far back and some node shows it starting past
    /// the read's position.
    fn served_to(&self, seen: &dyn Sees, read: &AnsweredRead) -> Result<(Vec<Shows>, bool), Broken> {
        let logs = self.logs.try_borrow().map_err(|_| self.broken(in_use()))?;
        let (mut shows, mut past, mut short) = (vec![], false, false);
        for node in seen.nodes() {
            let Ok(Some(rows)) = seen.log_rows(node, &read.actor) else {
                continue;
            };
            let commits = seen.commits_of(node, &read.actor, &rows);
            let behind = logs
                .get(&(node, read.actor.clone()))
                .map_or(&[][..], |seen| seen.behind.as_slice());
            match shown(read, (&rows, &commits), behind).map_err(|what| self.broken(what))? {
                Store::Shows(one) => shows.push(one),
                Store::Past => past = true,
                Store::Short => short = true,
            }
        }
        Ok((shows, past && !short))
    }

    /// This read's answer, against the last write of its record at or before its position: found, it shows what that
    /// write left in each field it shows, and in each that write left out, that field's declared start under the bundle
    /// the read names; absent, there is none.
    fn hold(
        &self,
        seen: &dyn Sees,
        read: &AnsweredRead,
        last: Written,
        judged: &mut ReadsJudged,
    ) -> Result<(), Broken> {
        let what = |said: String| {
            self.broken(format!(
                "{}: a read of {} {:?} at position {} {said}",
                read.actor,
                read.record.as_str(),
                read.id,
                read.position
            ))
        };
        match (&read.answer, last) {
            (ReadSaid::Found(_), Written::Never) => Err(what(
                "found it, and no commit of its log up to there wrote it".to_owned(),
            )),
            (ReadSaid::Found(shown), Written::At(at, fields)) => {
                for (field, value) in shown {
                    let Some(left) = fields.get(field) else {
                        let start = declared_start(seen, read, field);
                        if start != Some(value) {
                            return Err(what(format!(
                                "shows {} as {value:?}, and the commit at {at}, the last there to write it, left it out, \
                                 whose declared start under the bundle the read names ({:?}) is {start:?}",
                                field.as_str(),
                                read.bundle
                            )));
                        }
                        continue;
                    };
                    if left != value {
                        return Err(what(format!(
                            "shows {} as {value:?}, and the commit at {at}, the last there to write it, left {left:?}",
                            field.as_str()
                        )));
                    }
                }
                judged.found = judged.found.saturating_add(1);
                Ok(())
            }
            (ReadSaid::Absent, Written::At(at, _)) => {
                Err(what(format!("found it absent, and the commit at {at} wrote it")))
            }
            (ReadSaid::Absent, Written::Never) => {
                judged.absent = judged.absent.saturating_add(1);
                Ok(())
            }
        }
    }
}

/// The last write of a read's record at or before its position, as a store's log holds it: by the commit at this
/// position, with the fields it wrote, or none.
#[derive(Clone, Debug)]
enum Written {
    At(u64, BTreeMap<Name, Value>),
    Never,
}

/// What one store's log, from 0 to a read's position, holds for it: its row at the read's position, whose chain head
/// names every row before it, and the last write of the read's record there.
struct Shows {
    row: Vec<u8>,
    written: Written,
}

/// What one store shows of a read's actor's log from 0 up to the read's position.
enum Store {
    /// Its log from 0 to there, the rows kept behind it among them.
    Shows(Shows),
    /// Its log starts past the read's position, and nothing kept behind it reaches back to 0 and on to it: a checkpoint
    /// took out the commits the read is held to before a look saw them.
    Past,
    /// Not that far yet, or not each row at its own position, or starting past 0 with nothing kept behind it that links
    /// to its first row.
    Short,
}

/// The one write of the read's record that the stores which show its log from 0 to its position agree on, all showing
/// the same row there; `None` where none shows it, or they differ (a replaced holder's tail not yet dropped).
fn verdict(shows: &[Shows]) -> Option<Written> {
    let first = shows.first()?;
    shows
        .iter()
        .all(|one| one.row == first.row)
        .then(|| first.written.clone())
}

/// What a store's log now, these rows and their commits as `commits_of` decoded them, with these rows kept behind it,
/// shows of the read's actor's log from 0 to the read's position ([`Store`]); a row there that does not decode is
/// `Err`. The rows behind count only from 0, each at its own position, and only where they reach the read's position
/// or run on to the log's first row, linked to it (`links`).
fn shown(
    read: &AnsweredRead,
    (rows, (commits, failed)): (&RowsRead, &CommitsOf),
    behind: &[(KeptRow, CommitRecord)],
) -> Result<Store, String> {
    let first = match (commits.first(), failed) {
        (Some(commit), _) => commit.position,
        (None, Some((at, why))) => return Err(format!("{}: row {at} does not decode: {why:?}", read.actor)),
        (None, None) => return Ok(Store::Short),
    };
    // The rows kept behind count only as a run from 0, each at its own position.
    let from_0 = || (0_u64..).zip(behind).all(|(at, (_, commit))| commit.position == at) && !behind.is_empty();
    let Some(after) = read.position.checked_sub(first) else {
        // The read's position is behind the log's first row: only rows kept behind it can show it.
        let upto = usize::try_from(read.position).ok().and_then(|at| at.checked_add(1));
        let Some(kept) = upto.and_then(|upto| behind.get(..upto)).filter(|_| from_0()) else {
            return Ok(Store::Past);
        };
        let Some((row, _)) = kept.last() else {
            return Ok(Store::Past);
        };
        let written = kept.iter().rev().find_map(|(_, commit)| written_by(read, commit));
        return Ok(Store::Shows(Shows {
            row: row.1.clone(),
            written: written.unwrap_or(Written::Never),
        }));
    };
    let Some((at, upto)) = usize::try_from(after)
        .ok()
        .and_then(|at| Some((at, at.checked_add(1)?)))
    else {
        return Ok(Store::Short);
    };
    if upto > commits.len() {
        return match failed {
            Some((bad, why)) if *bad < upto => Err(format!("{}: row {bad} does not decode: {why:?}", read.actor)),
            Some(_) | None => Ok(Store::Short),
        };
    }
    let mut positions = (first..).zip(commits.iter().take(upto));
    if !positions.all(|(at, commit)| commit.position == at) {
        return Ok(Store::Short);
    }
    let (Some(row), Some(live)) = (rows.get(at), commits.get(..upto)) else {
        return Ok(Store::Short);
    };
    let written = live.iter().rev().find_map(|commit| written_by(read, commit));
    let written = match written {
        Some(written) => written,
        None if first == 0 => Written::Never,
        None => {
            let joins = from_0()
                && behind
                    .last()
                    .zip(commits.first())
                    .is_some_and(|((row, commit), next)| links((row, commit), next));
            if !joins {
                return Ok(Store::Short);
            }
            let kept = behind.iter().rev().find_map(|(_, commit)| written_by(read, commit));
            kept.unwrap_or(Written::Never)
        }
    };
    Ok(Store::Shows(Shows {
        row: row.1.clone(),
        written,
    }))
}

/// The read's record as this commit wrote it, if it wrote it.
fn written_by(read: &AnsweredRead, commit: &CommitRecord) -> Option<Written> {
    let written = commit
        .written
        .iter()
        .find(|written| written.record == read.record && written.id == read.id)?;
    Some(Written::At(commit.position, written.fields.clone()))
}

/// This field's declared start in the read's record type, under the bundle the read's reply names, if it names one the
/// run loaded and that bundle declares one.
fn declared_start<'s>(seen: &'s dyn Sees, read: &AnsweredRead, field: &Name) -> Option<&'s Value> {
    let app = seen.app_of(read.bundle.as_deref()?)?;
    let record = app.record(&read.record)?;
    let declared = record.fields.iter().find(|declared| declared.name == *field)?;
    declared.initial.as_ref()
}

/// The record read this ask made, if it was one and its answer named a position: found, or absent there.
fn read_of(heard: &Heard) -> Option<AnsweredRead> {
    let asked = ReadRequest::from_bytes(&heard.body).ok()?;
    let ended = heard.ended.as_ref()?;
    let bundle = ended.call_ended().and_then(|(_, ended)| bundle_named(ended));
    let (answer, reflects) = match ended.read_outcome()? {
        ReadOutcome::Found { fields, reflects } => (ReadSaid::Found(fields), reflects),
        ReadOutcome::Absent { reflects } => (ReadSaid::Absent, reflects),
        ReadOutcome::Failed { .. } => return None,
    };
    Some(AnsweredRead {
        actor: heard.actor.clone(),
        record: asked.record,
        id: asked.id,
        position: reflects.position?,
        answer,
        bundle,
    })
}

/// What a borrow of this judge's state says when another look already holds it.
fn in_use() -> String {
    "this check's state is already in use by another look".to_owned()
}
