//! `checks/49-status-timers` (S-WORK-01, decision 191 (p) item 4): a timer declared on a status, through the one
//! generator, the one loader, the one step and the kernel machine, on a whole app, through the seam. What this program
//! stands in for is what a shell does: the rows behind a transaction, what its timers heard, and the deliveries it
//! makes of what they heard.
//!
//! The script builds this file against v2's crates and runs it. Exit 1 is a broken rule, and anything else that
//! stops it exits 2.

#[path = "../one-authorizer/with_authorizer.rs"]
mod with_authorizer;

use std::collections::BTreeMap;
use std::process::ExitCode;

use temper_check::loader::{BundleFile, load};
use temper_check::loader_checks::{Ceilings, LoaderRefusal, Problem, check_app};
use temper_ir::kinds::App;
use temper_ir::kinds::action::FollowOn;
use temper_ir::kinds::converter::Converter;
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::record::{Field, Record};
use temper_ir::kinds::timer::{Timer, TimerWhen};
use temper_ir::schema::{InputKey, InputSource};
use temper_ir::values::Type;
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::limits::{Caps, DESTINATION_DEADLINE_CEILING};
use temper_ir::values::{Int, Name, OpaqueId, Time, Value};
use temper_kernel::caller::CauseStanding;
use temper_kernel::commit::{
    CommitRecord, MoveMachine, MoveReply, MoveRequest, Serving, checkpoint_of, checkpoint_position, dedup_buckets_of,
};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::read_models::{CHECKPOINT_PREFIX, DEDUP_BUCKET_PREFIX, dedup_bucket_key};
use temper_kernel::{ActorMachine, DueTimer, MachineError, Row, Txn};
use temper_step::{Planned, TransitionTable};
use with_authorizer::with_authorizer;

const WAITS: &str = include_str!("waits.qnt");
/// The storm's waits (scenarios/suite/apps/waits.qnt), which its crate reads with no marked part, as relay.qnt is read,
/// since a marked part's primed Quint variables read to checks/41-crate-graph as a Rust literal that never closes.
const STORM_WAITS: &str = include_str!("../../scenarios/suite/apps/waits.qnt");
const HMAC_VERIFY: &str = include_str!("../../scenarios/suite/apps/hmac_verify.rs");
const TOKEN_VERIFY: &str = include_str!("../../scenarios/suite/apps/token_verify.rs");
const TIMER: &str = "lapsing";
const FIRES: &str = "lapse";
const WAIT_MS: u64 = 30_000;
const STARTS_AT_MS: u64 = 10_000;

/// What a check here could not do, which is no finding.
struct Stopped(String);

impl From<MachineError> for Stopped {
    fn from(why: MachineError) -> Self {
        Self(format!("the real machine could not go on: {why:?}"))
    }
}

/// What the machine asked of the seam's timers.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Heard {
    Set { name: String, deadline_ms: u64, payload: Vec<u8> },
    Cancel { name: String },
}

/// One actor's rows behind the transaction, and what its timers heard in this run.
#[derive(Clone, Default)]
struct Seam {
    rows: BTreeMap<Vec<u8>, Vec<u8>>,
    now_ms: u64,
    heard: Vec<Heard>,
}

impl Txn for Seam {
    fn in_files(&self) -> Result<temper_kernel::InFiles, temper_kernel::MachineError> {
        Ok(temper_kernel::InFiles::AT_ONCE)
    }

    fn now(&self) -> u64 {
        self.now_ms
    }
    fn epoch(&self) -> u64 {
        1
    }
    fn get(&mut self, key: &[u8]) -> Result<Option<Vec<u8>>, MachineError> {
        Ok(self.rows.get(key).cloned())
    }
    fn put(&mut self, key: &[u8], value: &[u8]) -> Result<(), MachineError> {
        self.rows.insert(key.to_vec(), value.to_vec());
        Ok(())
    }
    fn delete(&mut self, key: &[u8]) -> Result<(), MachineError> {
        self.rows.remove(key);
        Ok(())
    }
    fn list(&mut self, prefix: &[u8], start: &[u8], most: usize) -> Result<Vec<Row>, MachineError> {
        let under = self.rows.iter().filter(|(key, _)| key.starts_with(prefix) && key.as_slice() >= start);
        Ok(under.take(most).map(|(key, value)| (key.clone(), value.clone())).collect())
    }
    fn send(&mut self, _to: &str, _id: u64, _body: Vec<u8>) -> Result<(), MachineError> {
        Ok(())
    }
    fn set_timer(&mut self, name: &str, deadline_ms: u64, payload: &[u8], _retries: u32) -> Result<(), MachineError> {
        self.heard.push(Heard::Set {
            name: name.to_string(),
            deadline_ms,
            payload: payload.to_vec(),
        });
        Ok(())
    }
    fn cancel_timer(&mut self, name: &str) -> Result<(), MachineError> {
        self.heard.push(Heard::Cancel { name: name.to_string() });
        Ok(())
    }
}

/// Each checkpoint row a run left that is not its log's fold: a broken rule, kept even if what follows the bad row
/// stops the run, so the stop it causes cannot hide it.
static WRONG_CHECKPOINTS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// One record's actor: the kernel machine serving the app, and the seam it runs on.
struct Actor {
    machine: MoveMachine,
    seam: Seam,
    record: String,
    moves: usize,
    /// The app it serves, which a checkpoint row is folded under.
    app: App,
    /// Every commit its runs wrote, from its first: what a checkpoint row is the fold of (S-LOG-10).
    log: Vec<CommitRecord>,
}

/// What one run of the machine left: the commits it wrote, and what the seam's timers heard.
struct Ran {
    reply: Option<MoveReply>,
    commits: Vec<CommitRecord>,
    heard: Vec<Heard>,
}

fn name(text: &str) -> Result<Name, Stopped> {
    Name::parse(text).map_err(|why| Stopped(format!("{text} is no name: {why:?}")))
}

fn person() -> Principal {
    Principal::verified(CallerKind::Person, OpaqueId::new("person".to_string()), Some(OpaqueId::new("person".to_string())))
}

fn time_of(ms: u64) -> Time {
    Time(Int::from_i128(i128::from(ms)))
}

/// The fixture through the one loader, as an author's file is admitted.
fn loaded(text: &str) -> Result<App, String> {
    let files = [
        BundleFile {
            path: "waits.qnt".to_string(),
            text: text.to_string(),
        },
        BundleFile {
            path: "hmac_verify.rs".to_string(),
            text: HMAC_VERIFY.to_string(),
        },
        BundleFile {
            path: "token_verify.rs".to_string(),
            text: TOKEN_VERIFY.to_string(),
        },
    ];
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    load(&files, &ceilings)
        .map(|admitted| admitted.ir)
        .map_err(|why| format!("{why:?}"))
}

impl Actor {
    fn of(app: &App, record: &str) -> Self {
        let serving = Serving {
            bundle: "a fixture's bundle".to_string(),
            control_position: 0,
        };
        Self {
            machine: with_authorizer(TransitionTable::new(app.clone()), serving),
            seam: Seam {
                now_ms: STARTS_AT_MS,
                ..Seam::default()
            },
            record: record.to_string(),
            moves: 0,
            app: app.clone(),
            log: Vec::new(),
        }
    }

    /// What this run wrote to the log, read as commits. The other rows a run may leave are the actor's checkpoint
    /// (S-LOG-10) and its dedup bucket rows, and only as exactly the fold of its log through the commit the key names.
    fn commits_since(&mut self, before: &BTreeMap<Vec<u8>, Vec<u8>>) -> Result<Vec<CommitRecord>, Stopped> {
        let mut commits = Vec::new();
        let mut checkpoints = Vec::new();
        let mut buckets = Vec::new();
        for (key, row) in &self.seam.rows {
            // Skip only a row this run left as it was: a dedup bucket's row is written again in place.
            if before.get(key) == Some(row) {
                continue;
            }
            if key.starts_with(CHECKPOINT_PREFIX) {
                checkpoints.push((key.clone(), row.clone()));
                continue;
            }
            if key.starts_with(DEDUP_BUCKET_PREFIX) {
                buckets.push((key.clone(), row.clone()));
                continue;
            }
            if !key.starts_with(LOG_PREFIX) {
                return Err(Stopped(format!("a run left a row beside the log: {key:?}")));
            }
            commits.push(CommitRecord::from_row(row)?);
        }
        self.log.extend(commits.iter().cloned());
        // A dedup bucket row is written only with the checkpoint, so it is exactly that bucket's row in the fold of
        // the log through the checkpoint this run left.
        let through = checkpoints.iter().filter_map(|(key, _)| {
            std::str::from_utf8(&key[CHECKPOINT_PREFIX.len()..]).ok().and_then(|digits| digits.parse::<usize>().ok())
        });
        let folded: BTreeMap<Vec<u8>, Vec<u8>> = through
            .max()
            .and_then(|at| self.log.get(..=at))
            .and_then(|through| dedup_buckets_of((&self.app, Caps::Production), through).ok())
            .into_iter()
            .flatten()
            .map(|(bucket, row)| (dedup_bucket_key(bucket), row))
            .collect();
        for (key, row) in buckets {
            if folded.get(&key) != Some(&row) {
                let key = String::from_utf8_lossy(&key);
                let said = format!("record {} left the dedup bucket {key}, which is not its log's fold", self.record);
                WRONG_CHECKPOINTS.lock().map_err(|_| Stopped("the checkpoint list was poisoned".to_string()))?.push(said);
            }
        }
        for (key, row) in checkpoints {
            let named = std::str::from_utf8(&key[CHECKPOINT_PREFIX.len()..])
                .ok()
                .and_then(|digits| digits.parse::<usize>().ok());
            let folded = named
                .and_then(|at| self.log.get(..=at))
                .and_then(|through| checkpoint_of(&self.app, through).ok());
            let holds = checkpoint_position(&self.app, &row).ok().and_then(|at| usize::try_from(at).ok());
            if named.is_none() || holds != named || folded.as_ref() != Some(&row) {
                let key = String::from_utf8_lossy(&key);
                let said = format!("record {} left the checkpoint {key}, which is not its log's fold there", self.record);
                WRONG_CHECKPOINTS.lock().map_err(|_| Stopped("the checkpoint list was poisoned".to_string()))?.push(said);
            }
        }
        Ok(commits)
    }

    /// One request of this move on the record, a second later.
    fn ask(&mut self, called: &str) -> Result<Ran, Stopped> {
        self.seam.heard.clear();
        self.seam.now_ms += 1_000;
        self.moves += 1;
        let before = self.seam.rows.clone();
        let request = MoveRequest {
            // Every move of waits.qnt is the one record type's, Wait's (S-IR-05).
            set: name("Wait")?,
            action: name(called)?,
            record: OpaqueId::new(self.record.clone()),
            input: Vec::new(),
            principal: person(),
            key: format!("{}-{}", self.record, self.moves),
            trace_context: Vec::new(),
            platform_positions: Vec::new(),
            stored_bytes: None,
            only_roles: None,
            standing: CauseStanding::MayChangeApps,
            asked: None,
        };
        let reply = MoveReply::from_bytes(&self.machine.handle(&request.to_bytes()?, &mut self.seam)?)?;
        Ok(Ran {
            reply: Some(reply),
            commits: self.commits_since(&before)?,
            heard: self.seam.heard.clone(),
        })
    }

    /// A delivery of what a seam's timer heard set, at its deadline or this much later, as the runtime makes one.
    fn deliver(&mut self, set: &Heard, late_ms: u64) -> Result<Ran, Stopped> {
        let Heard::Set {
            name,
            deadline_ms,
            payload,
        } = set
        else {
            return Err(Stopped(format!("{set:?} is no setting to deliver")));
        };
        self.seam.heard.clear();
        self.seam.now_ms = self.seam.now_ms.max(deadline_ms.saturating_add(late_ms));
        let before = self.seam.rows.clone();
        let due = DueTimer {
            name: name.clone(),
            deadline_ms: *deadline_ms,
            attempt: 0,
            payload: payload.clone(),
        };
        self.machine.on_timer(&due, &mut self.seam)?;
        Ok(Ran {
            reply: None,
            commits: self.commits_since(&before)?,
            heard: self.seam.heard.clone(),
        })
    }
}

/// The one commit a run that applied left, or what broke.
fn the_commit<'a>(said: &str, ran: &'a Ran, broken: &mut Vec<String>) -> Option<&'a CommitRecord> {
    match ran.commits.as_slice() {
        [one] if one.refused.is_none() => Some(one),
        other => {
            broken.push(format!("{said} left {other:?} and answered {:?}, not one applied commit", ran.reply));
            None
        }
    }
}

/// What a commit holds of the timer: each arming with its time and input, and each cancel.
fn of_the_timer(commit: &CommitRecord) -> Vec<String> {
    commit
        .follow_ons
        .iter()
        .filter_map(|one| match one {
            Planned::ArmTimer { timer, at, input } if timer.as_str() == TIMER => Some(format!("arm at {at:?} with {input:?}")),
            Planned::CancelTimer { timer } if timer.as_str() == TIMER => Some("cancel".to_string()),
            _ => None,
        })
        .collect()
}

/// A move into the status arms the timer in its own commit, `WAIT_MS` from the commit's time, with nothing for the fire
/// to take, and the seam hears that setting, whose fire is the declared move on this record, as who made the move.
fn arms_on_entry(said: &str, ran: &Ran, record: &str, broken: &mut Vec<String>) -> Option<Heard> {
    let commit = the_commit(said, ran, broken)?;
    let due = seam_ms(&commit.commit_time).saturating_add(WAIT_MS);
    let wanted = vec![format!("arm at {:?} with {:?}", Value::Time(time_of(due)), BTreeMap::<Name, Value>::new())];
    if of_the_timer(commit) != wanted {
        broken.push(format!(
            "{said} moved a wait into Waiting, and its commit holds {:?} of the timer on Waiting, not one arming due {due}",
            of_the_timer(commit)
        ));
        return None;
    }
    let set = ran.heard.iter().find(|one| matches!(one, Heard::Set { .. })).cloned();
    match &set {
        Some(Heard::Set { deadline_ms, payload, .. }) if *deadline_ms == due => match MoveRequest::from_bytes(payload) {
            Ok(fire) if fire.action.as_str() == FIRES && fire.record.as_str() == record && fire.input.is_empty() => {
                if fire.principal != person() {
                    broken.push(format!("{said}: the fire would run as {:?}, not as who made the move", fire.principal));
                }
            }
            other => broken.push(format!("{said}: the seam's setting carries {other:?}, not the fire of {FIRES} on {record}")),
        },
        other => broken.push(format!("{said}: the seam heard {other:?}, not the arming its commit holds")),
    }
    set
}

fn seam_ms(time: &Time) -> u64 {
    time.0.magnitude().iter().fold(0, |total, byte| (total << 8) | u64::from(*byte))
}

/// A move that leaves its record where it was, in the status or out of it, holds nothing of the timer, and the seam
/// hears nothing of it.
fn leaves_it_alone(said: &str, ran: &Ran, broken: &mut Vec<String>) {
    let Some(commit) = the_commit(said, ran, broken) else {
        return;
    };
    if !of_the_timer(commit).is_empty() || !ran.heard.is_empty() {
        broken.push(format!(
            "{said} kept its record where it was, and its commit holds {:?} of the timer and the seam heard {:?}",
            of_the_timer(commit),
            ran.heard
        ));
    }
}

/// A move out of the status cancels the timer in its own commit, and the seam hears the cancel.
fn cancels_on_leaving(said: &str, ran: &Ran, broken: &mut Vec<String>) {
    let Some(commit) = the_commit(said, ran, broken) else {
        return;
    };
    let cancelled = ran.heard.iter().any(|one| matches!(one, Heard::Cancel { .. }));
    if of_the_timer(commit) != vec!["cancel".to_string()] || !cancelled {
        broken.push(format!(
            "{said} took a wait out of Waiting, and its commit holds {:?} of the timer and the seam heard {:?}",
            of_the_timer(commit),
            ran.heard
        ));
    }
}

/// Whether a run applied the timer's fire: a commit of the declared move that the kernel did not refuse.
fn fired(ran: &Ran) -> bool {
    ran.commits
        .iter()
        .any(|commit| commit.action.as_str() == FIRES && commit.refused.is_none())
}

fn check(broken: &mut Vec<String>) -> Result<(), Stopped> {
    let app = loaded(WAITS).map_err(|why| Stopped(format!("the one loader refused the fixture: {why}")))?;

    // A wait that stays waiting lapses once, its timer's due time untouched by a poke.
    let mut stays = Actor::of(&app, "w1");
    let opened = stays.ask("open")?;
    let armed = arms_on_entry("open", &opened, "w1", broken);
    leaves_it_alone("a poke while waiting", &stays.ask("poke")?, broken);
    leaves_it_alone("a second poke while waiting", &stays.ask("poke")?, broken);
    match &armed {
        Some(set) => {
            let lapsed = stays.deliver(set, 0)?;
            if fired(&lapsed) {
                // The fire takes its record out of Waiting, so its own commit holds the cancel, as any move out does.
                cancels_on_leaving("the timer's fire", &lapsed, broken);
            } else {
                broken.push(format!("the timer's fire after {WAIT_MS} ms in Waiting left {:?}", lapsed.commits));
            }
            let again = stays.deliver(set, 5_000)?;
            if fired(&again) || !again.commits.is_empty() {
                broken.push(format!("a second delivery of one arming left {:?}: a fire applies once", again.commits));
            }
        }
        None => broken.push("a wait that stayed waiting had no arming to deliver, so it never lapsed".to_string()),
    }

    // A wait that leaves before its time never lapses, even when the runtime delivers the old setting late.
    let mut leaves = Actor::of(&app, "w2");
    let opened = leaves.ask("open")?;
    let first = arms_on_entry("open", &opened, "w2", broken);
    cancels_on_leaving("a settle", &leaves.ask("settle")?, broken);
    if let Some(set) = &first {
        let late = leaves.deliver(set, 1_000)?;
        if fired(&late) {
            broken.push("a wait settled before its time lapsed when its first setting came late".to_string());
        }
    }
    // Back into the status, the timer starts again from the move that re-enters it, and fires once from there.
    let reopened = leaves.ask("reopen")?;
    match arms_on_entry("reopen", &reopened, "w2", broken) {
        Some(set) => {
            // The setting of the first time in Waiting is no arming of the second, however late it comes.
            if let Some(first) = &first
                && fired(&leaves.deliver(first, 2 * WAIT_MS)?)
            {
                broken.push("a reopened wait lapsed on the setting of its first time in Waiting".to_string());
            }
            if !fired(&leaves.deliver(&set, 0)?) {
                broken.push("a reopened wait did not lapse once it had waited again".to_string());
            }
        }
        None => broken.push("a reopened wait had no arming to deliver".to_string()),
    }

    // A move between two statuses the timer is not on touches it not at all.
    let mut moves_on = Actor::of(&app, "w3");
    moves_on.ask("open")?;
    cancels_on_leaving("a settle", &moves_on.ask("settle")?, broken);
    leaves_it_alone("a close from Settled", &moves_on.ask("close")?, broken);
    refused_forms(broken);
    refused_ir(&app, broken);
    the_storm_runs_these_waits(broken);
    Ok(())
}

/// The storm runs these waits: its copy is byte for byte this fixture as its author wrote it, this file with each of
/// its marked parts taken out, from the line break before the part's first marker to the end of its last.
fn the_storm_runs_these_waits(broken: &mut Vec<String>) {
    const BEGIN: &str = "// temper:generated begin";
    const END: &str = "// temper:generated end";
    let mut authored = String::new();
    let mut rest = WAITS;
    while let Some(begin) = rest.find(BEGIN) {
        let Some(end) = rest[begin..].find(END) else {
            broken.push("this fixture's marked part has no end marker".to_string());
            return;
        };
        let cut = rest[..begin].rfind('\n').unwrap_or(begin);
        authored.push_str(&rest[..cut]);
        rest = &rest[begin + end + END.len()..];
    }
    authored.push_str(rest);
    if STORM_WAITS != authored {
        broken.push(
            "scenarios/suite/apps/waits.qnt is not this fixture's authored text byte for byte, so the storm runs other \
             waits than these"
                .to_string(),
        );
    }
}

/// The fixture's timer on Waiting, to change.
fn the_timer(app: &mut App) -> Option<&mut Timer> {
    app.timers.iter_mut().find(|timer| timer.name.as_str() == TIMER)
}

/// What the one loader's checks refuse of a timer on a status in the IR, whatever skin wrote it, each for its own reason
/// (S-WORK-01): one on a child's status, on a status its record lacks, firing another type's move or one that needs a
/// caller's input, a follow-on that arms it, and a converter that writes its record's status.
fn refused_ir(app: &App, broken: &mut Vec<String>) {
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    if let Err(why) = check_app(app, &ceilings) {
        broken.push(format!("the loaded fixture is refused as IR: {why:?}"));
        return;
    }
    let Ok(wait) = name("Wait") else {
        return;
    };
    let line = |app: &mut App| -> Result<(), Stopped> {
        let status = app.record(&wait).and_then(|record| record.field(&record.status)).cloned();
        let Some(status) = status else {
            return Err(Stopped("the fixture's Wait has no status".to_string()));
        };
        app.records.push(Record {
            name: name("Line")?,
            fields: vec![Field { name: name("status")?, ..status }],
            status: name("status")?,
            superstates: Vec::new(),
            alternate_ids: Vec::new(),
            parent: Some(wait.clone()),
            status_sentences: BTreeMap::new().into(),
        });
        Ok(())
    };
    let mut cases: Vec<(&str, Problem, App)> = Vec::new();
    let mut on_a_child = app.clone();
    if line(&mut on_a_child).is_ok()
        && let Some(timer) = the_timer(&mut on_a_child)
        && let Ok(child) = name("Line")
    {
        timer.record = child.clone();
        cases.push(("a timer on a child's status", Problem::StatusTimerOnAChild(child), on_a_child));
    }
    let mut nowhere = app.clone();
    if let (Some(timer), Ok(status)) = (the_timer(&mut nowhere), name("Nowhere")) {
        timer.when = TimerWhen::WhileIn {
            status: status.clone(),
            after: match &timer.when {
                TimerWhen::WhileIn { after, .. } | TimerWhen::Wait { after } => after.clone(),
                TimerWhen::Cron { .. } => Expr::Literal(Value::Bool(false)),
            },
        };
        cases.push(("a timer on a status its record lacks", Problem::Undeclared(status), nowhere));
    }
    let mut asks_input = app.clone();
    if let (Some(fire), Ok(key)) = (asks_input.actions.iter_mut().find(|one| one.name.as_str() == FIRES), name("why")) {
        fire.input.keys.push(InputKey {
            name: key.clone(),
            ty: Type::Text,
            source: InputSource::Caller,
        });
        cases.push(("a timer on a status whose move needs a caller's input", Problem::FollowOnLeavesKeyOut(key), asks_input));
    }
    let mut armed = app.clone();
    if let (Some(poke), Ok(timer)) = (armed.actions.iter_mut().find(|one| one.name.as_str() == "poke"), name(TIMER)) {
        poke.follow_ons.push(FollowOn::ArmTimer {
            timer: timer.clone(),
            input: BTreeMap::new().into(),
        });
        cases.push(("a poke that arms the timer itself", Problem::ArmsATimerOnAStatus(timer), armed));
    }
    let mut converted = app.clone();
    if let (Ok(status), Ok(wait_status)) = (name("status"), name("Waiting")) {
        converted.converters.push(Converter {
            record: wait.clone(),
            from_version: vec![0xab],
            fields: BTreeMap::from([(
                status.clone(),
                Expr::Variant {
                    name: wait_status.clone(),
                    payload: None,
                },
            )])
            .into(),
        });
        cases.push(("a converter that writes a timed record's status", Problem::ConvertsATimedStatus(status), converted));
    }
    if cases.len() != 5 {
        broken.push(format!("only {} of the five IR cases could be made from the fixture", cases.len()));
    }
    for (said, problem, app) in cases {
        match check_app(&app, &ceilings) {
            Err(LoaderRefusal { problem: found, .. }) if found == problem => {}
            Err(other) => broken.push(format!("{said} was refused as {other:?}, not {problem:?}")),
            Ok(()) => broken.push(format!("{said} was admitted")),
        }
    }
}

/// The forms the loader refuses: a follow-on that arms or cancels a timer on a status, which only the step does, and a
/// timer on a status that fires a move that can't start there.
fn refused_forms(broken: &mut Vec<String>) {
    let cancels = WAITS.replace(
        "{ next: { ...t, status: Settled }, follow: [] }",
        "{ next: { ...t, status: Settled }, follow: [CancelTimer(\"lapsing\")] }",
    );
    let elsewhere = WAITS.replace("fires: \"lapse\" }", "fires: \"reopen\" }");
    for (said, text, refusal) in [
        ("a settle that cancels the timer itself", cancels, "ArmsATimerOnAStatus"),
        ("a timer on Waiting that fires reopen, which starts in Settled", elsewhere, "FiresFromAnotherStatus"),
    ] {
        if text == WAITS {
            broken.push(format!("{said}: the fixture's text no longer holds what this changes"));
            continue;
        }
        match loaded(&text) {
            Err(why) if why.contains(refusal) => {}
            Err(why) => broken.push(format!("{said} was refused, but as {why}, not {refusal}")),
            Ok(_) => broken.push(format!("{said} was admitted")),
        }
    }
}

fn main() -> ExitCode {
    let mut broken = Vec::new();
    let stopped = check(&mut broken);
    broken.extend(WRONG_CHECKPOINTS.lock().map(|mut wrong| std::mem::take(&mut *wrong)).unwrap_or_default());
    if let Err(Stopped(why)) = stopped {
        eprintln!("status-timers: {why}");
        if broken.is_empty() {
            return ExitCode::from(2);
        }
    }
    for line in &broken {
        println!("status-timers: {line}");
    }
    if broken.is_empty() {
        println!("status-timers: ok");
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
