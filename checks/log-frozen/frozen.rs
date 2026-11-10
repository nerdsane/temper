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
//! - Each frozen row of any other version is refused, so a build that reads an older version as its own is found.
//! - This build's version has frozen rows, and every file here is a frozen file with rows in it.
//!
//! `frozen --freeze <file>` writes the rows the real cluster log's moves below leave, as this build's version's: the build
//! that defines a version runs it once. The script builds this file against the real crates and runs it from the
//! repository's root. Exit 1 is a broken rule.

use std::collections::BTreeMap;
use std::fs;
use std::process::ExitCode;

use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::values::{Name, OpaqueId, Value};
use temper_kernel::commit::CommitRecord;
use temper_kernel::log::{LOG_PREFIX, LOG_SCHEMA_VERSION, log_key};
use temper_kernel::platform::{CLUSTER_LOG, PlatformAction, PlatformMachine, PlatformReply, PlatformRequest, field};
use temper_kernel::scope::mint_running;
use temper_kernel::{ActorMachine, MachineError, Row, Txn};

/// Where the frozen files are, from the repository's root.
const FROZEN: &str = "checks/log-frozen";
const NOW: u64 = 1_800_000_000_000;

// ---- what a shell does ----

/// One actor's rows behind the transaction.
#[derive(Default)]
struct Rows {
    rows: BTreeMap<Vec<u8>, Vec<u8>>,
}

impl Txn for Rows {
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
/// another version is refused, and this build's version has some.
fn frozen_rows_read_as_they_were_written(broken: &mut Vec<String>) {
    let ours = String::from_utf8_lossy(LOG_SCHEMA_VERSION).into_owned();
    let mut of_ours = 0_usize;
    for (file, version, rows) in frozen_files(broken) {
        for (key, value) in rows {
            let shown = format!("{file}: {}", String::from_utf8_lossy(&key));
            let read = CommitRecord::from_row(&value);
            if version != ours {
                if read.is_ok() {
                    broken.push(format!(
                        "the frozen row {shown} of schema version {version} reads in this build, whose version is {ours}"
                    ));
                }
                continue;
            }
            of_ours += 1;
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

/// One move of the real cluster log, as the platform asks it, which must commit.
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

/// The rows the real cluster log leaves after a first start records its issuer, a node joins and a tenant is made, which
/// journals the keys it makes.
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
            println!("one-log-schema-frozen: the real cluster log could not go on: {why}");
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

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let [flag, path] = args.as_slice()
        && flag == "--freeze"
    {
        return freeze(path);
    }
    let mut broken = Vec::new();
    frozen_rows_read_as_they_were_written(&mut broken);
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
