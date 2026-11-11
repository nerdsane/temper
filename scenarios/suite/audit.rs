//! An independent observer of what the bucket holds and what the client heard (decision 189).
//!
//! As temperd's own audit (`vendor/temperd/crates/dst/src/audit.rs`) reads the bucket with its own reader,
//! `replay.rs`, and so agrees with storage only when storage is right, this audit takes each actor's rows as
//! the bucket's files rebuild them by that reader, never as any node's storage serves them, and holds every
//! answer the client heard to them:
//!
//! - **A receipt names a confirmed commit (S-LOG-02).** Once the client has heard a write committed at a
//!   position, the actor's rebuilt log holds a commit at that position under the key the write was sent
//!   under, from then on.
//! - **A read reflects only what is confirmed (S-LOG-02).** A read's or a page's answer that reflects a
//!   position reflects one the rebuilt log holds when the answer is heard.
//! - **A refused or failed write committed nothing (S-COMMIT-02).** When the client hears one, the rebuilt
//!   log holds no applied commit under its key.
//! - **What is confirmed stays as it was (S-LOG-02).** Each look's rebuilt log of an actor holds every commit
//!   an earlier look held, byte for byte at its position: a confirmed commit is never lost or rewritten.
//!
//! What it can't judge it counts rather than passes over: an answer whose actor's files rebuild to nothing
//! yet, and a request form that names no key. It runs after the storm, as temperd's audit runs after its storms: it looks
//! once, the seed's schedule goes on, and it looks again, so a commit the first look saw is held to the second. A look
//! that judges no answer fails, so a storm that heard nothing is no pass.
use std::collections::{BTreeMap, BTreeSet};

use temper_kernel::Row;
use temper_kernel::claims::GrantedMove;
use temper_kernel::commit::{AskedOfASet, CommitKey, CommitRecord, Conditional, MoveRequest};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::outcome::{ReadOutcome, WriteOutcome};
use temper_sim::{Event, Failure};

use super::invariant::Heard;
use super::storm::Run;

/// How many steps of the seed's schedule go by between the audit's two looks.
const BETWEEN_LOOKS: usize = 400;

/// What this holds of SPEC.
const COVERS: [&str; 2] = ["S-LOG-02", "S-COMMIT-02"];

/// One actor's rows as the bucket's files rebuild them, by temperd's own reader (`Sim::rebuilt_rows`): none while its
/// files rebuild to no database yet, and an error if they don't read.
pub type Rebuilt = temper_sim::Rows;

/// How much a look judged, and how much it could not.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Judged {
    /// Answers held to the bucket.
    pub answers: u64,
    /// Answers whose actor's files rebuild to nothing yet, or whose request names no key.
    pub unjudged: u64,
    /// Commits held to an earlier look.
    pub kept: u64,
}

/// What the audit keeps between looks: the answers it has judged, by their place in what the client heard, and each
/// actor's log as the bucket last rebuilt it, by position.
#[derive(Debug, Default)]
pub struct Audit {
    judged: BTreeSet<usize>,
    logs: BTreeMap<String, BTreeMap<u64, Vec<u8>>>,
}

/// The key a write was sent under, by the kernel's own forms, if it is a write under one.
fn key_of(body: &[u8]) -> Option<String> {
    if let Ok(asked) = MoveRequest::from_bytes(body) {
        return Some(asked.key);
    }
    if let Ok(asked) = Conditional::from_bytes(body) {
        return Some(asked.request.key);
    }
    if let Ok(asked) = GrantedMove::from_bytes(body) {
        return Some(asked.request.key);
    }
    if let Ok(asked) = AskedOfASet::from_bytes(body) {
        return key_of(&asked.asked);
    }
    None
}

/// An actor's log as these rows hold it, by position, each commit as its row's bytes.
fn log_of(actor: &str, rows: &[Row]) -> Result<BTreeMap<u64, Vec<u8>>, String> {
    let mut log = BTreeMap::new();
    for (key, row) in rows.iter().filter(|(key, _)| key.starts_with(LOG_PREFIX)) {
        let commit = CommitRecord::from_row(row)
            .map_err(|why| format!("{actor}: the bucket's row {key:?} reads as no commit: {why:?}"))?;
        log.insert(commit.position, row.clone());
    }
    Ok(log)
}

/// The commit at this position of a rebuilt log, read.
fn commit_at(log: &BTreeMap<u64, Vec<u8>>, position: u64) -> Option<CommitRecord> {
    CommitRecord::from_row(log.get(&position)?).ok()
}

/// Whether any commit of this log under this caller's key wrote anything.
fn applied_under(log: &BTreeMap<u64, Vec<u8>>, key: &str) -> Option<u64> {
    log.values()
        .filter_map(|row| CommitRecord::from_row(row).ok())
        .find_map(|commit| {
            let under = matches!(&commit.key, CommitKey::Caller(sent) if sent == key);
            (under && commit.refused.is_none() && !commit.written.is_empty()).then_some(commit.position)
        })
}

impl Audit {
    /// One look: every answer the client has heard since the last look is held to the bucket as it stands now, and
    /// each actor's rebuilt log to what the last look saw of it. `heard` is each ask the client finished, in order;
    /// `rebuilt` gives an actor's rows as the bucket's files rebuild them.
    pub fn look(&mut self, heard: &[Heard], rebuilt: impl Fn(&str) -> Rebuilt) -> Result<Judged, String> {
        let mut judged = Judged::default();
        let mut now: BTreeMap<String, Option<BTreeMap<u64, Vec<u8>>>> = BTreeMap::new();
        let mut log_now = |actor: &str| -> Result<Option<BTreeMap<u64, Vec<u8>>>, String> {
            if let Some(log) = now.get(actor) {
                return Ok(log.clone());
            }
            let log = match rebuilt(actor)? {
                Some(rows) => Some(log_of(actor, &rows)?),
                None => None,
            };
            now.insert(actor.to_owned(), log.clone());
            Ok(log)
        };
        for (at, one) in heard.iter().enumerate() {
            let (actor, body) = (one.actor.as_str(), one.body.as_slice());
            let Some(event @ (Event::Answered { .. } | Event::NotAnswered { .. })) = one.ended.as_ref() else {
                continue;
            };
            if !self.judged.insert(at) {
                continue;
            }
            let Some(log) = log_now(actor)? else {
                judged.unjudged = judged.unjudged.saturating_add(1);
                continue;
            };
            judged.answers = judged.answers.saturating_add(1);
            if let Some(outcome) = event.write_outcome().filter(|_| key_of(body).is_some()) {
                let key = key_of(body).unwrap_or_default();
                match outcome {
                    WriteOutcome::Committed { receipt } => match commit_at(&log, receipt.position) {
                        Some(commit) if matches!(&commit.key, CommitKey::Caller(sent) if *sent == key) => {}
                        Some(commit) => {
                            return Err(format!(
                                "{actor}: the client heard {key} committed at {}, and the bucket's commit there is \
                                 under {:?}",
                                receipt.position, commit.key
                            ));
                        }
                        None => {
                            return Err(format!(
                                "{actor}: the client heard {key} committed at {}, and the bucket's log holds {} \
                                 commits, to {:?}",
                                receipt.position,
                                log.len(),
                                log.keys().next_back()
                            ));
                        }
                    },
                    WriteOutcome::Refused { .. } | WriteOutcome::Failed { .. } => {
                        if let Some(at) = applied_under(&log, &key) {
                            return Err(format!(
                                "{actor}: the client heard {key} refused or failed, and the bucket holds its move \
                                 applied at {at}: {outcome:?}"
                            ));
                        }
                    }
                    WriteOutcome::Unknown { .. } => {}
                }
                continue;
            }
            let reflects = event
                .read_outcome()
                .and_then(|outcome| match outcome {
                    ReadOutcome::Found { reflects, .. } | ReadOutcome::Absent { reflects } => reflects.position,
                    ReadOutcome::Failed { .. } => None,
                })
                .or_else(|| {
                    event.history_outcome().and_then(|outcome| match outcome {
                        temper_kernel::history::HistoryOutcome::Page(page) => page.reflects.position,
                        temper_kernel::history::HistoryOutcome::Absent { reflects } => reflects.position,
                        _ => None,
                    })
                });
            if let Some(position) = reflects
                && !log.contains_key(&position)
            {
                return Err(format!(
                    "{actor}: the client heard an answer reflecting position {position}, and the bucket's log holds {} \
                     commits, to {:?}",
                    log.len(),
                    log.keys().next_back()
                ));
            }
        }
        // What is confirmed stays: every commit an earlier look saw is still there, as it was.
        let actors: Vec<String> = self.logs.keys().cloned().collect();
        for actor in actors {
            let Some(log) = log_now(&actor)? else {
                return Err(format!(
                    "{actor}: the bucket's files rebuilt to a log once, and rebuild to none now"
                ));
            };
            let before = self.logs.get(&actor).cloned().unwrap_or_default();
            for (position, row) in &before {
                match log.get(position) {
                    Some(now) if now == row => judged.kept = judged.kept.saturating_add(1),
                    Some(_) => return Err(format!("{actor}: the bucket's commit at {position} changed")),
                    None => return Err(format!("{actor}: the bucket's commit at {position} is gone")),
                }
            }
        }
        for (actor, log) in now {
            if let Some(log) = log {
                self.logs.insert(actor, log);
            }
        }
        Ok(judged)
    }
}

/// The audit after the storm: a look, the seed's schedule for a while longer, and a second look. The first must hold an
/// answer to the bucket, and the second a commit the first saw.
pub fn after_the_storm(run: &mut Run) -> Result<(), Failure> {
    let mut audit = Audit::default();
    let fails = |run: &Run, message: String| Failure {
        seed: run.sim.seed(),
        transition: run.sim.world().transition(),
        message: format!("the audit ({}): {message}", COVERS.join(", ")),
        trace: run.sim.trace_hash(),
    };
    let sim = &run.sim;
    let first = audit
        .look(&run.judge.heard, |actor| sim.rebuilt_rows(actor))
        .map_err(|why| fails(run, why))?;
    if first.answers == 0 {
        return Err(fails(
            run,
            format!("its look after the storm held no answer to the bucket ({} could not be judged)", first.unjudged),
        ));
    }
    run.steps(BETWEEN_LOOKS)?;
    let sim = &run.sim;
    let second = audit
        .look(&run.judge.heard, |actor| sim.rebuilt_rows(actor))
        .map_err(|why| fails(run, why))?;
    if second.kept == 0 {
        return Err(fails(
            run,
            String::from("its second look held no commit its first look saw, so nothing was held to stay"),
        ));
    }
    Ok(())
}
