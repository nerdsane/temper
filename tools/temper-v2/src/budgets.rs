//! The budgets the gate protects (SPEC section 16): numbers measured from the real build.
//!
//! `largest-future` (B-09): the largest future in kernel code, in bytes, as the pinned compiler
//! reports it.
//!
//! `lines-and-packages` (B-13): each kernel crate's lines, those lines with the pinned runtime's, and
//! the outside packages resolved.
//!
//! Exit 0 means within budget and exit 1 past it. Exit 2 means nothing could be measured, since a
//! failed measurement is an error and never an empty answer.
//!
//! This file is a program of its own, built by the check that runs it with plain `rustc`. It takes
//! only the JSON and source readers from the CLI beside it.

#[path = "json.rs"]
mod json;
#[path = "source.rs"]
mod source;

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

use json::Json;

type Result<T> = std::result::Result<T, String>;

/// B-09's ratchet, in bytes: SPEC's first number, no larger than v1's largest after #88. It only
/// tightens, and raising it needs Sesh's words.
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
/// B-13's line budgets, each crate's count at the close of the stage that built it. No stage has
/// closed, and one closes only at Sesh's word. A close adds that crate's row here, and a plant
/// against it. A row only tightens, and raising one needs Sesh's approval, as for B-09's above.
const LINE_BUDGETS: [(&str, u64); 0] = [];
/// B-13's number for the lines of the kernel crates, v2's own. It began as v1's non-test lines, 185,617, for the
/// kernel crates and the pinned runtime together. Every newline counts, and that holds about 42,000 lines of Verus
/// proof in comments, which v1 had no form of. Sesh raised it (decision 101: "yes (recommneded) to all decisions") to
/// what main and `temper-serve` needed on 9 November, 188,397, and about 5% over. Then, with temperd's latest
/// (decision 118: "get uh latest temper D on main"), it holds v2's own crates alone, and the pinned runtime's lines are
/// said on a line of their own. Raised by Sesh, decision 192 (a), 11 November ("raise"), from 197,800, with main at
/// 197,847: measured plus 5%, under decision 108's rule.
const TOTAL_LINES_BELOW: u64 = 207_700;
/// What B-13 counts from decision 192 (j) on: implementation code alone, the lines that hold code outside comments and
/// outside the Verus proof blocks (`/*@ ... @*/`), in the crates a node runs and in admission's. Its budget is set once
/// decision 192 (i)'s cut of comments lands, measured plus 5%; until then TOTAL_LINES_BELOW holds every newline.
const NODE_CRATES: [&str; 12] = [
    "temper-serve",
    "temper-api",
    "temper-host",
    "temper-egress",
    "temper-policy",
    "temper-io",
    "temper-wasm",
    "temper-module-engine",
    "temper-module-load",
    "temper-kernel",
    "temper-step",
    "temper-ir",
];
const ADMISSION_CRATES: [&str; 5] = ["temper-check", "temper-quint", "temper-quint-parser", "temper-admission", "temper-bundle"];
/// Said on a line of their own and not counted (decision 192 (j)): the simulator, the scenarios, the tool, the models
/// and the checks.
const REPORTED_CRATES: [&str; 3] = ["temper-sim", "temper-scenarios", "temper-v2"];
const REPORTED_FOLDERS: [&str; 3] = ["models", "checks", "scenarios"];
/// B-13's first number for the outside packages: they stay below upstream's.
const OUTSIDE_PACKAGES_BELOW: usize = 664;
/// B-13's list of the outside packages, one `name version source` a line, with no source for one from
/// the tree. A change that adds a package or a version fails until its line is here, and adding a line
/// needs Sesh's words, as raising a budget does. Taking a package away needs nothing.
const APPROVED_OUTSIDE_PACKAGES: &str = include_str!("outside-packages.txt");
/// The pinned runtime. Its lines are counted and said on a line of their own, and they are no part of the total, which
/// is v2's own (decision 118).
const PINNED_RUNTIME: &str = "vendor/temperd";
/// The file that lists the kernel crates, for B-13's reading of SPEC section 0.
const CRATE_LIST: &str = "checks/crates.txt";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let outcome = match args.split_first() {
        Some((command, [])) if command == "largest-future" => largest_future(),
        Some((command, [])) if command == "lines-and-packages" => lines_and_packages(),
        Some((rustc, rustc_args)) if Path::new(rustc).file_stem().is_some_and(|stem| stem == "rustc") => {
            return rustc_reporting_sizes(rustc, rustc_args);
        }
        _ => Err("usage: budgets largest-future | lines-and-packages".to_string()),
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

// ---- lines-and-packages ----

/// Measures B-13 on the tree as it stands, and reports every number past its budget and every outside
/// package not on the approved list. Main moves by plain git, so what makes either a protected change
/// is the gate: it stays red until the budget or the list changes, and each of those needs Sesh's words.
fn lines_and_packages() -> Result<bool> {
    let root = env::current_dir().map_err(|e| e.to_string())?;
    let crates = crates_in_the_build()?;
    let runtime_dir = root.join(PINNED_RUNTIME);

    // A listed crate with no package is not written yet, so it has no lines. No previous release
    // exists, so none of its crates is here to leave out. A package the list misses fails the
    // crate-graph check, and its lines can't hide from this count meanwhile.
    let listed = crates_listed(&root)?;
    let own: BTreeSet<&str> = listed.iter().chain(crates.own.keys()).map(String::as_str).collect();
    let mut lines = BTreeMap::new();
    for name in &own {
        let dir = crates.own.get(*name);
        lines.insert(*name, dir.map_or(Ok(0), |dir| lines_under(dir, &root))?);
    }
    let kernel: u64 = lines.values().sum();
    let runtime = lines_under(&runtime_dir, &root)?;
    if kernel == 0 || runtime == 0 {
        return Err(format!(
            "nothing was measured: {kernel} lines in the kernel crates, {runtime} in {PINNED_RUNTIME}"
        ));
    }
    let outside = outside_packages(&root, &runtime_dir, &own)?;

    // v2's own crates are the total. The pinned runtime is said apart, and holds to no number here.
    let total = kernel;
    for (name, count) in &lines {
        println!("lines: {name}: {count}");
    }
    println!("lines: v2's crates, every newline {total}, budget below {TOTAL_LINES_BELOW}");
    let code_of = |names: &[&str]| -> Result<u64> {
        let dirs = names.iter().filter_map(|name| crates.own.get(*name));
        dirs.map(|dir| code_under(dir, &root, false)).sum()
    };
    let (node, admission) = (code_of(&NODE_CRATES)?, code_of(&ADMISSION_CRATES)?);
    println!(
        "lines: implementation {}, what a node runs {node} and admission {admission}, its budget set once decision 192 \
         (i)'s cut lands",
        node + admission
    );
    let mut reported = Vec::new();
    for name in REPORTED_CRATES {
        reported.push(format!("{name} {}", code_of(&[name])?));
    }
    for folder in REPORTED_FOLDERS {
        reported.push(format!("{folder}/ {}", code_under(&root.join(folder), &root, true)?));
    }
    println!("lines: reported, not counted: {}", reported.join(", "));
    println!("lines: pinned runtime {runtime}, in {PINNED_RUNTIME}, no part of the total");
    println!(
        "outside packages: {}, budget below {OUTSIDE_PACKAGES_BELOW}",
        outside.len()
    );

    let mut within = true;
    let grouped = |name: &&str| [&NODE_CRATES[..], &ADMISSION_CRATES, &REPORTED_CRATES].iter().any(|group| group.contains(name));
    for name in own.iter().filter(|name| !grouped(name)) {
        println!("lines: {name} is in no group of decision 192 (j): a node's, admission's, or one only reported");
        within = false;
    }
    for (name, budget) in LINE_BUDGETS {
        let Some(count) = lines.get(name) else {
            return Err(format!("{name} has a line budget and is not in {CRATE_LIST}"));
        };
        if *count > budget {
            println!("lines: {name} has {count}, past its budget of {budget}");
            within = false;
        }
    }
    if total >= TOTAL_LINES_BELOW {
        println!("lines: the total of {total} is not below {TOTAL_LINES_BELOW}");
        within = false;
    }
    if outside.len() >= OUTSIDE_PACKAGES_BELOW {
        println!(
            "outside packages: {} is not below {OUTSIDE_PACKAGES_BELOW}",
            outside.len()
        );
        within = false;
    }
    let approved: BTreeSet<&str> = APPROVED_OUTSIDE_PACKAGES.lines().collect();
    for package in &outside {
        let line = package.list_line();
        if !approved.contains(line.as_str()) {
            println!("outside packages: not approved: {line}");
            within = false;
        }
    }
    Ok(within)
}

/// The crates the crate list names.
fn crates_listed(root: &Path) -> Result<Vec<String>> {
    let path = root.join(CRATE_LIST);
    let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let name = |line: &str| match line.split_whitespace().collect::<Vec<_>>()[..] {
        ["crate", name, ..] => Some(name.to_string()),
        _ => None,
    };
    Ok(text.lines().filter_map(name).collect())
}

/// The lines under a directory, as v1's were counted: the newlines in every `.rs` file there that
/// `counts_as_lines` keeps.
fn lines_under(dir: &Path, root: &Path) -> Result<u64> {
    let mut lines = 0;
    for file in source::all_files(dir, root) {
        if counts_as_lines(file.strip_prefix(dir).unwrap_or(&file)) {
            let bytes = fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
            lines += bytes.iter().filter(|&&byte| byte == b'\n').count() as u64;
        }
    }
    Ok(lines)
}

/// The lines that hold code under a directory (decision 192 (j)): in each `.rs` file `counts_as_lines` keeps, a line
/// with anything but whitespace outside comments and outside Verus proof blocks (`/*@ ... @*/`); a literal is code.
/// In any other file of a folder only reported, as a model's or a script's, a line that isn't blank.
fn code_under(dir: &Path, root: &Path, other_files: bool) -> Result<u64> {
    let mut lines = 0;
    for file in source::all_files(dir, root) {
        let inside = file.strip_prefix(dir).unwrap_or(&file);
        let rust = inside.extension().is_some_and(|ext| ext == "rs");
        // A crate counts its Rust alone: a manifest is no implementation.
        if (rust && !counts_as_lines(inside)) || (!rust && !other_files) {
            continue;
        }
        let bytes = fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        let text = String::from_utf8_lossy(&bytes);
        lines += if rust {
            code_lines(&text)
        } else {
            text.lines().filter(|line| !line.trim().is_empty()).count() as u64
        };
    }
    Ok(lines)
}

/// The lines of Rust source that hold code: not blank, not only a comment, not inside a Verus proof block.
fn code_lines(text: &str) -> u64 {
    #[derive(PartialEq)]
    enum In {
        Code,
        Line,
        Block(u32),
        Proof,
        Text,
        Raw(usize),
    }
    let chars: Vec<char> = text.chars().collect();
    let at = |i: usize| chars.get(i).copied().unwrap_or('\0');
    let (mut i, mut state, mut holds, mut lines) = (0, In::Code, false, 0u64);
    while i < chars.len() {
        let (c, next) = (chars[i], at(i + 1));
        if c == '\n' {
            lines += u64::from(holds);
            holds = false;
            if state == In::Line {
                state = In::Code;
            }
            i += 1;
            continue;
        }
        let step = match state {
            In::Code if c == '/' && next == '/' => {
                state = In::Line;
                2
            }
            In::Code if c == '/' && next == '*' && at(i + 2) == '@' => {
                state = In::Proof;
                3
            }
            In::Code if c == '/' && next == '*' => {
                state = In::Block(1);
                2
            }
            In::Code if c == '"' => {
                (state, holds) = (In::Text, true);
                1
            }
            In::Code if c == 'r' && matches!(next, '"' | '#') && !(i > 0 && (chars[i - 1].is_alphanumeric() || chars[i - 1] == '_')) => {
                let hashes = chars[i + 1..].iter().take_while(|c| **c == '#').count();
                holds = true;
                if at(i + 1 + hashes) == '"' {
                    state = In::Raw(hashes);
                    hashes + 2
                } else {
                    1
                }
            }
            In::Code if c == '\'' && at(i + 2) == '\'' => {
                holds = true;
                3
            }
            In::Code if c == '\'' && next == '\\' => {
                holds = true;
                chars[i + 2..].iter().take(10).position(|c| *c == '\'').map_or(1, |end| end + 3)
            }
            In::Code => {
                holds |= !c.is_whitespace();
                1
            }
            In::Line => 1,
            In::Block(depth) if c == '/' && next == '*' => {
                state = In::Block(depth + 1);
                2
            }
            In::Block(depth) if c == '*' && next == '/' => {
                state = if depth == 1 { In::Code } else { In::Block(depth - 1) };
                2
            }
            In::Block(_) => 1,
            In::Proof if c == '@' && next == '*' && at(i + 2) == '/' => {
                state = In::Code;
                3
            }
            In::Proof => 1,
            // An escape is two characters, but a line's end after `\` still ends the line.
            In::Text if c == '\\' && next != '\n' => {
                holds = true;
                2
            }
            In::Text => {
                holds = true;
                if c == '"' {
                    state = In::Code;
                }
                1
            }
            In::Raw(hashes) => {
                holds = true;
                if c == '"' && chars[i + 1..].iter().take(hashes).filter(|c| **c == '#').count() == hashes {
                    state = In::Code;
                    hashes + 1
                } else {
                    1
                }
            }
        };
        i += step;
    }
    lines + u64::from(holds)
}

/// Does this file count, by its path inside the directory being counted? Blank lines, comments and
/// test code inside a file all count. Left out are `tests/` and `benches/` directories and files
/// named `*_test.rs`, `test_*.rs` or `tests.rs`. Above that directory the path says nothing, so a
/// checkout under a directory called `tests` counts all the same.
fn counts_as_lines(inside: &Path) -> bool {
    let name = inside.file_name().unwrap_or_default().to_string_lossy();
    let in_left_out_directory = inside
        .parent()
        .is_some_and(|dirs| dirs.iter().any(|dir| dir == "tests" || dir == "benches"));
    name.ends_with(".rs")
        && !name.ends_with("_test.rs")
        && !name.starts_with("test_")
        && name != "tests.rs"
        && !in_left_out_directory
}

/// Every package the kernel resolves that is not one of its own crates. That is the root lock and
/// every lock in the pinned runtime, whose own crates count too. A runtime package the kernel doesn't
/// link yet still counts, which can only make the number larger. A package from a registry is outside
/// even when it shares a name with one of v2's crates.
fn outside_packages(root: &Path, runtime_dir: &Path, own: &BTreeSet<&str>) -> Result<BTreeSet<LockedPackage>> {
    let is_lock = |path: &PathBuf| path.ends_with("Cargo.lock");
    let runtime_locks: Vec<PathBuf> = source::all_files(runtime_dir, root)
        .into_iter()
        .filter(is_lock)
        .collect();
    if runtime_locks.is_empty() {
        return Err(format!("{PINNED_RUNTIME} has no Cargo.lock"));
    }
    let mut outside = BTreeSet::new();
    for lock in runtime_locks.iter().chain([&root.join("Cargo.lock")]) {
        for package in locked_packages(lock)? {
            if !package.source.is_empty() || !own.contains(package.name.as_str()) {
                outside.insert(package);
            }
        }
    }
    if outside.is_empty() {
        return Err("the lock files resolve no outside package, so nothing was measured".to_string());
    }
    Ok(outside)
}

/// One package in a `Cargo.lock`. Its source is empty when it comes from the tree.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct LockedPackage {
    name: String,
    version: String,
    source: String,
}

impl LockedPackage {
    /// How the approved list names this package.
    fn list_line(&self) -> String {
        let line = format!("{} {} {}", self.name, self.version, self.source);
        line.trim_end().to_string()
    }
}

fn locked_packages(lock: &Path) -> Result<Vec<LockedPackage>> {
    let text = fs::read_to_string(lock).map_err(|e| format!("{}: {e}", lock.display()))?;
    let package = |entry: &str| {
        let field = |key: &str| {
            let value = entry.lines().find_map(|line| line.strip_prefix(key));
            value.map(|value| value.trim_matches('"').to_string())
        };
        let (Some(name), Some(version)) = (field("name = "), field("version = ")) else {
            return Err(format!("{}: a package with no name or version", lock.display()));
        };
        let source = field("source = ").unwrap_or_default();
        Ok(LockedPackage { name, version, source })
    };
    text.split("[[package]]").skip(1).map(package).collect()
}
