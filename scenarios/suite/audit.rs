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
//! - **A refused or failed write committed nothing (S-COMMIT-02).** When the client heard one, the rebuilt log holds
//!   no applied commit under its key. One commit is not held against it, at either look: one that a later ask's own
//!   run made, that is, every run its node's report said committed the row the bucket holds at that position, byte for
//!   byte, served the call of an ask under its key sent after that answer's end was heard (`MadeBy`, from each run's call as its message's name on the network says:
//!   `temper_sim::Event::Committed`'s `call`), whatever that ask was told, `Unknown` among them (DST-FINDINGS 229).
//!   Never by timing alone: a run of the refused or failed ask's own call, a late copy of its frame among them, and a
//!   run whose call can't be told are held against it. A refused or failed try keeps no key, and its caller asks again under the same key,
//!   within the storm by the one client's tries (a handler that failed on a node's disk, its request asked again and
//!   committed on another node: DST-FINDINGS 201) and in the quiet phase for every keyed write the storm left with no
//!   answer, which may then commit. A later ask told `Replayed` onto that commit is no such ask: its run made no
//!   commit, so the refused or failed answer is held to it. Nor is the commit of another write under the same key
//!   (the commits storm's key-again step sends one under a move's key: decision 208) held against a write refused as
//!   that key's conflict (S-COMMIT-03: "the same key with a different action, params or principal is a typed
//!   conflict"), and only where the bucket and what the client heard show the commit is not the refused write's and was
//!   in the log when the conflict was decided: it is the one applied commit under the key, and another write under that
//!   key, of the commit's action and of the principal the commit and the refused write both hold, was told a receipt at
//!   the commit's position, either heard before the refused write was sent or with the refusal reflecting that position
//!   or a later one (the reflected position held first to the rebuilt log, as a read's is), whichever of the two writes
//!   the key-again step sent (its write may take the key while the move's own is still open, and the move's own, asked
//!   again, is then the key's conflict: seeds 1 and 33 at 7a and its waits); or the refused write is the one the
//!   key-again step sent, or a repeat of it (`Judge::other_writes`), and the commit holds another action than its own.
//!   A refusal of a write that reflects a position reflects one the rebuilt log holds (S-LOG-02), whether or not it is
//!   a conflict. Two applied commits under one key never pass so (a key commits at most once, S-COMMIT-03), and no
//!   other refusal does: a conflict with none of these proofs, or a write refused as bad input under a committed key
//!   (the kernel checks input before the key, an open question: DST-FINDINGS 232), is held to the bucket as any refusal
//!   is.
//!   plants/S-COMMIT-02/a-key-conflict-that-commits-anyway.patch puts a conflict's own commit in production, and
//!   `a_repeat_gets_its_first_receipt` meets it first, as the key's second commit shows (run/logs/storms/plant7a-1*.log
//!   in the records). Such a conflict, held, counts among the refusals.
//! - **A read reflects only what is confirmed (S-LOG-02).** A read's or a page's answer that reflects a position
//!   reflects one the rebuilt log holds. The storm's read step (`Run::a_read`) asks reads through the nodes' fronts;
//!   this counts what it judges, and the run's end says the counts. A platform log's read is held by its own reply's
//!   form (`PlatformReply`, whose `read` names each position of each platform log it decided on), each position at its
//!   log; one naming none claims nothing, and is counted so; a reply that does not read as a platform log's, or that
//!   answers a read as a commit, fails the audit. A record's read reply is another form, and a platform's reply read
//!   as one would claim a position its log never named.
//! - **What a checkpoint took out (S-LOG-10).** A record actor's log may be taken out before its one checkpoint: where
//!   its rebuilt log's first commit is at P past 0 and its rows hold `checkpoint/P` and no other checkpoint row
//!   (`taken_out_before`), a receipt, a refusal's reflected position or a read at a position before P has no commit
//!   left to be held to, and is counted by name (`AuditCounts::taken_out`), not judged. At P or past it, and in any log
//!   with no such checkpoint, every rule holds as above. (t-v2-actor-db-cap.)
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
//! read, and an ask that ended with nothing heard. The look after the quiet phase must hold a receipt among the answers
//! heard in the quiet phase (not the storm's, held again), once the quiet phase has asked again every storm move whose
//! caller was told nothing (`Storm::asks_again_in_the_quiet`, decision 208; every storm since task t-v2-dst-liveness),
//! so a storm that committed nothing even once its faults stopped is no pass, and that failure says the counts. The
//! look after the storm, under the faults, holds no floor: SPEC promises progress once a cluster heals, not under any
//! mix of faults. Each seed says both looks' receipts, on one line at the run's end. A pass says nothing more than the
//! storm's trace.
//!
//! The read rule's plant, an independent hand's (plants/S-LOG-02/a-platform-read-names-the-next-position.patch, the
//! plant writer's): a platform decision names the position after its log's last commit as what it read. At storm seed
//! 16 the audit catches it by name ("cluster-platform: the client heard a platform read reflecting position 7 of
//! cluster-platform, and the bucket's log of cluster-platform holds 7 commits"), and the seed passes without it.
//! check = "a_storm_holds_every_invariant"
//! covers = ["S-LOG-02"] owner = "dstp-B"
//! route = "dst"
//!
//! On the commits storm the same audit holds S-COMMIT-02 ("a write is refused or failed only when nothing of its move
//! was committed"): a write the client heard refused or failed whose move the bucket holds applied breaks it. Its
//! plant, an independent hand's (plants/S-COMMIT-02/handler-failed-under-a-committed-key-told-failed.patch,
//! v2-hotpath's, DST-FINDINGS 291): a retry under a key an earlier try committed, whose own handler meets a store fault, is told
//! Failed. At commits storm seed 2 the audit catches it ("the client heard storm-25 refused or failed, and the bucket
//! holds its move applied at 0"), and the seed passes without it.
//! check = "commits_and_logs_hold_through_a_storm"
//! covers = ["S-COMMIT-02"] owner = "suite-commit-log"
//! route = "dst"
use std::collections::{BTreeMap, BTreeSet};

use temper_kernel::Row;
use temper_kernel::claims::GrantedMove;
use temper_kernel::commit::{AskedOfASet, CommitKey, CommitRecord, Conditional, MoveReply, MoveRequest, RefusedFor};
use temper_kernel::log::{LOG_PREFIX, log_key};
use temper_kernel::outcome::{ReadOutcome, WriteOutcome};
use temper_kernel::platform::{PlatformReply, PlatformRequest};
use temper_sim::{Event, Failure};

use super::inv_no_gap::view_starts_at;
use super::invariant::{CHECKPOINT_ROWS, Heard, Sees, Snapshot, TRIM_WAIT_ROWS};
use super::storm::Run;
use temper_kernel::asks::Asks;

/// What this holds of SPEC.
const COVERS: [&str; 2] = ["S-LOG-02", "S-COMMIT-02"];

/// An actor's rebuilt log now, by position, and where a checkpoint starts it past 0, named for clippy's type_complexity.
/// Added for t-v2-actor-db-cap.
type RebuiltFrom = (Option<BTreeMap<u64, Vec<u8>>>, Option<u64>);

/// One actor's rows as the bucket's files rebuild them, by temperd's own reader (`Sim::rebuilt_rows`): none while its
/// files rebuild to no database yet, and an error if they don't read.
pub type Rebuilt = temper_sim::Rows;

/// How much a look judged, by rule, and how much it could not.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AuditCounts {
    /// Receipts held to a commit the bucket holds.
    pub receipts: u64,
    /// Refused or failed writes held to no applied commit.
    pub refusals: u64,
    /// Reads and pages held to a position the bucket holds, a platform log's reads among them.
    pub reads: u64,
    /// A platform log's reads whose reply names no position of any log: they claim nothing.
    pub claim_nothing: u64,
    /// Writes whose request names no key the kernel's forms read or whose end is unknown, answers the read rule can't
    /// read (but a platform log's, which fails the audit), and asks that ended with nothing heard.
    pub unjudged: u64,
    /// Receipts, refusals and reads at a position before the one checkpoint of their actor's rebuilt log, which took the
    /// commits there out (S-LOG-10, `taken_out_before`): no commit there is left to hold them to. Added for
    /// t-v2-actor-db-cap.
    pub taken_out: u64,
}

/// The position P a record actor's rebuilt log starts at when a checkpoint took out the commits before it: its first
/// commit is at P past 0 and its rows hold `checkpoint/P` and no other checkpoint row (S-LOG-10; inv_no_gap's
/// `view_starts_at`, the one rule). `None` for any other log, so an answer at a position it lacks fails as before. Added
/// for t-v2-actor-db-cap.
fn taken_out_before(actor: &str, rows: &[Row], log: &BTreeMap<u64, Vec<u8>>) -> Option<u64> {
    let first = *log.keys().next().filter(|first| **first != 0)?;
    let ends = [commit_at(log, first)?, commit_at(log, *log.keys().next_back()?)?];
    let checkpoints: Vec<Vec<u8>> = rows
        .iter()
        .filter(|(key, _)| key.starts_with(CHECKPOINT_ROWS) || key.starts_with(TRIM_WAIT_ROWS))
        .map(|(key, _)| key.clone())
        .collect();
    (view_starts_at(actor, &ends, &checkpoints) == Ok(first)).then_some(first)
}

/// Which runs committed each row of each actor's log, by the actor and the row's key: each run as the client's call
/// whose message it served, or `None` for one no client's send started or whose call can't be told
/// (`temper_sim::Event::Committed`'s `call`), with the bytes it wrote there. Its node's report said each committed
/// (`Judge::made_by`). Runs on several nodes may write one position's row, a lost node's among them, and the bucket
/// holds one of them: the bytes say which.
pub type MadeBy = BTreeMap<(String, Vec<u8>), Vec<(Option<u64>, Vec<u8>)>>;

/// What the audit has looked at so far: the answers, by their place in what the client heard.
#[derive(Debug, Default)]
pub struct Audit {
    judged: BTreeSet<usize>,
    /// The writes the key-again step sent as another write under a move's key, in the kernel's form
    /// (`another_writes`).
    other_writes: Vec<Vec<u8>>,
    /// Which calls' runs committed each row (`MadeBy`), so a refused or failed write's key is excused only a commit a
    /// later ask's own run made.
    made_by: MadeBy,
}

impl Audit {
    /// An audit that knows which writes the storm sent as another write under a move's key (`Judge::other_writes`), and
    /// which calls' runs committed each row (`Judge::made_by`).
    #[must_use]
    pub const fn of_the_storm(other_writes: Vec<Vec<u8>>, made_by: MadeBy) -> Self {
        Self {
            judged: BTreeSet::new(),
            other_writes,
            made_by,
        }
    }
}

/// The call an ask went as, as its end said: none for an ask that ended with nothing heard.
fn call_of(heard: &Heard) -> Option<u64> {
    match heard.ended.as_ref()? {
        Event::Answered { call, .. } | Event::NotAnswered { call, .. } => Some(*call),
        _ => None,
    }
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

/// The caller's move a body asks, by the kernel's own forms for one: as it came, under a condition, with the grants of
/// its claims, or asked of its record's set.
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
    request_of(&AskedOfASet::from_bytes(body).ok()?.asked)
}

/// Whether two moves are one write as S-COMMIT-03 tells writes apart under one key: by the action (its record's type and
/// its name), the record, the params as asked (`MoveRequest::asked`, or as sent where it says none), and the principal.
fn one_write(one: &MoveRequest, other: &MoveRequest) -> bool {
    one.set == other.set
        && one.action == other.action
        && one.record == other.record
        && one.asked.as_ref().unwrap_or(&one.input) == other.asked.as_ref().unwrap_or(&other.input)
        && one.principal == other.principal
}

/// The position the client heard this ask told a receipt at, the first (`Applied`) or a repeat's (`Replayed`).
fn receipt_at(heard: &Heard) -> Option<u64> {
    let Some(Event::Answered { reply, .. }) = heard.ended.as_ref() else {
        return None;
    };
    match MoveReply::from_bytes(reply) {
        Ok(MoveReply::Applied { position } | MoveReply::Replayed { position }) => Some(position),
        _ => None,
    }
}

/// Whether the bucket shows the commit under this key is another write's than this ask's (S-COMMIT-03 keeps each
/// commit's key with its action, a digest of its params and its principal): it is the one applied commit under the key
/// in this log, and either some other ask the client sent under that key on that actor, of another write than this one,
/// of the commit's action and of its principal, which is this ask's own too, was told a receipt (`Applied` or
/// `Replayed`) at that commit's position, and the commit was in the log before this ask was decided, by one of two
/// proofs: that receipt was heard before this ask was sent, or this refusal reflects the commit's position or a later
/// one (`reflected`, which the audit has held to the rebuilt log before this reads it, so the conflict was decided on a
/// log that held the commit), whichever of the two writes the key-again step sent (`Run::a_key_again`: its write may
/// take the key while the move's own is still open); or this ask is of the write the key-again step sent as another
/// write under the key, by that key and by its record type, action, record, input and principal, however often it was
/// asked (the quiet phase's repeats of it among them; `other_writes`, `Judge::other_writes`), and the commit holds
/// another action than this write's (every try and repeat of one write keeps its action, so the bucket itself shows the
/// commit is not this write's move). A commit of another principal alone shows nothing, and a receipt for one of
/// another principal than this ask's proves nothing: each try is signed again and resolved by the authenticator it reaches, so
/// an earlier send of this same write may have committed under another principal. The params' digest is the kernel's
/// own, which no judge here computes again (inv_commit.rs). The second proof asks no order of the receipt, and that is
/// no loosening. The order put the commit in the log before this ask was sent. That ruled out a conflict decided before
/// the commit existed, which the refusal's reflected position, held to the rebuilt log, rules out as well. It also
/// ruled out a commit made after this ask was sent, by this ask or by an earlier send of its write still on its way,
/// which the reflected position does not. Such a commit is this write's only if the other write's receipt is not its
/// own. With that receipt its own, the commit is not this write's move, which is all S-COMMIT-02 asks of a refusal.
/// Whether a receipt is its own write's rests on the kernel's params digest (inv_commit.rs): the first proof rests on
/// it for a commit made before this ask was sent, the second for one made after as well. Any other refusal as the key's
/// conflict is held to the bucket as any refusal is.
fn another_writes(
    log: &BTreeMap<u64, Vec<u8>>,
    key: &str,
    (one, heard, reflected): (&Heard, &[Heard], Option<u64>),
    other_writes: &[Vec<u8>],
) -> bool {
    let Some(own) = request_of(&one.body) else {
        return false;
    };
    let applied: Vec<CommitRecord> = log
        .values()
        .filter_map(|row| CommitRecord::from_row(row).ok())
        .filter(|commit| matches!(&commit.key, CommitKey::Caller(sent) if sent == key) && commit.refused.is_none())
        .collect();
    let [commit] = applied.as_slice() else {
        return false;
    };
    // This ask is one the key-again step sent, or a repeat of it, by its write (its record type, action, record, input
    // and principal) and its key. Each try and repeat of one write keeps its action, so a commit of another action is
    // not this write's move: the rebuilt bucket itself shows that commit is another write's, and the conflict is right
    // with no receipt needed. It holds only for the storm's marked key-again writes and their repeats, whose write the
    // storm knows; any other refusal needs a receipt below. Its principal is not so held: each try is signed again and
    // resolved by the authenticator it reaches.
    let marked = other_writes
        .iter()
        .filter_map(|body| request_of(body))
        .any(|marked| marked.key == own.key && one_write(&marked, &own));
    if marked && commit.action != own.action {
        return true;
    }
    // Of either write under the key: another write's receipt at the commit's position, heard before this ask was sent,
    // or heard at any time where this refusal reflects that position or a later one, held to the rebuilt log above; the
    // commit's principal this ask's own as well as that write's, so a send of this same write that an authenticator resolved to
    // another principal is never taken for another write.
    let decided_on_it = reflected.is_some_and(|at| at >= commit.position);
    heard.iter().any(|other| {
        let Some(asked) = request_of(&other.body) else {
            return false;
        };
        other.id != one.id
            && other.actor == one.actor
            && asked.key == key
            && !one_write(&asked, &own)
            && receipt_at(other) == Some(commit.position)
            && (one.sent_after_the_end_of(other) || decided_on_it)
            && commit.action == asked.action
            && commit.principal == asked.principal
            && commit.principal == own.principal
    })
}

/// An actor's log as these rows hold it, by position, each commit as its row's bytes.
pub(super) fn log_of(actor: &str, rows: &[Row]) -> Result<BTreeMap<u64, Vec<u8>>, String> {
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
    /// One look: every answer the client has heard and this has not looked at is held to the bucket as it stands now.
    /// `heard` is each ask the client finished, in order; `rebuilt` gives an actor's rows as the bucket's files rebuild
    /// them.
    pub fn look(&mut self, heard: &[Heard], rebuilt: impl Fn(&str) -> Rebuilt) -> Result<AuditCounts, String> {
        self.look_apart(heard, heard.len(), rebuilt).map(|[before, _]| before)
    }

    /// One look, as `look`, which holds every answer by the same rules (a refusal's by later asks under its key among
    /// them), and counts apart what it judged of the answers heard before `from` and of those from `from` on.
    pub fn look_apart(
        &mut self,
        heard: &[Heard],
        from: usize,
        rebuilt: impl Fn(&str) -> Rebuilt,
    ) -> Result<[AuditCounts; 2], String> {
        let mut counts = [AuditCounts::default(); 2];
        type LogNow = Option<(BTreeMap<u64, Vec<u8>>, Option<u64>)>;
        let mut now: BTreeMap<String, LogNow> = BTreeMap::new();
        // Each actor's rebuilt log, and where a checkpoint took out the commits before its start (`taken_out_before`).
        let mut log_and_start = |actor: &str| -> Result<LogNow, String> {
            if let Some(log) = now.get(actor) {
                return Ok(log.clone());
            }
            let log = match rebuilt(actor)? {
                Some(rows) => {
                    let log = log_of(actor, &rows)?;
                    let start = taken_out_before(actor, &rows, &log);
                    Some((log, start))
                }
                None => None,
            };
            now.insert(actor.to_owned(), log.clone());
            Ok(log)
        };
        let mut log_now = |actor: &str| -> Result<RebuiltFrom, String> {
            let log = log_and_start(actor)?;
            let start = log.as_ref().and_then(|(_, start)| *start);
            Ok((log.map(|(log, _)| log), start))
        };
        let empty = BTreeMap::new();
        for (at, one) in heard.iter().enumerate() {
            if self.judged.contains(&at) {
                continue;
            }
            let judged = &mut counts[usize::from(at >= from)];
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
            let (log, start) = log_now(actor)?;
            let held = log.as_ref().unwrap_or(&empty);
            // A position before the one checkpoint its log starts at: the commit there was taken out (S-LOG-10).
            let taken_out = |position: u64| start.is_some_and(|start| position < start);
            let none = |what: String| format!("{what}, and {actor}'s files in the bucket rebuild to no database");
            if let (false, Some(outcome)) = (one.is == Asks::Nothing, event.write_outcome()) {
                let Some(key) = key_of(body) else {
                    judged.unjudged = judged.unjudged.saturating_add(1);
                    self.judged.insert(at);
                    continue;
                };
                match outcome {
                    WriteOutcome::Committed { receipt } if taken_out(receipt.position) => {
                        judged.taken_out = judged.taken_out.saturating_add(1);
                    }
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
                        // The position a refusal reflects of its actor's log is held to the rebuilt log, as an answer's
                        // to a read is (S-LOG-02: no answer reflects a move before it is confirmed), before anything
                        // below reads it.
                        let reflected = match &outcome {
                            WriteOutcome::Refused { reflects, .. } => reflects.position,
                            _ => None,
                        };
                        if let Some(position) = reflected {
                            let heard =
                                format!("{actor}: the client heard {key} refused, reflecting position {position}");
                            if log.is_none() {
                                return Err(none(heard));
                            }
                            if !held.contains_key(&position) && !taken_out(position) {
                                return Err(format!(
                                    "{heard}, and the bucket's log holds {} commits, to {:?}",
                                    held.len(),
                                    held.keys().next_back()
                                ));
                            }
                        }
                        // The commit under its key may be a later ask's own: every run that committed the row the
                        // bucket holds there, byte for byte, served the call of an ask under that key, sent after this
                        // one's end was heard, whatever that ask was told (DST-FINDINGS 229: a later try told Unknown
                        // made it). A run of this ask's own call, a run no client's call can be told for, and a later
                        // ask told Replayed onto the commit (its run made none) are no such ask. A row no reported
                        // commit made is excused nothing.
                        let made_later = |applied: u64| {
                            let held_row = held.get(&applied);
                            let mut runs = self
                                .made_by
                                .get(&(actor.to_owned(), log_key(applied)))
                                .into_iter()
                                .flatten()
                                .filter(|(_, row)| Some(row) == held_row)
                                .map(|(call, _)| *call)
                                .peekable();
                            runs.peek().is_some()
                                && runs.all(|run| {
                                    run.is_some_and(|call| {
                                        heard.iter().any(|later| {
                                            later.sent_after_the_end_of(one)
                                                && later.actor == one.actor
                                                && key_of(&later.body).as_ref() == Some(&key)
                                                && call_of(later) == Some(call)
                                        })
                                    })
                                })
                        };
                        // Or another write's: refused as its key's conflict (S-COMMIT-03), where the bucket shows the one
                        // applied commit under the key is another write's and not this one's (`another_writes`). Then
                        // this write's own move committed nothing, which is what S-COMMIT-02 holds it to. A conflict
                        // whose commit under the key the bucket can't tell from this write's own is held to it as any
                        // other refusal.
                        let a_conflict = matches!(
                            outcome,
                            WriteOutcome::Refused {
                                reason: RefusedFor::KeyConflict,
                                ..
                            }
                        );
                        match applied_under(held, &key) {
                            Some(applied) if made_later(applied) => {
                                judged.unjudged = judged.unjudged.saturating_add(1);
                            }
                            Some(_)
                                if a_conflict
                                    && another_writes(held, &key, (one, heard, reflected), &self.other_writes) =>
                            {
                                judged.refusals = judged.refusals.saturating_add(1);
                            }
                            Some(applied) => {
                                let runs: Option<Vec<(Option<u64>, bool)>> =
                                    self.made_by.get(&(actor.to_owned(), log_key(applied))).map(|runs| {
                                        runs.iter()
                                            .map(|(call, row)| (*call, held.get(&applied) == Some(row)))
                                            .collect()
                                    });
                                let later: Vec<(Option<u64>, bool)> = heard
                                    .iter()
                                    .filter(|later| {
                                        later.actor == one.actor && key_of(&later.body).as_ref() == Some(&key)
                                    })
                                    .map(|later| (call_of(later), later.sent_after_the_end_of(one)))
                                    .collect();
                                return Err(format!(
                                    "{actor}: the client heard {key} refused or failed, and the bucket holds its move \
                                     applied at {applied}: {outcome:?} (its call {:?}; the runs that committed that row \
                                     served calls, each with whether it wrote the row the bucket holds, {runs:?}; the asks under its key, by call and whether sent after its \
                                     end: {later:?})",
                                    call_of(one)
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
            // A platform log's read is answered by its own reply, which names each position of each platform log the read
            // decided on (`PlatformReply`'s `read`, S-LOG-11): it is held at the positions of the log asked, and one that
            // names none claims nothing of it. A record's read reply is another form, which the platform's must not be
            // read as.
            if PlatformRequest::from_bytes(body).is_ok() {
                let Event::Answered { reply, .. } = event else {
                    judged.unjudged = judged.unjudged.saturating_add(1);
                    self.judged.insert(at);
                    continue;
                };
                let read = match PlatformReply::from_bytes(reply) {
                    Ok(PlatformReply::Found { read, .. } | PlatformReply::Refused { read, .. }) => read,
                    Ok(PlatformReply::Applied { position, .. }) => {
                        return Err(format!(
                            "{actor}: the client heard a platform read answered as a commit at {position}, where a \
                             read commits nothing"
                        ));
                    }
                    Err(why) => {
                        return Err(format!(
                            "{actor}: the client heard a platform read answered with a reply that does not read as a \
                             platform log's: {why:?}"
                        ));
                    }
                };
                if read.is_empty() {
                    judged.claim_nothing = judged.claim_nothing.saturating_add(1);
                    self.judged.insert(at);
                    continue;
                }
                // Each position the reply names is held at the log it names: a read's names only the log asked today,
                // and one naming another would be held there too.
                for one in &read {
                    let heard = format!(
                        "{actor}: the client heard a platform read reflecting position {} of {}",
                        one.position, one.log
                    );
                    let Some(rows) = log_now(&one.log)?.0 else {
                        return Err(format!(
                            "{heard}, and {}'s files in the bucket rebuild to no database",
                            one.log
                        ));
                    };
                    if !rows.contains_key(&one.position) {
                        return Err(format!(
                            "{heard}, and the bucket's log of {} holds {} commits, to {:?}",
                            one.log,
                            rows.len(),
                            rows.keys().next_back()
                        ));
                    }
                }
                judged.reads = judged.reads.saturating_add(1);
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
                if taken_out(position) {
                    judged.taken_out = judged.taken_out.saturating_add(1);
                    self.judged.insert(at);
                    continue;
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
        Ok(counts)
    }
}

/// The audit after the storm: one look, under the faults, which holds every answer the client heard to the bucket and
/// counts the receipts it held. It holds no floor: the floor is held after the quiet phase (`after_the_quiet_phase`),
/// once the faults have stopped, as SPEC promises progress once a cluster heals.
pub fn after_the_storm(run: &mut Run) -> Result<(), Failure> {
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
    let judged = Audit::of_the_storm(run.judge.other_writes.clone(), run.judge.made_by.clone())
        .look(&run.judge.heard, |actor| sim.rebuilt_rows(actor))
        .map_err(fails)?;
    run.judge.under_faults = Some(UnderFaults {
        heard: run.judge.heard.len(),
        receipts: judged.receipts,
    });
    Ok(())
}

/// What the audit's look after the storm saw, under the faults: how many answers the client had heard by then, and how
/// many receipts it held to the bucket.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnderFaults {
    pub heard: usize,
    pub receipts: u64,
}

/// The audit's floor for a storm that asks again in its quiet phase (`Storm::asks_again_in_the_quiet`), at the run's
/// end: of the answers the client heard once the faults stopped (the quiet phase's), its look after the quiet phase,
/// which has asked again every storm move whose caller was told nothing, holds a receipt to the bucket, so a run that
/// committed nothing once its faults stopped is no pass, however much it committed under them.
fn the_floor_after_the_quiet_phase(healed: AuditCounts) -> Result<(), String> {
    if healed.receipts == 0 {
        return Err(format!(
            "the audit after the quiet phase ({}; S-LOG-02 in part: a confirmed commit is in storage): of the answers \
             the client heard in the quiet phase, its look held no receipt to the bucket: {healed:?}",
            COVERS.join(", ")
        ));
    }
    Ok(())
}

/// The audit again at the run's end (`Judge::at_the_end`): after a storm's quiet phase, and at a written schedule's
/// end. By the same rules, every answer the client heard, the quiet phase's among them (each open ask's settling
/// repeat, and each actor's write it decided), held to the bucket as the end look's snapshot rebuilt it. So a receipt
/// the quiet phase hears is held to the bucket too, and a storm's receipt is held again after the quiet phase. As at
/// the look after the storm, a commit is not held against a refused or failed write when only runs serving later asks
/// under its key wrote the row the bucket holds (the module's doc says why). It asks a floor of its own only of a storm
/// that asks again in its quiet phase (`holds_its_floor`, `the_floor_after_the_quiet_phase`), of the answers heard
/// after the first `heard_under_faults` (the look after the storm's, `UnderFaults::heard`; none for a written
/// schedule); of any other, the look after the storm holds that. What it gives is how much it judged, by rule, of the
/// answers heard under the faults and of those heard after them, and apart from them what the floor found, so its
/// caller says the seed's receipts whether the floor held or not.
pub fn after_the_quiet_phase(
    seen: &Snapshot,
    holds_its_floor: bool,
    (other_writes, made_by): (&[Vec<u8>], &MadeBy),
    heard_under_faults: usize,
) -> Result<([AuditCounts; 2], Result<(), String>), String> {
    let [under, after] = Audit::of_the_storm(other_writes.to_vec(), made_by.clone())
        .look_apart(Sees::heard(seen), heard_under_faults, |actor| seen.rebuilt(actor))
        .map_err(|message| format!("the audit after the quiet phase ({}): {message}", COVERS.join(", ")))?;
    let floor = if holds_its_floor {
        the_floor_after_the_quiet_phase(after)
    } else {
        Ok(())
    };
    Ok(([under, after], floor))
}
