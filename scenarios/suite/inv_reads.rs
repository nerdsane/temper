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
//! The log an answer is held to is the one every node that serves the actor's log as far as that position shows the
//! same, row for row, up to it: logs that differ there (a replaced holder's tail not yet dropped) leave the answer for a
//! later look, and at the run's end the bucket's rows decide it, as temperd's own reader rebuilds them
//! (`Snapshot::rebuilt`). An answer no look could hold to a log by then is counted, as 'reads not judged: N', and one or
//! more breaks this at the run's end: a read left unjudged is a gap in what S-LOG-03 holds, never a pass (focus,
//! a Forum post, for t-v2-judge-decodes-only-new-rows: before, it was counted and passed, while a read whose log
//! a checkpoint started past 0 stayed waiting for good).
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

use temper_ir::values::{Name, OpaqueId, Value};
use temper_kernel::commit::CommitRecord;
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::outcome::{ReadOutcome, ReadRequest};

use super::invariant::{Broken, Heard, Invariant, Observed, Sees, Snapshot, SpecId};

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
    /// Each read no look could hold to its log yet.
    waiting: Vec<AnsweredRead>,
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
    /// The run's last look, and then each read still waiting held to the bucket's rows, as temperd's own reader rebuilt
    /// them when the end look's snapshot was taken; a read none of them could hold breaks it (`counted` says how many).
    fn at_the_end(&self, seen: &Snapshot) -> Result<(), Broken> {
        self.look(seen)?;
        let mut judged = self.judged.try_borrow_mut().map_err(|_| self.broken(in_use()))?;
        let waiting = core::mem::take(&mut judged.waiting);
        for read in waiting {
            let rows = seen
                .rebuilt(&read.actor)
                .map_err(|why| self.broken(format!("{}: the bucket's files do not rebuild: {why}", read.actor)))?;
            let rows: Vec<KeptRow> = rows
                .unwrap_or_default()
                .into_iter()
                .filter(|(key, _)| key.starts_with(LOG_PREFIX))
                .collect();
            match prefix_to(&read.actor, &rows, read.position).map_err(|what| self.broken(what))? {
                Some(log) => self.hold(&read, &log, &mut judged)?,
                None => judged.waiting.push(read),
            }
        }
        match judged.waiting.first() {
            Some(read) => Err(self.broken(format!(
                "reads not judged: {}, the first of them of {} {:?} on {} at position {}: no node's log and not the \
                 bucket's held its actor's log up to that position",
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
        Some(format!("reads not judged: {}", judged.waiting.len()))
    }
}

impl AReadHoldsItsLogAtItsPosition {
    fn broken(&self, what: String) -> Broken {
        Broken {
            invariant: self.name(),
            what,
        }
    }

    /// One look: each read heard since the last, and each still waiting, held to its log where the nodes that serve it
    /// that far show it alike.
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
        judged.waiting.extend(new);
        let waiting = core::mem::take(&mut judged.waiting);
        for read in waiting {
            match self.served_to(seen, &read)? {
                Some(log) => self.hold(&read, &log, &mut judged)?,
                None => judged.waiting.push(read),
            }
        }
        Ok(())
    }

    /// The commits of this read's actor up to its position, as every node that serves its log that far shows them, if
    /// one does and they all show the same.
    fn served_to(&self, seen: &dyn Sees, read: &AnsweredRead) -> Result<Option<Vec<CommitRecord>>, Broken> {
        let mut shown: Option<Vec<KeptRow>> = None;
        for node in seen.nodes() {
            let Ok(Some(rows)) = seen.log_rows(node, &read.actor) else {
                continue;
            };
            let Some(upto) = usize::try_from(read.position).ok().and_then(|at| at.checked_add(1)) else {
                return Ok(None);
            };
            let Some(prefix) = rows.get(..upto) else {
                continue;
            };
            match &shown {
                Some(other) if other.as_slice() != prefix => return Ok(None),
                Some(_) => {}
                None => shown = Some(prefix.to_vec()),
            }
        }
        let Some(rows) = shown else {
            return Ok(None);
        };
        prefix_to(&read.actor, &rows, read.position).map_err(|what| self.broken(what))
    }

    /// This read's answer, against its log up to its position: found, it shows what the last commit there that wrote the
    /// record left in each field it shows; absent, no commit there wrote it.
    fn hold(&self, read: &AnsweredRead, log: &[CommitRecord], judged: &mut ReadsJudged) -> Result<(), Broken> {
        let last = log.iter().rev().find_map(|commit| {
            commit
                .written
                .iter()
                .find(|written| written.record == read.record && written.id == read.id)
                .map(|written| (commit.position, &written.fields))
        });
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
            (ReadSaid::Found(_), None) => Err(what(
                "found it, and no commit of its log up to there wrote it".to_owned(),
            )),
            (ReadSaid::Found(shown), Some((at, fields))) => {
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
            (ReadSaid::Absent, Some((at, _))) => Err(what(format!("found it absent, and the commit at {at} wrote it"))),
            (ReadSaid::Absent, None) => {
                judged.absent = judged.absent.saturating_add(1);
                Ok(())
            }
        }
    }
}

/// These rows' commits from position 0 to this one, decoded, if the rows hold that many and each is at its own
/// position; a row that does not decode is `Err`.
fn prefix_to(actor: &str, rows: &[KeptRow], position: u64) -> Result<Option<Vec<CommitRecord>>, String> {
    let Some(upto) = usize::try_from(position).ok().and_then(|at| at.checked_add(1)) else {
        return Ok(None);
    };
    let Some(rows) = rows.get(..upto) else {
        return Ok(None);
    };
    let mut log = Vec::with_capacity(rows.len());
    for (at, (_, row)) in rows.iter().enumerate() {
        let commit =
            CommitRecord::from_row(row).map_err(|why| format!("{actor}: row {at} does not decode: {why:?}"))?;
        if u64::try_from(at).ok() != Some(commit.position) {
            return Ok(None);
        }
        log.push(commit);
    }
    Ok(Some(log))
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
