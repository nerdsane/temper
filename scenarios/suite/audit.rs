//! An independent observer of what the bucket holds and what the client heard (decision 189).
//!
//! As temperd's own audit (`vendor/temperd/crates/dst/src/audit.rs`) reads the bucket with its own reader,
//! `replay.rs`, and so agrees with storage only when storage is right, this audit takes each actor's rows as
//! the bucket's files rebuild them by that reader, never as any node's storage serves them. It runs after the storm,
//! as temperd's audit runs after its storms, and holds every answer the client heard to the bucket as it stands then:
//!
//! - **A receipt names a confirmed commit (S-LOG-02, its durable half).** When the client heard a write committed at a
//!   position, the actor's rebuilt log holds an applied commit at that position under the key the write was sent
//!   under. An actor whose files rebuild to nothing fails this.
//! - **A refused or failed write committed nothing (S-COMMIT-02).** When the client heard one, the rebuilt log holds
//!   no applied commit under its key.
//! - **A read reflects only what is confirmed (S-LOG-02).** A read's or a page's answer that reflects a position
//!   reflects one the rebuilt log holds. The storm sends only keyed moves today, so this judges nothing yet; it counts
//!   what it judges.
//! - **What is confirmed stays as it was (S-LOG-02).** The second look's rebuilt log of an actor holds every commit
//!   the first look held, byte for byte at its position: a confirmed commit is never lost or rewritten.
//!
//! Each answer goes to the rule its request's form asks for: a read's to the read rule, a write's to the write rules.
//! It holds each answer at a look after the storm, not at the moment it was heard, so a receipt given before its
//! upload landed passes if the upload landed by the look. So it holds S-LOG-02 only in part: that a confirmed commit is
//! in storage and stays there. The ordering half, "confirmed before receipt", is the simulator's assertion library's
//! `a_reply_comes_only_from_a_current_holder`, which judges each reply as a holder lets it go. What it can't judge it
//! counts, and a failure says the counts: a write whose request names no key the kernel's forms read, a write whose
//! end is unknown, and an ask that ended with nothing heard. The first look must hold a receipt, and the second a
//! commit the first saw, so a storm that heard nothing is no pass. A pass says nothing more than the storm's trace.
use std::collections::{BTreeMap, BTreeSet};

use temper_kernel::Row;
use temper_kernel::claims::GrantedMove;
use temper_kernel::commit::{AskedOfASet, CommitKey, CommitRecord, Conditional, MoveRequest};
use temper_kernel::log::{LOG_PREFIX, log_key};
use temper_kernel::outcome::{ReadOutcome, WriteOutcome};
use temper_sim::{Event, Failure};

use super::invariant::Heard;
use temper_kernel::asks::Asks;
use super::storm::Run;

/// How many steps of the seed's schedule go by between the audit's two looks, its faults drawn as the schedule draws
/// them: how much of the run rule D's second look holds the first look's commits through. Nothing here requires a fault
/// to land in it.
const BETWEEN_LOOKS: usize = 400;

/// What this holds of SPEC.
const COVERS: [&str; 2] = ["S-LOG-02", "S-COMMIT-02"];

/// One actor's rows as the bucket's files rebuild them, by temperd's own reader (`Sim::rebuilt_rows`): none while its
/// files rebuild to no database yet, and an error if they don't read.
pub type Rebuilt = temper_sim::Rows;

/// How much a look judged, by rule, and how much it could not.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Judged {
    /// Receipts held to a commit the bucket holds.
    pub receipts: u64,
    /// Refused or failed writes held to no applied commit.
    pub refusals: u64,
    /// Reads and pages held to a position the bucket holds.
    pub reads: u64,
    /// Commits held to an earlier look.
    pub kept: u64,
    /// Writes whose request names no key the kernel's forms read, or whose end is unknown.
    pub unjudged: u64,
}

/// What the audit keeps between looks: the answers it has looked at, by their place in what the client heard, and each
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
        if *key != log_key(commit.position) {
            return Err(format!(
                "{actor}: the bucket's row {key:?} holds the commit at {}",
                commit.position
            ));
        }
        log.insert(commit.position, row.clone());
    }
    Ok(log)
}

/// The commit at this position of a rebuilt log, read.
fn commit_at(log: &BTreeMap<u64, Vec<u8>>, position: u64) -> Option<CommitRecord> {
    CommitRecord::from_row(log.get(&position)?).ok()
}

/// The position of a commit of this log under this caller's key that applied its move, if any did: a commit no refusal
/// names, whatever it wrote.
fn applied_under(log: &BTreeMap<u64, Vec<u8>>, key: &str) -> Option<u64> {
    log.values()
        .filter_map(|row| CommitRecord::from_row(row).ok())
        .find_map(|commit| {
            let under = matches!(&commit.key, CommitKey::Caller(sent) if sent == key);
            (under && commit.refused.is_none()).then_some(commit.position)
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
        let empty = BTreeMap::new();
        for (at, one) in heard.iter().enumerate() {
            if self.judged.contains(&at) {
                continue;
            }
            let (actor, body) = (one.actor.as_str(), one.body.as_slice());
            let Some(event @ (Event::Answered { .. } | Event::NotAnswered { .. })) = one.ended.as_ref() else {
                judged.unjudged = judged.unjudged.saturating_add(1);
                self.judged.insert(at);
                continue;
            };
            // An actor whose files rebuild to nothing holds no commit: what a receipt or a read names is not there.
            let log = log_now(actor)?;
            let held = log.as_ref().unwrap_or(&empty);
            let none = |what: String| format!("{what}, and {actor}'s files in the bucket rebuild to no database");
            if let (false, Some(outcome)) = (one.is == Asks::Nothing, event.write_outcome()) {
                let Some(key) = key_of(body) else {
                    judged.unjudged = judged.unjudged.saturating_add(1);
                    self.judged.insert(at);
                    continue;
                };
                match outcome {
                    WriteOutcome::Committed { receipt } => {
                        let heard = format!("{actor}: the client heard {key} committed at {}", receipt.position);
                        match commit_at(held, receipt.position) {
                            Some(commit)
                                if matches!(&commit.key, CommitKey::Caller(sent) if *sent == key)
                                    && commit.refused.is_none() => {}
                            Some(commit) => {
                                return Err(format!(
                                    "{heard}, and the bucket's commit there is under {:?}, refused {:?}",
                                    commit.key, commit.refused
                                ));
                            }
                            None if log.is_none() => return Err(none(heard)),
                            None => {
                                return Err(format!(
                                    "{heard}, and the bucket's log holds {} commits, to {:?}",
                                    held.len(),
                                    held.keys().next_back()
                                ));
                            }
                        }
                        judged.receipts = judged.receipts.saturating_add(1);
                    }
                    WriteOutcome::Refused { .. } | WriteOutcome::Failed { .. } => {
                        if let Some(applied) = applied_under(held, &key) {
                            return Err(format!(
                                "{actor}: the client heard {key} refused or failed, and the bucket holds its move \
                                 applied at {applied}: {outcome:?}"
                            ));
                        }
                        judged.refusals = judged.refusals.saturating_add(1);
                    }
                    WriteOutcome::Unknown { .. } => judged.unjudged = judged.unjudged.saturating_add(1),
                }
                self.judged.insert(at);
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
            if let Some(position) = reflects {
                let heard = format!("{actor}: the client heard an answer reflecting position {position}");
                if log.is_none() {
                    return Err(none(heard));
                }
                if !held.contains_key(&position) {
                    return Err(format!(
                        "{heard}, and the bucket's log holds {} commits, to {:?}",
                        held.len(),
                        held.keys().next_back()
                    ));
                }
                judged.reads = judged.reads.saturating_add(1);
            }
            self.judged.insert(at);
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

/// The audit after the storm: a look, the seed's schedule for a while longer, and a second look. The first must hold a
/// receipt to the bucket, and the second a commit the first saw.
pub fn after_the_storm(run: &mut Run) -> Result<(), Failure> {
    let mut audit = Audit::default();
    let fails = |run: &Run, message: String| Failure {
        seed: run.sim.seed(),
        transition: run.sim.world().transition(),
        message: format!(
            "the audit ({}; S-LOG-02 in part: a confirmed commit in storage and staying there): {message}",
            COVERS.join(", ")
        ),
        trace: run.sim.trace_hash(),
    };
    let sim = &run.sim;
    let first = audit
        .look(&run.judge.heard, |actor| sim.rebuilt_rows(actor))
        .map_err(|why| fails(run, why))?;
    if first.receipts == 0 {
        return Err(fails(
            run,
            format!("its look after the storm held no receipt to the bucket: {first:?}"),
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
