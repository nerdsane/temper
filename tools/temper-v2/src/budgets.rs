//! The budgets the gate protects (SPEC section 16): numbers measured from the real build.
//!
//! `largest-future` (B-09): the largest future in kernel code, in bytes, as the pinned compiler
//! reports it. Exit 0 means within budget and exit 1 past it. Exit 2 means nothing could be measured,
//! since a failed measurement is an error and never an empty answer.
//!
//! This file is a program of its own, built by the check that runs it with plain `rustc`. It takes
//! only the JSON and source readers from the CLI beside it.

#[path = "json.rs"]
mod json;
#[path = "source.rs"]
mod source;

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

use json::Json;

type Result<T> = std::result::Result<T, String>;

/// B-09's ratchet, in bytes: SPEC's first number, no larger than v1's largest after #88. It only
/// tightens, and raising it needs Sesh's approval, which `land` asks for on any change to this file.
const LARGEST_FUTURE_BUDGET: u64 = 24_720;
/// How the compiler's type-size report starts a line about one type.
const TYPE_LINE: &str = "print-type-size type: `";
/// How the compiler names the type of an async fn's body, an async block or an async closure.
const FUTURE: &str = "{async ";
/// How the compile of one of v2's crates reports a name that crate declares.
const DECLARED_LINE: &str = "budgets declares: ";
/// What declares a name that can head the path of a future written inside it.
const DECLARING: [&str; 9] = [
    "mod", "fn", "struct", "enum", "union", "trait", "type", "const", "static",
];
/// Crates that are in no package's targets but can head a type's path.
const TOOLCHAIN_CRATES: [&str; 5] = ["std", "core", "alloc", "proc_macro", "test"];

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let outcome = match args.split_first() {
        Some((command, [])) if command == "largest-future" => largest_future(),
        Some((rustc, rustc_args)) if Path::new(rustc).file_stem().is_some_and(|stem| stem == "rustc") => {
            return rustc_reporting_sizes(rustc, rustc_args);
        }
        _ => Err("usage: budgets largest-future".to_string()),
    };
    match outcome {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(message) => {
            eprintln!("budgets: {message}");
            ExitCode::from(2)
        }
    }
}

// ---- largest-future ----

/// Rebuilds v2's crates with the compiler reporting each type's size, and reads every future in
/// that report. A generic future has a size only where it is instantiated, which may be in another
/// of v2's crates, so all of them are read. Built with the workspace's dev profile, the one the
/// gate's own build uses.
fn largest_future() -> Result<bool> {
    let crates = crates_in_the_build()?;
    if crates.own.is_empty() {
        return Err("cargo metadata lists no crate in the workspace".to_string());
    }
    let selected: Vec<&str> = crates.own.keys().flat_map(|name| ["-p", name.as_str()]).collect();

    // A crate that cargo finds fresh is not compiled, and then the compiler reports nothing about it.
    let cleaned = Command::new("cargo")
        .args(["clean", "-q", "--locked"])
        .args(&selected)
        .stdin(Stdio::null())
        .status()
        .map_err(|e| format!("cargo clean: {e}"))?;
    if !cleaned.success() {
        return Err("cargo clean failed".to_string());
    }

    let this_program = env::current_exe().map_err(|e| e.to_string())?;
    let mut build = Command::new("cargo")
        .args(["build", "-q", "--locked"])
        .args(&selected)
        .env("RUSTC_WORKSPACE_WRAPPER", this_program)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cargo build: {e}"))?;
    let report = build.stdout.take().ok_or("cargo build gave no output to read")?;

    let mut futures = Vec::new();
    let mut declared = BTreeSet::new();
    let mut unreadable = None;
    for line in BufReader::new(report).split(b'\n') {
        let line = line.map_err(|e| format!("reading cargo build: {e}"))?;
        let line = String::from_utf8_lossy(&line);
        if let Some(name) = line.strip_prefix(DECLARED_LINE) {
            declared.insert(name.to_string());
            continue;
        }
        let Some(described) = line.strip_prefix(TYPE_LINE) else {
            continue;
        };
        if !described.starts_with(FUTURE) {
            continue;
        }
        let Some((name, bytes)) = name_and_bytes(described) else {
            unreadable = Some(line.to_string());
            continue;
        };
        futures.push((bytes, name.to_string()));
    }
    let status = build.wait().map_err(|e| format!("cargo build: {e}"))?;
    if !status.success() {
        return Err(format!("cargo build failed: {status}"));
    }
    if let Some(line) = unreadable {
        return Err(format!("can't read the compiler's report: {line}"));
    }
    let outside = crates.outside.difference(&declared).cloned().collect();
    let in_kernel_code = futures.into_iter().filter(|(_, name)| is_kernel_code(name, &outside));
    let Some((bytes, name)) = in_kernel_code.max() else {
        return Err("the compiler reported no future in kernel code, so nothing was measured".to_string());
    };
    if bytes > LARGEST_FUTURE_BUDGET {
        println!("largest-future: {bytes} B is past the budget of {LARGEST_FUTURE_BUDGET} B: {name}");
        return Ok(false);
    }
    println!("largest-future: {bytes} B, budget {LARGEST_FUTURE_BUDGET} B: {name}");
    Ok(true)
}

/// Cargo runs this in place of rustc for the crates of the workspace alone. The report is an unstable
/// flag, so only these compiles get it and the switch that allows it. A dependency's build script
/// that reads that switch never sees it, so nothing else rebuilds and nothing else reports. A compile
/// whose declared names can't be read fails, since a future could then pass for an outside crate's.
fn rustc_reporting_sizes(rustc: &str, args: &[String]) -> ExitCode {
    let mut command = Command::new(rustc);
    command.args(args);
    // A real compile, and not cargo asking what this rustc can do.
    if args.iter().any(|arg| arg.starts_with("--emit")) {
        if let Err(message) = print_declared_names(rustc, args) {
            eprintln!("budgets: {message}");
            return ExitCode::from(2);
        }
        command.arg("-Zprint-type-sizes").env("RUSTC_BOOTSTRAP", "1");
    }
    match command.status() {
        Ok(status) => ExitCode::from(status.code().and_then(|code| u8::try_from(code).ok()).unwrap_or(2)),
        Err(error) => {
            eprintln!("budgets: {rustc}: {error}");
            ExitCode::from(2)
        }
    }
}

/// Prints the names this crate declares, read from the compiler's own view of it, with every macro
/// and included file expanded. The report names a future of the crate being compiled from that
/// crate's root, so a module called `log` reads just like the crate called `log`. A name in another
/// position, such as `*const log::Record`, is the path to something else and is left out.
fn print_declared_names(rustc: &str, args: &[String]) -> Result<()> {
    let expanded = Command::new(rustc)
        .args(args)
        .arg("-Zunpretty=expanded")
        .env("RUSTC_BOOTSTRAP", "1")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|e| format!("{rustc}: {e}"))?;
    if !expanded.status.success() {
        return Err(format!("the compiler could not expand a crate: {}", expanded.status));
    }
    let tokens = source::scan(&String::from_utf8_lossy(&expanded.stdout)).tokens;
    let declared = tokens.windows(3).filter_map(|window| match window {
        [keyword, name, after] if DECLARING.contains(&keyword.as_str()) && after != "::" => Some(name),
        _ => None,
    });
    for name in declared.collect::<BTreeSet<_>>() {
        println!("{DECLARED_LINE}{name}");
    }
    Ok(())
}

/// v2's crates, which SPEC section 0 calls kernel crates, each with its directory, and the names of
/// all the others in the build, the pinned runtime's included. v2's crates are the workspace's, the
/// same ones cargo runs the wrapper for.
struct CratesInTheBuild {
    own: BTreeMap<String, PathBuf>,
    outside: BTreeSet<String>,
}

fn crates_in_the_build() -> Result<CratesInTheBuild> {
    let out = Command::new("cargo")
        .args(["metadata", "--locked", "--format-version", "1"])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cargo metadata: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "cargo metadata: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let metadata = Json::parse(&String::from_utf8_lossy(&out.stdout)).map_err(|e| format!("cargo metadata: {e}"))?;
    let members = metadata.get("workspace_members").arr();
    let mut crates = CratesInTheBuild {
        own: BTreeMap::new(),
        outside: TOOLCHAIN_CRATES.iter().map(|name| name.to_string()).collect(),
    };
    for package in metadata.get("packages").arr() {
        if members.iter().any(|member| member.str() == package.get("id").str()) {
            let name = package.get("name").str().unwrap_or_default().to_string();
            let manifest = Path::new(package.get("manifest_path").str().unwrap_or_default());
            let dir = manifest
                .parent()
                .ok_or("cargo metadata: a manifest with no directory")?;
            crates.own.insert(name, dir.to_path_buf());
        } else {
            let targets = package.get("targets").arr().iter();
            let names = targets.filter_map(|target| target.get("name").str());
            crates.outside.extend(names.map(|name| name.replace('-', "_")));
        }
    }
    Ok(crates)
}

/// The name and size in a report line, from after its opening quote: `NAME`: SIZE bytes, ...
fn name_and_bytes(described: &str) -> Option<(&str, u64)> {
    let (name, size) = described.rsplit_once("`: ")?;
    let (bytes, _) = size.split_once(" bytes")?;
    Some((name, bytes.parse().ok()?))
}

/// Is this future written in v2's own code, and not in the pinned runtime or a dependency? The
/// compiler names a future's type by where it was written: `{async fn body of PATH}`, or
/// `{async block@PATH}` and `{async closure body@PATH}`, where PATH is a source file for a future of
/// the crate being compiled. A crate compiled here is one of v2's, so only a PATH headed by an
/// outside crate is left out, and `outside` holds no name v2's own crates declare. An unknown head
/// counts, which can only make the number larger.
fn is_kernel_code(name: &str, outside: &BTreeSet<String>) -> bool {
    let written_at = match name.strip_prefix("{async fn body of ") {
        Some(path) => path,
        None => name.split_once('@').map_or(name, |(_, path)| path),
    };
    let is_ours = |path: &str| !outside.contains(crate_of(path));
    match written_at.strip_prefix('<') {
        // An impl lives in the crate of its type or of its trait, so either being v2's makes it v2's.
        Some(head) => is_ours(head) || trait_of_impl(head).is_some_and(is_ours),
        None => is_ours(written_at),
    }
}

/// The trait in `Type as Trait>::method`, past any ` as ` inside the type's own brackets.
fn trait_of_impl(head: &str) -> Option<&str> {
    let mut depth = 0;
    for (at, c) in head.char_indices() {
        match c {
            '<' | '(' | '[' | '{' => depth += 1,
            '>' if head[..at].ends_with('-') => {}
            '>' | ')' | ']' | '}' => depth -= 1,
            ' ' if depth == 0 && head[at..].starts_with(" as ") => return Some(&head[at + 4..]),
            _ => {}
        }
    }
    None
}

/// The first word of a path, past what can come before a type's own path. A source file names no
/// crate, so it gives nothing, however its first directory is spelled: `/home` is a crate's name too.
fn crate_of(path: &str) -> &str {
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    let mut rest = path.trim_start_matches(|c| !is_word(c));
    for keyword in ["mut ", "dyn "] {
        rest = rest
            .strip_prefix(keyword)
            .unwrap_or(rest)
            .trim_start_matches(|c| !is_word(c));
    }
    let word = rest.split(|c| !is_word(c)).next().unwrap_or(rest);
    if rest[word.len()..].starts_with(['/', '.']) {
        ""
    } else {
        word
    }
}
