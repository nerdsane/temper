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
//! A read is judged when it is answered, not later: at the look after the step its client heard it answered, against
//! each node's rows of its actor's log up to the read's position, decoded through what the run's looks decoded of that
//! log before (`Sees::commits_of`), so only the rows new since are decoded, and compared across the nodes that still
//! hold that range. A record actor's log starts at its one checkpoint once that checkpoint has taken out the commits
//! before it (S-LOG-10), so the range a node holds is its log from 0, or from that checkpoint at or before the read's
//! position: the read is then held to the last commit of the rows after the checkpoint that wrote its record, or else to
//! the checkpoint's record, which is the last write at or before the checkpoint (`checkpoint_records`). The nodes'
//! rows from the latest of their starts to the read's position are the same, row for row, and so is the checkpoint of
//! those that start at the same place; logs that differ there (a replaced holder's tail not yet dropped), or that no
//! node shows that far, leave the answer for a later look, and at the run's end the bucket's rows decide it, as
//! temperd's own reader rebuilds them (`Snapshot::rebuilt`). A read whose log every node shows starting past its
//! position is tried no more until then, since a log only moves forward.
//!
//! An answer no look could hold to a log by then is counted, as 'reads not judged: N', and one or more breaks this at
//! the run's end: a read left unjudged is a gap in what S-LOG-03 holds, never a pass. (Focus, a Forum post and
//! a Forum post, for t-v2-judge-decodes-only-new-rows: with WRITES_CHECKPOINTS true, at 261d728943, every record
//! actor's log came to start past 0, and this judge, which held a read only to a log from 0, kept each such read
//! waiting for good, copied and decoded its log from 0 again at every look, and passed it uncounted at the end:
//! every_cap_holds_under_small_caps seed 69 went from 780 s to past 2400 s.)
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
use temper_kernel::commit::{CommitRecord, checkpoint_records};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::outcome::{ReadOutcome, ReadRequest};

use super::invariant::{
    Broken, CHECKPOINT_ROWS, CommitsOf, Heard, Invariant, Observed, RowsRead, Sees, Snapshot, SpecId, checkpoint_key,
    commits_of,
};

/// One row of a log, a key and a value, as `temper_kernel::Row` is, spelled out: checks/dst-guards reads a type the end
/// look holds by its last name, and inv_policy.rs has a `Row` of its own.
type KeptRow = (Vec<u8>, Vec<u8>);

#[derive(Debug, Default)]
pub struct AReadHoldsItsLogAtItsPosition {
    judged: RefCell<ReadsJudged>,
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
}

/// What `AReadHoldsItsLogAtItsPosition` has judged, and the reads it holds for a later look.
#[derive(Debug, Default)]
struct ReadsJudged {
    /// How many of the client's finished asks it has read, from the first.
    heard: usize,
    /// Each read no look could hold to its log yet, while some node may still show that log: tried again at each look.
    waiting: Vec<AnsweredRead>,
    /// Each read whose log no node shows that far back any more: every node that shows its actor's log shows it starting
    /// past the read's position, a checkpoint having taken the commits before out (S-LOG-10), and a log only moves
    /// forward, so no later look's nodes can hold it. Tried once more, against the bucket's rows, at the run's end.
    passed: Vec<AnsweredRead>,
    /// Each read found, held to its log.
    found: usize,
    /// Each read absent, held to its log.
    absent: usize,
}

impl Invariant for AReadHoldsItsLogAtItsPosition {
    fn name(&self) -> &'static str {
        "a_read_holds_its_log_at_its_position"
    }
    fn covers(&self) -> &'static [SpecId] {
        &["S-LOG-03"]
    }
    fn check(&self, seen: &Observed<'_>) -> Result<(), Broken> {
        self.look(seen)
    }
    /// The run's last look, and then each read still waiting, and each whose log no node showed that far back, held to
    /// the bucket's rows, as temperd's own reader rebuilt them when the end look's snapshot was taken; a read none of
    /// them could hold breaks it (`counted` says how many).
    fn at_the_end(&self, seen: &Snapshot) -> Result<(), Broken> {
        self.look(seen)?;
        let mut judged = self.judged.try_borrow_mut().map_err(|_| self.broken(in_use()))?;
        let mut left = core::mem::take(&mut judged.waiting);
        left.append(&mut judged.passed);
        for read in left {
            let rows = seen
                .rebuilt(&read.actor)
                .map_err(|why| self.broken(format!("{}: the bucket's files do not rebuild: {why}", read.actor)))?
                .unwrap_or_default();
            let (log, checkpoints): (Vec<KeptRow>, Vec<KeptRow>) = rows
                .into_iter()
                .filter(|(key, _)| key.starts_with(LOG_PREFIX) || key.starts_with(CHECKPOINT_ROWS))
                .partition(|(key, _)| key.starts_with(LOG_PREFIX));
            let commits = commits_of(None, 0, &read.actor, &log);
            let store = shown(&read, (Rc::new(log), commits), Some(Rc::new(checkpoints)));
            let shows = match store.map_err(|what| self.broken(what))? {
                Store::Shows(shows) => vec![shows],
                Store::Past | Store::Short => vec![],
            };
            match self.verdict(seen, &read, &shows)? {
                Some(last) => self.hold(&read, last, &mut judged)?,
                None => judged.waiting.push(read),
            }
        }
        match judged.waiting.first() {
            Some(read) => Err(self.broken(format!(
                "reads not judged: {}, the first of them of {} {:?} on {} at position {}: no node's log and not the \
                 bucket's held its actor's log up to that position, from 0 or from a checkpoint at or before it",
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

    /// One look: each read heard since the last, judged now, at the look after the step it was answered, and each still
    /// waiting, held to its log where the nodes that serve it that far show it alike.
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
            match self.verdict(seen, &read, &shows)? {
                Some(last) => self.hold(&read, last, &mut judged)?,
                None if past => judged.passed.push(read),
                None => judged.waiting.push(read),
            }
        }
        Ok(())
    }

    /// What each node that serves this read's actor's log shows of it up to the read's position (`shown`), each node's
    /// log decoded through what the run's looks decoded of it before (`Sees::commits_of`), so only its new rows are; and
    /// whether no node shows it that far back and some node shows it starting past the read's position.
    fn served_to(&self, seen: &dyn Sees, read: &AnsweredRead) -> Result<(Vec<Shows>, bool), Broken> {
        let (mut shows, mut past, mut short) = (vec![], false, false);
        for node in seen.nodes() {
            let Ok(Some(rows)) = seen.log_rows(node, &read.actor) else {
                continue;
            };
            let commits = seen.commits_of(node, &read.actor, &rows);
            let checkpoints = seen.checkpoint_rows(node, &read.actor).ok().flatten();
            match shown(read, (rows, commits), checkpoints).map_err(|what| self.broken(what))? {
                Store::Shows(one) => shows.push(one),
                Store::Past => past = true,
                Store::Short => short = true,
            }
        }
        Ok((shows, past && !short))
    }

    /// The last write of this read's record at or before its position, as every store in `shows` holds it alike, the
    /// rows each holds from where the latest of their logs starts to the read's position the same: from the store whose
    /// log starts earliest, its last commit there that wrote the record, or else, where that log starts past 0, its
    /// checkpoint's record (`checkpoint_records`, which holds the last write at or before the checkpoint). `None` where
    /// no store shows it, or the stores differ (a replaced holder's tail not yet dropped), for a later look.
    fn verdict(
        &self,
        seen: &dyn Sees,
        read: &AnsweredRead,
        shows: &[Shows],
    ) -> Result<Option<Written>, Broken> {
        let Some(earliest) = shows.iter().min_by_key(|one| one.first) else {
            return Ok(None);
        };
        let latest = shows.iter().map(|one| one.first).max().unwrap_or(earliest.first);
        let Some(theirs) = earliest.rows_from(latest) else {
            return Ok(None);
        };
        let alike = |one: &Shows| {
            one.rows_from(latest) == Some(theirs)
                && (one.first != earliest.first || one.checkpoint() == earliest.checkpoint())
        };
        if !shows.iter().all(alike) {
            return Ok(None);
        }
        let mut in_log = earliest.commits.get(..earliest.upto).unwrap_or_default().iter().rev();
        let written = in_log.find_map(|commit| {
            commit
                .written
                .iter()
                .find(|written| written.record == read.record && written.id == read.id)
                .map(|written| Written::At(commit.position, written.fields.clone()))
        });
        if let Some(written) = written {
            return Ok(Some(written));
        }
        let Some(row) = earliest.checkpoint() else {
            return Ok(Some(Written::Never));
        };
        let Some(app) = seen.app_served(&read.actor) else {
            return Ok(None);
        };
        let records = checkpoint_records(app, row).map_err(|why| {
            self.broken(format!(
                "{}: its checkpoint at {} does not read: {why:?}",
                read.actor, earliest.first
            ))
        })?;
        let written = records.get(&(read.record.clone(), read.id.clone()));
        Ok(Some(written.map_or(Written::Never, |(at, fields)| Written::At(*at, fields.clone()))))
    }

    /// This read's answer, against the last write of its record at or before its position: found, it shows what that
    /// write left in each field it shows; absent, there is none.
    fn hold(
        &self,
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
                    if fields.get(field) != Some(value) {
                        return Err(what(format!(
                            "shows {} as {value:?}, and the commit at {at}, the last there to write it, left {:?}",
                            field.as_str(),
                            fields.get(field)
                        )));
                    }
                }
                judged.found = judged.found.saturating_add(1);
                Ok(())
            }
            (ReadSaid::Absent, Written::At(at, _)) => Err(what(format!("found it absent, and the commit at {at} wrote it"))),
            (ReadSaid::Absent, Written::Never) => {
                judged.absent = judged.absent.saturating_add(1);
                Ok(())
            }
        }
    }
}

/// One store's log of a read's actor, from its first row to the read's position: a node's, or the bucket's at the end.
struct Shows {
    /// Its rows, undecoded, from its first: those to `upto` are the log up to the read's position.
    rows: RowsRead,
    /// The commits they hold, in order, each at its own position from `first`.
    commits: Rc<Vec<CommitRecord>>,
    upto: usize,
    /// The position its log starts at: 0, or that of the one checkpoint that took the commits before it out.
    first: u64,
    /// Its checkpoint rows, and the place among them of the checkpoint at `first`, where `first` is past 0.
    checkpoint: Option<(RowsRead, usize)>,
}

/// The last write of a read's record at or before its position, as a store holds it: by the commit at this position,
/// with the fields it wrote, or none.
enum Written {
    At(u64, BTreeMap<Name, Value>),
    Never,
}

impl Shows {
    /// Its rows from position `latest`, at or after its first, to the read's position.
    fn rows_from(&self, latest: u64) -> Option<&[KeptRow]> {
        let skip = usize::try_from(latest.checked_sub(self.first)?).ok()?;
        self.rows.get(skip..self.upto)
    }

    /// Its checkpoint at `first`, where its log starts past 0.
    fn checkpoint(&self) -> Option<&[u8]> {
        let (rows, at) = self.checkpoint.as_ref()?;
        rows.get(*at).map(|(_, row)| row.as_slice())
    }
}

/// What one store shows of a read's actor's log up to the read's position.
enum Store {
    /// Its log up to there, from 0 or from a checkpoint at or before the read's position.
    Shows(Shows),
    /// Its log starts past the read's position: a checkpoint took out the commits the read is held to.
    Past,
    /// Not that far, or not each row at its own position, or starting past 0 with no checkpoint there to start from.
    Short,
}

/// What these rows of a store's log of this read's actor, their commits as `commits_of` decoded them, and its checkpoint
/// rows show of the log up to the read's position ([`Store`]); a row there that does not decode is `Err`.
fn shown(
    read: &AnsweredRead,
    (rows, (commits, failed)): (RowsRead, CommitsOf),
    checkpoints: Option<RowsRead>,
) -> Result<Store, String> {
    let first = match (commits.first(), &failed) {
        (Some(commit), _) => commit.position,
        (None, Some((at, why))) => return Err(format!("{}: row {at} does not decode: {why:?}", read.actor)),
        (None, None) => return Ok(Store::Short),
    };
    let Some(after) = read.position.checked_sub(first) else {
        return Ok(Store::Past);
    };
    let Some(upto) = usize::try_from(after).ok().and_then(|at| at.checked_add(1)) else {
        return Ok(Store::Short);
    };
    if upto > commits.len() {
        return match failed {
            Some((at, why)) if at < upto => Err(format!("{}: row {at} does not decode: {why:?}", read.actor)),
            Some(_) | None => Ok(Store::Short),
        };
    }
    let mut positions = (first..).zip(commits.iter().take(upto));
    if !positions.all(|(at, commit)| commit.position == at) {
        return Ok(Store::Short);
    }
    let checkpoint = if first == 0 {
        None
    } else {
        let Some(checkpoints) = checkpoints else {
            return Ok(Store::Short);
        };
        let key = checkpoint_key(first);
        let Some(at) = checkpoints.iter().position(|(at, _)| *at == key) else {
            return Ok(Store::Short);
        };
        Some((checkpoints, at))
    };
    Ok(Store::Shows(Shows {
        rows,
        commits,
        upto,
        first,
        checkpoint,
    }))
}

/// The record read this ask made, if it was one and its answer named a position: found, or absent there.
fn read_of(heard: &Heard) -> Option<AnsweredRead> {
    let asked = ReadRequest::from_bytes(&heard.body).ok()?;
    let (answer, reflects) = match heard.ended.as_ref()?.read_outcome()? {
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
    })
}

/// What a borrow of this judge's state says when another look already holds it.
fn in_use() -> String {
    "this check's state is already in use by another look".to_owned()
}
