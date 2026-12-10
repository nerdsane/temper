//! `checks/49-one-authorizer` (S-AUTH-04), what the compiler says of the tree: its dump of every body of every target of
//! every crate, once names and types resolve. So an alias, a glob import or a macro hides nothing, and a comment or
//! a string counts for nothing. Exit 1 is a broken rule and exit 2 means the check could not run, as in `reading.rs`.
//!
//! - `Authorized`'s mint is called only by the policy crate, from its authorizer's `authorize`, or taken as a value nowhere
//!   else, and that authorizer does call it, so a run that reads nothing fails.
//! - An `Authorized` value is built only by the mint, and an `AuthorizedMove` only by `authorize`, which asks
//!   the value trait.
//! - Among the kernel crates only `written_records` turns what a step computed into what a commit writes. A
//!   `WrittenRecord` is otherwise built only by what reads a row back, and by the kernel-run actors and the journal of
//!   a store outside every actor, which write no record of the app.
//! - `MoveMachine`'s one way to a commit's records goes through the authorizer.
//!
//! What this can't see: a commit's records set from something other than a `WrittenRecord` built here, such as one
//! read from an older row, which `checks/44-secret-type` holds to its list of what fills a commit.

use std::collections::BTreeSet;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, ExitCode, Stdio};

#[allow(dead_code)]
#[path = "../../tools/temper-v2/src/structure/reading.rs"]
mod reading;

use reading::json::Json;
use reading::{Crate, Result, Workspace, finish, workspace};

const POLICY: &str = "temper-policy";
const THE_MINT: &str = "authorized::{impl#";
const MINT_ENDS: &str = "}::mint";
const THE_ASKING: &str = "authorized::PolicySide::authorize";
const AUTHORIZE_FUNCTION: &str = "authorized::authorize";
const AUTHORIZED: &str = "authorized::Authorized";
const AUTHORIZED_MOVE: &str = "authorized::AuthorizedMove";
const WRITTEN_RECORD: &str = "commit::WrittenRecord";
/// Who may build a `WrittenRecord`, by where it sits in `temper-kernel`: the authorizer's end, what the compiler derives to
/// copy one, what reads a row back, and what commits no record of the app: the kernel's own logs, and an index's copy of
/// a record, a record of the kernel's set named for the one it copies (S-READ-04, W-index-copy, decision 222).
const BUILDS_WRITTEN: [(&str, &str); 7] = [
    ("commit::written_records", ""),
    ("commit::{impl#", "}::clone"),
    ("commit::{impl#", "}::from_row"),
    ("outside::{impl#", "}::to_written"),
    ("platform::", ""),
    ("control::", ""),
    ("commit::index::copy_of", ""),
];
/// What must be there for the rules to mean anything.
const KERNEL_AUTHORIZER: &str = "commit::{impl#";
const ASK_POLICY_ENDS: &str = "}::ask_policy";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let [_, built] = args.as_slice() else {
        eprintln!("usage: structure <a directory to build in>");
        return ExitCode::from(2);
    };
    finish("one-authorizer", rules(Path::new(built)))
}

/// What a line of a body's dump names of this crate, past its name.
fn into_crate<'a>(line: &'a str, krate: &str) -> Option<&'a str> {
    let (_, after) = line.split_once(&format!(" ~ {krate}["))?;
    let (_, after) = after.split_once("]::")?;
    after.split(')').next()
}

/// The function this line calls or takes as a value, in this crate.
fn function_of<'a>(line: &'a str, krate: &str) -> Option<&'a str> {
    let (_, named) = line.strip_prefix("ty: FnDef(DefId(")?.split_once(" ~ ")?;
    let (_, path) = named.strip_prefix(&format!("{krate}["))?.split_once("]::")?;
    path.split(')').next()
}

/// The struct this line says a literal builds, in this crate. Only a struct literal's `adt_def` opens with `did:` by
/// itself on a line, as the compiler writes it.
fn built_struct<'a>(line: &'a str, krate: &str) -> Option<&'a str> {
    let (_, named) = line.strip_prefix("did: DefId(")?.split_once(" ~ ")?;
    let (_, path) = named.strip_prefix(&format!("{krate}["))?.split_once("]::")?;
    path.split(')').next()
}

fn is_the_mint(path: &str) -> bool {
    path.starts_with(THE_MINT) && path.ends_with(MINT_ENDS)
}

fn metadata(ws: &Workspace) -> Result<Json> {
    let out = Command::new("cargo")
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .current_dir(&ws.root)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cargo metadata: {e}"))?;
    if !out.status.success() {
        return Err(format!("cargo metadata: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    Json::parse(&String::from_utf8_lossy(&out.stdout)).map_err(|e| format!("cargo metadata: {e}"))
}

/// What picks each of a crate's targets for `cargo rustc`.
fn targets_of(metadata: &Json, krate: &Crate) -> Result<Vec<Vec<String>>> {
    let mut targets = Vec::new();
    for package in metadata.get("packages").arr() {
        if package.get("name").str() != Some(krate.name.as_str()) {
            continue;
        }
        for target in package.get("targets").arr() {
            let name = target.get("name").str().unwrap_or_default().to_string();
            let kind = target.get("kind").arr().first().and_then(|kind| kind.str()).unwrap_or_default();
            match kind {
                "bin" | "test" | "bench" | "example" => targets.push(vec![format!("--{kind}"), name]),
                "custom-build" => {}
                _ => targets.push(vec!["--lib".to_string()]),
            }
        }
    }
    if targets.is_empty() {
        return Err(format!("cargo metadata names no target of {}", krate.name));
    }
    Ok(targets)
}

/// What the rules found so far, and what they must have seen.
#[derive(Default)]
struct Seen {
    broken: BTreeSet<String>,
    authorizer_mints: usize,
    authorization_calls: usize,
    ask_policy_requires_authorization: usize,
    written_by_authorized_move: usize,
}

impl Seen {
    fn read(&mut self, krate: &Crate, owner: &str, span: &str, line: &str) {
        let name = krate.name.as_str();
        // What is in the step's own crate has no crate of its own to be told apart from: a dump names its own crate
        // the same way, so the path is enough.
        if let Some(path) = function_of(line, "temper_step") {
            if is_the_mint(path) {
                if name == POLICY && owner.ends_with("}::authorize") {
                    self.authorizer_mints += 1;
                } else {
                    self.broken
                        .insert(format!("{span}: {name}: {owner} reaches the mint, and only the policy crate's authorizer may"));
                }
            }
            if path == THE_ASKING && owner == AUTHORIZE_FUNCTION {
                self.authorization_calls += 1;
            }
            if path == AUTHORIZE_FUNCTION && owner.starts_with(KERNEL_AUTHORIZER) && owner.ends_with(ASK_POLICY_ENDS) {
                self.ask_policy_requires_authorization += 1;
            }
        }
        if let Some(path) = built_struct(line, "temper_step") {
            if path == AUTHORIZED && !is_the_mint(owner) {
                self.broken
                    .insert(format!("{span}: {name}: {owner} builds an Authorized value, and only the mint may"));
            }
            if path == AUTHORIZED_MOVE && owner != AUTHORIZE_FUNCTION {
                self.broken
                    .insert(format!("{span}: {name}: {owner} builds an AuthorizedMove, and only {AUTHORIZE_FUNCTION} may"));
            }
        }
        if !krate.is_kernel() && !krate.is_core() {
            return;
        }
        if built_struct(line, "temper_kernel") == Some(WRITTEN_RECORD) {
            let may = |(starts, ends): &(&str, &str)| owner.starts_with(starts) && owner.ends_with(ends);
            if !BUILDS_WRITTEN.iter().any(may) {
                self.broken
                    .insert(format!("{span}: {name}: {owner} builds what a commit writes with no Authorized value"));
            }
            if owner == BUILDS_WRITTEN[0].0 {
                self.written_by_authorized_move += 1;
            }
        }
    }

    fn missing(&self) -> Vec<String> {
        let mut missing = Vec::new();
        let mut unless = |seen: usize, what: &str| {
            if seen == 0 {
                missing.push(format!("this run read no {what}, so these rules read nothing"));
            }
        };
        unless(self.authorizer_mints, "call of the mint from the policy crate's authorizer");
        unless(self.authorization_calls, "call of the value trait from the authorizer's function");
        unless(self.ask_policy_requires_authorization, "call of the authorizer's function from the machine");
        unless(self.written_by_authorized_move, "commit's records built from what the authorizer let through");
        missing
    }
}

/// One target's dump, which for a big crate is far too much to hold.
fn read_target(ws: &Workspace, krate: &Crate, target: &[String], built: &Path, seen: &mut Seen) -> Result<()> {
    // In a file, since a pipe nobody reads while the dump comes out would stop the dump.
    let said = built.join("dump-said");
    let mut command = Command::new("cargo");
    command
        .args(["rustc", "-q", "--locked", "--profile", "check", "-p", &krate.name])
        .args(target)
        .args(["--", "-Zunpretty=thir-tree"])
        .current_dir(&ws.root)
        .env("RUSTC_BOOTSTRAP", "1")
        .env("CARGO_TARGET_DIR", built.join("dump"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::from(File::create(&said).map_err(|e| format!("{}: {e}", said.display()))?));
    let mut child = command.spawn().map_err(|e| format!("cargo rustc: {e}"))?;
    let stdout = child.stdout.take().ok_or("cargo rustc gave no output")?;
    let mut owner = String::new();
    let mut span = String::new();
    for line in BufReader::new(stdout).lines() {
        let line = line.map_err(|e| format!("reading {}'s dump: {e}", krate.name))?;
        let trimmed = line.trim_start();
        if let Some(place) = trimmed.strip_prefix("span: ").map(|place| place.trim_end_matches(',')) {
            span.clear();
            span.push_str(place);
        }
        // The dump opens each body with its path, and only then says what it holds.
        if trimmed.starts_with("DefId(0:") && trimmed.ends_with("):") {
            if let Some((_, after)) = trimmed.split_once(" ~ ")
                && let Some((_, path)) = after.split_once("]::")
            {
                owner.clear();
                owner.push_str(path.trim_end_matches("):"));
            }
        }
        seen.read(krate, &owner, &span, trimmed);
    }
    let status = child.wait().map_err(|e| format!("cargo rustc: {e}"))?;
    if !status.success() {
        let stderr = std::fs::read_to_string(&said).unwrap_or_default();
        return Err(format!("{} did not compile: {stderr}", krate.name));
    }
    Ok(())
}

fn rules(built: &Path) -> Result<Vec<String>> {
    let ws = workspace()?;
    let metadata = metadata(&ws)?;
    let mut seen = Seen::default();
    for krate in ws.crates.iter().filter(|krate| !krate.is_tool()) {
        for target in targets_of(&metadata, krate)? {
            read_target(&ws, krate, &target, built, &mut seen)?;
        }
    }
    let missing = seen.missing();
    if !missing.is_empty() {
        return Err(missing.join("; "));
    }
    Ok(seen.broken.into_iter().collect())
}
