//! `checks/49-one-log-schema-frozen` (S-LOG-04): a commit row's form changes only with its schema version (decision 145).
//!
//! DST finding 84: `b3d483a28` put two counts in the middle of every commit row and `LOG_SCHEMA_VERSION` stayed `1`, so a
//! node of newer main read the rows an older main wrote in its bucket past their end. `49-one-log-schema` holds a build's
//! writer to its own reader, and those agree whatever form they share, so it could not see that. This keeps rows as bytes.
//!
//! - Every file `<version>-<what>.rows` here holds commit rows of that version, each written once by a build of it: a line
//!   of the row's key and value in hex, a space between, for each, and lines starting with `#` that say who wrote them.
//! - Each frozen row of this build's `LOG_SCHEMA_VERSION` reads as a commit at the position its key names, and that commit
//!   writes back to the frozen bytes byte for byte. So a build that reads its own version in another form, or writes it in
//!   another form, is found.
//! - Each frozen row of the two versions before, `LOG_SCHEMA_BEFORE` and `LOG_SCHEMA_TWO_BEFORE`, reads through that
//!   version's own reader as a commit at the position its key names whose cause may not change apps, which neither
//!   kept, and of version 5 that holds no record moved, which it did not keep, and written in this build's form it reads
//!   back as the same commit. So a node upgraded in place reads what the release before wrote
//!   (S-EVOLVE-04), and a build that reads that version as its own is found, since its rows lack what this one holds.
//! - Each frozen row of any other version is refused, so a build that reads an older version as its own is found.
//!   (Approved: Rita via hub 26 Nov 11:20 PM ET overnight mandate. Schema 6 adds the moved record for siblings' timers,
//!   S-WORK-01, and production holds schema-5 logs. Schema 7 adds a cause's standing, S-POLICY-09, and the window is a
//!   build's own version and the two before it, focus a Forum post; every version outside it is refused.)
//! - This build's version has frozen rows, and every file here is a frozen file with rows in it.
//! - Every refusal a kernel move can journal is held by some frozen row of this build's version. A refusal no frozen row of
//!   the version holds is a new form: a reader of the version would meet it past the version, not by it, and stop on a
//!   row it can't read (DST findings 155, which added one). So a new refusal moves the version.
//!
//! - A frozen control log of this build's version that ends a proposal held for the app's approver, as a release before
//!   27 Nov wrote it (an end row of the proposal with `held` true), reads through the control log's own reader as that
//!   proposal refused, the kernel's `HELD_BEFORE` its reason: no outcome a log holds is one this build has no word for,
//!   and nothing a release before held reads as admitted with no answer (S-EVOLVE-06, retired holds; focus-temper-v2,
//!   Forum a Forum post). The verdict that held it, as admission journaled it then
//!   (checks/held-before/held-second.verdict, its `held-for approver` line in), still reads as a record, the same record
//!   as its text with that line left out, so a node still loads a bundle an approver answered.
//!
//! `frozen --freeze <file>` writes the rows the cluster log's moves below leave, as this build's version's: the build
//! that defines a version runs it once. `frozen --freeze-refusals <file>` writes one row of each refusal a kernel move can
//! journal, the cluster log's first commit with its writes left out and that refusal in, as this build's version's.
//! `frozen --freeze-moved <file>` writes the cluster log's first commit with a record moved, and this build's version has
//! such a row, so the record's form is frozen too. `frozen --freeze-held <file>` writes a control log's proposal and the end
//! row a release before 27 Nov wrote of it held, on the cluster log's first commit, as this build's version's. The script builds this file against v2's crates and runs it from the
//! repository's root. Exit 1 is a broken rule.

use std::collections::BTreeMap;
use std::fs;
use std::process::ExitCode;

use temper_ir::kinds::Sentence;
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::values::{Int, Name, OpaqueId, Value};
use temper_ir::verdict_record::VerdictRecord;
use temper_kernel::caller::CauseStanding;
use temper_kernel::commit::{CommitRecord, RefusedFor, WrittenRecord};
use temper_kernel::control::{AdmissionOutcome, HELD_BEFORE, admission_in};
use temper_kernel::log::{LOG_PREFIX, LOG_SCHEMA_BEFORE, LOG_SCHEMA_TWO_BEFORE, LOG_SCHEMA_VERSION, log_key};
use temper_kernel::platform::{CLUSTER_LOG, PlatformAction, PlatformMachine, PlatformReply, PlatformRequest, field};
use temper_kernel::scope::mint_running;
use temper_kernel::{ActorMachine, MachineError, Row, Txn};

/// Where the frozen files are, from the repository's root.
const FROZEN: &str = "checks/log-frozen";
/// The frozen file that holds a proposal a release before 27 Nov ended held, by what its name ends with.
const HELD_ROWS: &str = "-held-proposal.rows";
/// The position of that proposal in its log, and the bundle and parent it names: held-second.qnt's over held-first.qnt's,
/// as checks/held-before/held-second.verdict says.
const HELD_AT: u64 = 300;
const HELD_BUNDLE: &str = "d7a244042bce3e4f8824a0de0dab5c83c09134d30cf3edbc66faea6c37c6ce7f";
/// The verdict admission journaled on that bundle when it held it, from the repository's root, and its one line no
/// verdict has now.
const HELD_VERDICT: &str = "checks/held-before/held-second.verdict";
const HELD_LINE: &str = "held-for approver";
const NOW: u64 = 1_800_000_000_000;

// ---- what a shell does ----

/// One actor's rows behind the transaction.
#[derive(Default)]
struct Rows {
    rows: BTreeMap<Vec<u8>, Vec<u8>>,
}

impl Txn for Rows {
    fn in_files(&self) -> Result<temper_kernel::InFiles, temper_kernel::MachineError> {
        Ok(temper_kernel::InFiles::AT_ONCE)
    }

    fn now(&self) -> u64 {
        NOW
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
        let under = self
            .rows
            .iter()
            .filter(|(key, _)| key.starts_with(prefix) && key.as_slice() >= start);
        Ok(under
            .take(most)
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect())
    }
    fn send(&mut self, _to: &str, _id: u64, _body: Vec<u8>) -> Result<(), MachineError> {
        Ok(())
    }
    fn set_timer(
        &mut self,
        _name: &str,
        _deadline_ms: u64,
        _payload: &[u8],
        _retries: u32,
    ) -> Result<(), MachineError> {
        Ok(())
    }
    fn cancel_timer(&mut self, _name: &str) -> Result<(), MachineError> {
        Ok(())
    }
}

// ---- the frozen files ----

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if text.len() % 2 != 0 {
        return None;
    }
    let pair = |at: usize| u8::from_str_radix(text.get(at..at + 2)?, 16).ok();
    (0..text.len() / 2).map(|at| pair(2 * at)).collect()
}

/// A frozen file's rows.
fn frozen_rows(text: &str) -> Result<Vec<Row>, String> {
    let lines = text.lines().filter(|line| !line.is_empty() && !line.starts_with('#'));
    let row = |line: &str| -> Option<Row> {
        let (key, value) = line.split_once(' ')?;
        Some((unhex(key)?, unhex(value)?))
    };
    lines
        .map(|line| row(line).ok_or_else(|| format!("a line that is no key and value in hex: {line:?}")))
        .collect()
}

/// Every frozen file here, with the version its name gives, in the order of their names. This program and its frozen files
/// are all the directory holds.
fn frozen_files(broken: &mut Vec<String>) -> Vec<(String, String, Vec<Row>)> {
    let listed = match fs::read_dir(FROZEN) {
        Ok(listed) => listed,
        Err(why) => {
            broken.push(format!("{FROZEN} can't be listed, so no frozen row is read: {why}"));
            return Vec::new();
        }
    };
    let mut files = Vec::new();
    for entry in listed {
        let Ok(entry) = entry else {
            broken.push(format!("an entry of {FROZEN} can't be read"));
            continue;
        };
        let file = entry.file_name().to_string_lossy().into_owned();
        if file == "frozen.rs" {
            continue;
        }
        let version = file
            .strip_suffix(".rows")
            .and_then(|stem| stem.split_once('-'))
            .map(|(version, _)| version);
        let Some(version) = version.filter(|version| !version.is_empty()) else {
            broken.push(format!(
                "{FROZEN}/{file} is no frozen file of a version, <version>-<what>.rows"
            ));
            continue;
        };
        let read = fs::read_to_string(entry.path()).map_err(|why| why.to_string());
        match read.and_then(|text| frozen_rows(&text)) {
            Ok(rows) if rows.is_empty() => broken.push(format!("{FROZEN}/{file} freezes no row")),
            Ok(rows) => files.push((file.clone(), version.to_string(), rows)),
            Err(why) => broken.push(format!("{FROZEN}/{file} does not read: {why}")),
        }
    }
    files.sort();
    files
}

/// Each frozen row of this build's version reads as a commit at its own position that writes back to its bytes, each of
/// the two versions before reads as a commit at its own position, its cause one that may not change apps and, of
/// version 5, with no record moved, that reads back the same from this build's form, each of another version is
/// refused, and this build's version and each of the two before have some.
fn frozen_rows_read_as_they_were_written(broken: &mut Vec<String>) {
    let ours = String::from_utf8_lossy(LOG_SCHEMA_VERSION).into_owned();
    // The window: this build's version and the two before it, each older one read through its own reader. Neither
    // kept a cause's standing, and version 5 kept no record moved either.
    let older = [(LOG_SCHEMA_BEFORE, true), (LOG_SCHEMA_TWO_BEFORE, false)]
        .map(|(version, kept_moved)| (String::from_utf8_lossy(version).into_owned(), kept_moved));
    let mut of_ours = 0_usize;
    let mut of_older = [0_usize; 2];
    let mut moved_of_ours = 0_usize;
    for (file, version, rows) in frozen_files(broken) {
        for (key, value) in rows {
            let shown = format!("{file}: {}", String::from_utf8_lossy(&key));
            let read = CommitRecord::from_row(&value);
            if let Some(at) = older.iter().position(|(older, _)| *older == version) {
                of_older[at] += 1;
                let kept_moved = older[at].1;
                match read {
                    Err(why) => broken.push(format!(
                        "the frozen row {shown} of schema version {version}, in the window before this build's, does not \
                         read in this build: {}. A node upgraded in place reads the logs the releases before wrote",
                        why.0
                    )),
                    Ok(commit) if !kept_moved && commit.moved.is_some() => broken.push(format!(
                        "the frozen row {shown} of schema version {version} reads in this build as a commit with a \
                         record moved, which that version never kept: it was read as a later form"
                    )),
                    Ok(commit) if commit.standing != CauseStanding::MayNot => broken.push(format!(
                        "the frozen row {shown} of schema version {version} reads in this build as a commit whose cause \
                         is {:?}, which that version never kept: its cause reads as one that may not change apps",
                        commit.standing
                    )),
                    Ok(commit) if log_key(commit.position) != key => broken.push(format!(
                        "the frozen row {shown} of schema version {version} reads in this build as the commit at position {}",
                        commit.position
                    )),
                    Ok(commit) => {
                        let again = commit.to_row().and_then(|row| CommitRecord::from_row(&row));
                        if again.as_ref() != Ok(&commit) {
                            broken.push(format!(
                                "the frozen row {shown} of schema version {version} reads in this build as a commit that \
                                 this build's form does not keep"
                            ));
                        }
                    }
                }
                continue;
            }
            if version != ours {
                if read.is_ok() {
                    broken.push(format!(
                        "the frozen row {shown} of schema version {version} reads in this build, whose version is {ours}"
                    ));
                }
                continue;
            }
            of_ours += 1;
            moved_of_ours += usize::from(read.as_ref().is_ok_and(|commit| commit.moved.is_some()));
            let commit = match read {
                Ok(commit) => commit,
                Err(why) => {
                    broken.push(format!(
                        "the frozen row {shown} of schema version {version}, this build's, does not read in this build: {}. \
                         A change to a row's form moves the version",
                        why.0
                    ));
                    continue;
                }
            };
            if log_key(commit.position) != key {
                broken.push(format!(
                    "the frozen row {shown} of schema version {version} reads in this build as the commit at position {}",
                    commit.position
                ));
            }
            if commit.to_row().as_ref() != Ok(&value) {
                broken.push(format!(
                    "the frozen row {shown} of schema version {version}, this build's, reads in this build as a commit that \
                     writes other bytes. A change to a row's form moves the version"
                ));
            }
        }
    }
    if of_ours == 0 {
        broken.push(format!(
            "{FROZEN} keeps no frozen row of this build's schema version {ours}: the build that defines a version freezes its \
             rows with --freeze"
        ));
    }
    if of_ours > 0 && moved_of_ours == 0 {
        broken.push(format!(
            "{FROZEN} keeps no frozen row of this build's schema version {ours} with a record moved: --freeze-moved writes one"
        ));
    }
    for ((version, _), count) in older.iter().zip(of_older) {
        if count == 0 {
            broken.push(format!("{FROZEN} keeps no frozen row of schema version {version}, in the window before this build's"));
        }
    }
}

// ---- the refusals a row can hold ----

/// Each refusal by the name of its form. A match on every one, so a refusal can't be added without a name here, and so
/// without this check reading whether its version's frozen rows hold it.
fn form(reason: &RefusedFor) -> &'static str {
    match reason {
        RefusedFor::UndeclaredAction => "undeclared action",
        RefusedFor::InvalidId => "invalid id",
        RefusedFor::BadInput { .. } => "bad input",
        RefusedFor::RecordExists => "record exists",
        RefusedFor::NoSuchRecord => "no such record",
        RefusedFor::WrongStatus => "wrong status",
        RefusedFor::Guard { .. } => "guard",
        RefusedFor::NoSuchChild { .. } => "no such child",
        RefusedFor::ChildExists { .. } => "child exists",
        RefusedFor::ChildOfAnother { .. } => "child of another",
        RefusedFor::RuleBroken { .. } => "rule broken",
        RefusedFor::RuleUnreadable { .. } => "rule unreadable",
        RefusedFor::EffectCannotApply { .. } => "effect cannot apply",
        RefusedFor::CouldNotRun { .. } => "could not run",
        RefusedFor::NeedsClaims { .. } => "needs claims",
        RefusedFor::KeyHeld { .. } => "key held",
        RefusedFor::DispatchTransient => "dispatch transient",
        RefusedFor::PolicyRefused => "policy refused",
        RefusedFor::EngineError { .. } => "engine error",
        RefusedFor::NoKey => "no key",
        RefusedFor::KeyConflict => "key conflict",
        RefusedFor::RecordMoved => "record moved",
        RefusedFor::AppHeld => "app held",
    }
}

/// One of each refusal `form` names that a kernel move can journal, in its order. A held app's (`AppHeld`) is not: only
/// a caller's request is refused for it, and a refused request commits nothing (S-COMMIT-02), so no row holds it. A
/// change that journals it is a new form, and moves the version.
fn one_of_each() -> Vec<RefusedFor> {
    let sentence = || Sentence("a sentence".to_owned().into());
    vec![
        RefusedFor::UndeclaredAction,
        RefusedFor::InvalidId,
        RefusedFor::BadInput { why: "a reason".to_owned() },
        RefusedFor::RecordExists,
        RefusedFor::NoSuchRecord,
        RefusedFor::WrongStatus,
        RefusedFor::Guard { sentence: sentence() },
        RefusedFor::NoSuchChild { record: name("Line") },
        RefusedFor::ChildExists { record: name("Line") },
        RefusedFor::ChildOfAnother { record: name("Line") },
        RefusedFor::RuleBroken { rule: name("a_rule"), sentence: sentence() },
        RefusedFor::RuleUnreadable { rule: name("a_rule"), why: "a reason".to_owned() },
        RefusedFor::EffectCannotApply { effect: name("Line") },
        RefusedFor::CouldNotRun { why: "a reason".to_owned() },
        RefusedFor::NeedsClaims { epoch: 1, position: 1, claims: Vec::new() },
        RefusedFor::KeyHeld { key: name("email"), by: Some(OpaqueId::new("o1".to_owned())) },
        RefusedFor::DispatchTransient,
        RefusedFor::PolicyRefused,
        RefusedFor::EngineError { why: "a reason".to_owned() },
        RefusedFor::NoKey,
        RefusedFor::KeyConflict,
        RefusedFor::RecordMoved,
    ]
}

/// Every refusal a kernel move can journal is held by a frozen row of this build's version, so no row of this version holds
/// a form its readers would meet past the version rather than by it.
fn each_refusal_is_a_form_of_its_version(broken: &mut Vec<String>) {
    let ours = String::from_utf8_lossy(LOG_SCHEMA_VERSION).into_owned();
    let mut held = Vec::new();
    for (_, version, rows) in frozen_files(&mut Vec::new()) {
        if version != ours {
            continue;
        }
        let refused = rows.iter().filter_map(|(_, value)| CommitRecord::from_row(value).ok()?.refused);
        held.extend(refused.map(|reason| form(&reason)));
    }
    for reason in one_of_each() {
        let named = form(&reason);
        if !held.contains(&named) {
            broken.push(format!(
                "a kernel move can journal the refusal \"{named}\", and no frozen row of schema version {ours}, this build's, \
                 holds it: a reader of version {ours} would meet it past its version, not by it. A new form moves the version"
            ));
        }
    }
}

// ---- freezing ----

fn name(text: &str) -> Name {
    Name::parse(text).expect("a name here is a name")
}

fn text(said: &str) -> Value {
    Value::Text(said.to_owned().into())
}

/// A key set of one key.
fn keys() -> Value {
    Value::List(vec![Value::Record(
        BTreeMap::from([
            (name("kid"), text("k1")),
            (name("crv"), text("P-256")),
            (
                name("x"),
                text("6b17d1f2e12c4247f8bce6e563a440f277037d812deb33a0f4a13945d898c296"),
            ),
            (
                name("y"),
                text("4fe342e2fe1a7f9b8ee7eb4a7c0f9e162bce33576b315ececbb6406837bf51f5"),
            ),
        ])
        .into(),
    )])
}

/// One move of the production cluster log, as the platform asks it, which must commit.
fn moves(rows: &mut Rows, key: u64, action: PlatformAction, input: Vec<(String, Value)>) -> Result<(), String> {
    let mut machine = PlatformMachine::default();
    machine.runs_in(mint_running(CLUSTER_LOG)).map_err(|why| why.0)?;
    let request = PlatformRequest {
        key,
        action,
        input,
        principal: Principal::verified(CallerKind::Platform, OpaqueId::new("platform".to_owned()), None),
        verified_under: None,
    };
    let reply = machine
        .handle(&request.to_bytes().map_err(|why| why.0)?, rows)
        .map_err(|why| why.0)?;
    match PlatformReply::from_bytes(&reply).map_err(|why| why.0)? {
        PlatformReply::Applied { .. } => Ok(()),
        other => Err(format!("{} did not commit: {other:?}", action.word())),
    }
}

/// The rows the production cluster log leaves after a first start records its issuer, a node joins and a tenant is
/// made, which journals the keys it makes.
fn cluster_log_rows() -> Result<Rows, String> {
    let mut rows = Rows::default();
    let issuer = vec![
        (field::ISSUER.to_owned(), text("https://operator.example/issuer")),
        (field::KEYS.to_owned(), keys()),
    ];
    moves(&mut rows, 1, PlatformAction::RecordPlatformIssuer, issuer)?;
    let node = vec![
        (field::NODE.to_owned(), text("node-1")),
        (field::CERTIFICATE.to_owned(), text("a certificate")),
    ];
    moves(&mut rows, 2, PlatformAction::JoinNode, node)?;
    moves(&mut rows, 3, PlatformAction::CreateTenant, Vec::new())?;
    Ok(rows)
}

fn freeze(path: &str) -> ExitCode {
    let rows = match cluster_log_rows() {
        Ok(rows) => rows,
        Err(why) => {
            println!("one-log-schema-frozen: the production cluster log could not go on: {why}");
            return ExitCode::FAILURE;
        }
    };
    let version = String::from_utf8_lossy(LOG_SCHEMA_VERSION);
    let mut text = format!(
        "# Commit rows of log schema version {version}: the real cluster log's, frozen by checks/log-frozen/frozen.rs --freeze.\n"
    );
    for (key, value) in rows.rows.iter().filter(|(key, _)| key.starts_with(LOG_PREFIX)) {
        text.push_str(&format!("{} {}\n", hex(key), hex(value)));
    }
    match fs::write(path, text) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            println!("one-log-schema-frozen: {path} could not be written: {why}");
            ExitCode::FAILURE
        }
    }
}

/// One row of each refusal, from the cluster log's first commit with its writes left out and that refusal in, each at its
/// own position after the log's.
/// One row of the cluster log's first commit with a record moved, so the record's form in a row is frozen too (S-WORK-01).
fn freeze_moved(path: &str) -> ExitCode {
    let first = cluster_log_rows().and_then(|rows| {
        let (_, value) = rows.rows.iter().find(|(key, _)| key.starts_with(LOG_PREFIX)).ok_or("the cluster log wrote no commit")?;
        CommitRecord::from_row(value).map_err(|why| why.0)
    });
    let mut first = match first {
        Ok(first) => first,
        Err(why) => {
            println!("one-log-schema-frozen: the production cluster log could not go on: {why}");
            return ExitCode::FAILURE;
        }
    };
    first.position = 200;
    first.moved = Some((name("Bell"), OpaqueId::new("t.a".to_owned())));
    let version = String::from_utf8_lossy(LOG_SCHEMA_VERSION);
    let row = match first.to_row() {
        Ok(row) => row,
        Err(why) => {
            println!("one-log-schema-frozen: a row with a record moved does not write: {}", why.0);
            return ExitCode::FAILURE;
        }
    };
    let text = format!(
        "# Commit rows of log schema version {version}: the real cluster log's first commit with a record moved, frozen by \
         checks/log-frozen/frozen.rs --freeze-moved.\n{} {}\n",
        hex(&log_key(200)),
        hex(&row)
    );
    match fs::write(path, text) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            println!("one-log-schema-frozen: {path} could not be written: {why}");
            ExitCode::FAILURE
        }
    }
}

fn freeze_refusals(path: &str) -> ExitCode {
    let first = cluster_log_rows().and_then(|rows| {
        let (_, value) = rows.rows.iter().find(|(key, _)| key.starts_with(LOG_PREFIX)).ok_or("the cluster log wrote no commit")?;
        CommitRecord::from_row(value).map_err(|why| why.0)
    });
    let mut first = match first {
        Ok(first) => first,
        Err(why) => {
            println!("one-log-schema-frozen: the production cluster log could not go on: {why}");
            return ExitCode::FAILURE;
        }
    };
    first.written.clear();
    let version = String::from_utf8_lossy(LOG_SCHEMA_VERSION);
    let mut text = format!(
        "# Commit rows of log schema version {version}: one of each refusal a kernel move can journal, on the real cluster \
         log's first commit, frozen by checks/log-frozen/frozen.rs --freeze-refusals.\n"
    );
    for (at, reason) in (100_u64..).zip(one_of_each()) {
        let named = form(&reason);
        first.position = at;
        first.refused = Some(reason);
        match first.to_row() {
            Ok(row) => text.push_str(&format!("{} {}\n", hex(&log_key(at)), hex(&row))),
            Err(why) => {
                println!("one-log-schema-frozen: a row of the refusal \"{named}\" does not write: {}", why.0);
                return ExitCode::FAILURE;
            }
        }
    }
    match fs::write(path, text) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            println!("one-log-schema-frozen: {path} could not be written: {why}");
            ExitCode::FAILURE
        }
    }
}

/// The control log's two rows of a proposal a release before 27 Nov held: its start, and its end with `held` true.
fn held_proposal(first: &CommitRecord, parent: &str) -> [CommitRecord; 2] {
    let row = |fields: Vec<(&str, Value)>| WrittenRecord {
        record: name("Proposal"),
        id: OpaqueId::new(HELD_AT.to_string()),
        fields: fields.into_iter().map(|(field, value)| (name(field), value)).collect(),
    };
    let mut start = first.clone();
    start.position = HELD_AT;
    start.action = name("Propose");
    start.written = vec![row(vec![
        ("bundle", text(HELD_BUNDLE)),
        ("parent", text(parent)),
        ("holder_epoch", Value::Int(Int::from_i128(1))),
    ])];
    let mut end = first.clone();
    end.position = HELD_AT + 1;
    end.action = name("EndAdmission");
    end.written = vec![row(vec![("held", Value::Bool(true))])];
    [start, end]
}

/// The parent the held verdict names, the version it was compared with.
fn held_parent() -> Result<String, String> {
    let verdict = fs::read_to_string(HELD_VERDICT).map_err(|why| format!("{HELD_VERDICT} can't be read: {why}"))?;
    verdict
        .lines()
        .find_map(|line| line.strip_prefix("compared-with "))
        .map(str::to_owned)
        .ok_or_else(|| format!("{HELD_VERDICT} names no version it was compared with"))
}

fn freeze_held(path: &str) -> ExitCode {
    let first = cluster_log_rows().and_then(|rows| {
        let (_, value) = rows.rows.iter().find(|(key, _)| key.starts_with(LOG_PREFIX)).ok_or("the cluster log wrote no commit")?;
        CommitRecord::from_row(value).map_err(|why| why.0)
    });
    let made = first.and_then(|first| Ok(held_proposal(&first, &held_parent()?)));
    let commits = match made {
        Ok(commits) => commits,
        Err(why) => {
            println!("one-log-schema-frozen: no held proposal could be made: {why}");
            return ExitCode::FAILURE;
        }
    };
    let version = String::from_utf8_lossy(LOG_SCHEMA_VERSION);
    let mut text = format!(
        "# Commit rows of log schema version {version}: a control log's proposal and the end a release before 27 Nov wrote \
         of it held for the app's approver, on the real cluster log's first commit, frozen by checks/log-frozen/frozen.rs \
         --freeze-held.\n"
    );
    for commit in &commits {
        match commit.to_row() {
            Ok(row) => text.push_str(&format!("{} {}\n", hex(&log_key(commit.position)), hex(&row))),
            Err(why) => {
                println!("one-log-schema-frozen: a held proposal's row does not write: {}", why.0);
                return ExitCode::FAILURE;
            }
        }
    }
    match fs::write(path, text) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            println!("one-log-schema-frozen: {path} could not be written: {why}");
            ExitCode::FAILURE
        }
    }
}

/// A frozen control log of this build's version that ends a proposal held reads it refused, `HELD_BEFORE` its reason, and
/// the verdict that held it reads as the record its text is with its held line left out.
fn a_held_proposal_before_reads_refused(broken: &mut Vec<String>) {
    let mut quiet = Vec::new();
    let held: Vec<_> = frozen_files(&mut quiet)
        .into_iter()
        .filter(|(file, version, _)| file.ends_with(HELD_ROWS) && version.as_bytes() == LOG_SCHEMA_VERSION)
        .collect();
    if held.is_empty() {
        broken.push(format!("no frozen file of this build's version ends {HELD_ROWS}, so no held proposal is read"));
    }
    for (file, _, rows) in held {
        let commits: Result<Vec<CommitRecord>, _> = rows.iter().map(|(_, value)| CommitRecord::from_row(value)).collect();
        let Ok(commits) = commits else {
            broken.push(format!("{file}: a row does not read as a commit"));
            continue;
        };
        match admission_in(&commits, HELD_AT, 1) {
            Some(AdmissionOutcome::Refused { why }) if why == HELD_BEFORE => {}
            other => broken.push(format!(
                "{file}: the proposal a release before held reads {other:?}, not refused as \"{HELD_BEFORE}\""
            )),
        }
    }
    let verdict = match fs::read_to_string(HELD_VERDICT) {
        Ok(verdict) => verdict,
        Err(why) => {
            broken.push(format!("{HELD_VERDICT} can't be read: {why}"));
            return;
        }
    };
    if !verdict.lines().any(|line| line == HELD_LINE) {
        broken.push(format!("{HELD_VERDICT} has no \"{HELD_LINE}\" line, so it is no verdict that held a version"));
    }
    let without: String = verdict.lines().filter(|line| *line != HELD_LINE).map(|line| format!("{line}\n")).collect();
    match (VerdictRecord::read(&verdict), VerdictRecord::read(&without)) {
        (Some(read), Some(plain)) if read == plain => {}
        (None, _) => broken.push(format!("{HELD_VERDICT}, a verdict a release before journaled, reads as no record")),
        _ => broken.push(format!("{HELD_VERDICT}'s \"{HELD_LINE}\" line changes the record it reads as")),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let [flag, path] = args.as_slice() {
        if flag == "--freeze" {
            return freeze(path);
        }
        if flag == "--freeze-refusals" {
            return freeze_refusals(path);
        }
        if flag == "--freeze-moved" {
            return freeze_moved(path);
        }
        if flag == "--freeze-held" {
            return freeze_held(path);
        }
    }
    let mut broken = Vec::new();
    frozen_rows_read_as_they_were_written(&mut broken);
    each_refusal_is_a_form_of_its_version(&mut broken);
    a_held_proposal_before_reads_refused(&mut broken);
    for line in &broken {
        println!("one-log-schema-frozen: {line}");
    }
    if broken.is_empty() {
        println!("one-log-schema-frozen: ok");
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
