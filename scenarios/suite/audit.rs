//! An observer of what the bucket holds and what the client heard (decision 189), the bucket read by a reader other
//! than production's.
//!
//! As temperd's own audit (`vendor/temperd/crates/dst/src/audit.rs`) reads the bucket with its own reader,
//! `replay.rs`, and so agrees with storage only when storage is right, this audit takes each actor's rows as
//! the bucket's files rebuild them by that reader, never as any node's storage serves them. It runs after the storm,
//! as temperd's audit runs after its storms, and again at the run's end (`after_the_quiet_phase`, on the end look's
//! snapshot, after a storm's quiet phase or a written schedule's end), and each time holds every answer the client
//! heard to the bucket as it stands then:
//!
//! - **A receipt names a confirmed commit (S-LOG-02, its durable half).** When the client heard a write committed at a
//!   position, the actor's rebuilt log holds an applied commit at that position under the key the write was sent
//!   under. An actor whose files rebuild to nothing fails this.
//! - **A refused or failed write committed nothing (S-COMMIT-02).** When a caller was told one, the rebuilt log holds
//!   no applied commit under its key. What a caller was told is what its request at a node's front ended on: the last
//!   ask of its record's actor its own request made (`Heard::front_request`), whose end the front answered it by
//!   (storm.rs's `the_callers` holds the front to it), and nothing at all where the front told it nothing (a `503`, or
//!   no answer: `Judge::told_nothing`). A try its own request asked again past, a handler that failed on a node's disk
//!   and was asked again under the same key, say, was never told to its caller, so it is held to nothing here, and
//!   counted unjudged (DST-FINDINGS 201). At the look at the run's end, one commit is not held against a refused or
//!   failed answer: the one a later ask under its key, sent after that answer's end was heard, was told `Applied` at,
//!   the very position the bucket holds it at, which was that ask's own move. A refused or failed try keeps no key,
//!   and the quiet phase asks again every keyed write the storm left with no answer, a failed one among them, which may
//!   then commit. A later ask told `Replayed` onto that commit is no such ask: the commit was there before it, so the
//!   refused or failed answer is held to it.
//! - **A read reflects only what is confirmed (S-LOG-02).** A read's or a page's answer that reflects a position
//!   reflects one the rebuilt log holds. The storm sends only keyed moves today, so this judges nothing yet; it counts
//!   what it judges.
//!
//! Each answer goes to the rule its request's form asks for, as the kernel reads the form (`Heard::is`, which the storm
//! sets from `Asks::of(&request.body)`, storm.rs's `Run::ask`): a read's to the read rule, a write's to the write rules.
//! A request whose bytes name a caller's key and that the kernel reads as asking nothing fails the audit, so a misread
//! form can't take a write past the write rules. It holds each answer at a look after the storm, and again after the
//! quiet phase, not at the moment it was heard, so a receipt given before its upload landed passes if the upload landed
//! by the look. So it holds S-LOG-02 only in part, that a confirmed commit is in storage; "confirmed before receipt" is
//! not held here. Whether a confirmed commit stays as it was over later faults is not held here either: that needs a
//! second look over a stretch of faults, and a plant it catches. What it can't judge it counts as unjudged: a write
//! whose request names no key the kernel's forms read, a write whose end is unknown, an answer the read rule can't
//! read, and an ask that ended with nothing heard. The look after the storm must hold a receipt, so a storm that heard
//! nothing is no pass, and that failure says the counts. A pass says nothing more than the storm's trace.
use std::collections::{BTreeMap, BTreeSet};

use temper_kernel::Row;
use temper_kernel::claims::GrantedMove;
use temper_kernel::commit::{AskedOfASet, CommitKey, CommitRecord, Conditional, MoveReply, MoveRequest};
use temper_kernel::log::{LOG_PREFIX, log_key};
use temper_kernel::outcome::{ReadOutcome, WriteOutcome};
use temper_sim::{Event, Failure};

use super::invariant::{Heard, Sees, Snapshot};
use super::storm::Run;
use temper_kernel::asks::Asks;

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
    /// Writes whose request names no key the kernel's forms read or whose end is unknown, answers the read rule can't
    /// read, and asks that ended with nothing heard.
    pub unjudged: u64,
}

/// What the audit has looked at so far: the answers, by their place in what the client heard.
#[derive(Debug, Default)]
pub struct Audit {
    judged: BTreeSet<usize>,
    /// The look is at the run's end, after a storm's quiet phase or a written schedule's end, so the commit under a
    /// refused or failed write's key may be a later ask's own, as the module's doc says.
    after_the_quiet_phase: bool,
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

/// The position a reply this ask heard says its own move was applied at, if it was told `Applied`: not a repeat's
/// receipt, which names a commit made before it.
fn applied_by(heard: &Heard) -> Option<u64> {
    let Some(Event::Answered { reply, .. }) = heard.ended.as_ref() else {
        return None;
    };
    match MoveReply::from_bytes(reply) {
        Ok(MoveReply::Applied { position }) => Some(position),
        _ => None,
    }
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
    /// One look: every answer the client has heard and this has not looked at is held to the bucket as it stands now.
    /// `heard` is each ask the client finished, in order; `rebuilt` gives an actor's rows as the bucket's files rebuild
    /// them.
    pub fn look(
        &mut self,
        (heard, told_nothing): (&[Heard], &[usize]),
        rebuilt: impl Fn(&str) -> Rebuilt,
    ) -> Result<Judged, String> {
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
            if one.is == Asks::Nothing
                && let Some(key) = key_of(body)
            {
                return Err(format!(
                    "{actor}: a request under the key {key} is read by the kernel as asking nothing, so no write rule \
                     would judge it"
                ));
            }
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
                    // A refused or failed try its caller was never told holds nothing.
                    WriteOutcome::Refused { .. } | WriteOutcome::Failed { .. }
                        if !told_its_caller(heard, (at, one), told_nothing) =>
                    {
                        judged.unjudged = judged.unjudged.saturating_add(1);
                    }
                    WriteOutcome::Refused { .. } | WriteOutcome::Failed { .. } => {
                        // After the quiet phase, the commit under its key may be a later ask's own: one under that key,
                        // sent after this one's end was heard, the client was told Applied at that very position. A
                        // later ask told Replayed onto it is not.
                        let made_later = |applied: u64| {
                            heard.iter().any(|later| {
                                later.sent_after_the_end_of(one)
                                    && later.actor == one.actor
                                    && key_of(&later.body).as_ref() == Some(&key)
                                    && applied_by(later) == Some(applied)
                            })
                        };
                        match applied_under(held, &key) {
                            Some(applied) if self.after_the_quiet_phase && made_later(applied) => {
                                judged.unjudged = judged.unjudged.saturating_add(1);
                            }
                            Some(applied) => {
                                return Err(format!(
                                    "{actor}: the client heard {key} refused or failed, and the bucket holds its move \
                                     applied at {applied}: {outcome:?}"
                                ));
                            }
                            None => judged.refusals = judged.refusals.saturating_add(1),
                        }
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
            } else {
                judged.unjudged = judged.unjudged.saturating_add(1);
            }
            self.judged.insert(at);
        }
        Ok(judged)
    }
}

/// Whether this answer is one its caller was told: no answer of the front's request it was asked for, when its caller
/// was told nothing (`Judge::told_nothing`), and else the last ask of its actor its own request made, which the front
/// answered its caller by (`the_callers`). An ask no request at a front made is its own caller's answer.
fn told_its_caller(heard: &[Heard], (at, one): (usize, &Heard), told_nothing: &[usize]) -> bool {
    if told_nothing.contains(&at) {
        return false;
    }
    let Some(caller) = one.front_request else {
        return true;
    };
    !heard.iter().any(|later| {
        later.front_request == Some(caller) && later.actor == one.actor && later.sent_after_the_end_of(one)
    })
}

/// The audit after the storm: one look, which must hold a receipt to the bucket.
pub fn after_the_storm(run: &Run) -> Result<(), Failure> {
    let fails = |message: String| Failure {
        seed: run.sim.seed(),
        transition: run.sim.world().transition(),
        message: format!(
            "the audit ({}; S-LOG-02 in part: a confirmed commit is in storage): {message}",
            COVERS.join(", ")
        ),
        trace: run.sim.trace_hash(),
    };
    let sim = &run.sim;
    let judged = Audit::default()
        .look((&run.judge.heard, &run.judge.told_nothing), |actor| {
            sim.rebuilt_rows(actor)
        })
        .map_err(fails)?;
    if judged.receipts == 0 {
        return Err(fails(format!(
            "its look after the storm held no receipt to the bucket: {judged:?}"
        )));
    }
    Ok(())
}

/// The audit again at the run's end (`Judge::at_the_end`): after a storm's quiet phase, and at a written schedule's
/// end. By the same rules, every answer the client heard, the quiet phase's among them (each open ask's settling
/// repeat, and each actor's write it decided), held to the bucket as the end look's snapshot rebuilt it. So a receipt
/// the quiet phase hears is held to the bucket too, and a storm's receipt is held again after the quiet phase. Only the
/// commit a later ask under a refused or failed write's key was told `Applied` at is not held against that write (the
/// module's doc says why). It asks no floor of its own: the look after the storm holds that.
pub fn after_the_quiet_phase(seen: &Snapshot) -> Result<(), String> {
    let mut audit = Audit {
        judged: BTreeSet::new(),
        after_the_quiet_phase: true,
    };
    audit
        .look((Sees::heard(seen), seen.told_nothing_at()), |actor| seen.rebuilt(actor))
        .map(drop)
        .map_err(|message| format!("the audit after the quiet phase ({}): {message}", COVERS.join(", ")))
}
