//! `checks/49-one-owner` (C-01) and `checks/49-no-waits-in-a-step` (S-WORK-08): what the compiler says of
//! the tree, read from its own dump of each crate after name resolution and macro expansion. So an alias,
//! a glob import or a macro hides nothing from it, and a comment or a string fakes nothing. The pinned
//! toolchain fixes the dump's form, and a run that finds no function is an error, not a pass.
//!
//! `one-owner`:
//! - Only `temper-step`'s `interpret` gives the IR's effects, targets, follow-ons, expressions and
//!   operators their meaning, with the obligation builder, which runs that step over solver terms. The
//!   loader's checks read the effects and expressions, and no operator. `rule_checks` reads which
//!   expressions read a record. A skin and the harness may write these kinds, and may not match on them.
//!   Any other crate names none. To compute a next record from an effect, a program has to name one.
//! - What holds next records and generated checks has no public way in: each program under
//!   `must-not-compile/` must be refused by the compiler for privacy, and for nothing else.
//! - No two blocks of kernel code are one syntax tree once names and literals are set aside.
//! - Only the checking crate depends on a skin among the kernel crates: one loader calls it.
//!
//! `no-waits`:
//! - `temper-step` depends only on the IR.
//! - The core has no coroutine and names nothing of futures, tasks, pinning, atomics or spinning.
//! - `temper-step` holds no trait object and no function pointer, so no handle can be carried in. The
//!   program `step_takes_only_data.rs` holds the type of `step` itself and of all it takes.
//!
//! What this can't see: a second interpreter that names none of those kinds, which can only read them
//! through their `Debug` text, and a block copied with its shape changed. The script's fixtures and
//! S-VERIFY-05's differential are what catch a meaning that changed.
//!
//! The script builds this file alone, as a program. Exit 1 is a broken rule and exit 2 means the check
//! could not run, as in `reading.rs`.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, ExitCode, Stdio};

#[allow(dead_code)]
#[path = "../../tools/temper-v2/src/structure/reading.rs"]
mod reading;

use reading::json::Json;
use reading::source::is_plain_name;
use reading::{Crate, Result, Workspace, closer, finish, scans, workspace};

/// The kinds that say what a move does, as they sit in the IR, each followed by its variants.
const OPERATORS: [&str; 5] = [
    "kinds::expr::UnaryOp::",
    "kinds::expr::BinaryOp::",
    "kinds::expr::ManyOp::",
    "kinds::expr::BindOp::",
    "kinds::expr::Context::",
];
const MEANINGS: [&str; 4] = [
    "kinds::action::Effect::",
    "kinds::action::Target::",
    "kinds::action::FollowOn::",
    "kinds::expr::Expr::",
];
const SKIN: &str = "temper-quint";
const CHECKING: &str = "temper-check";
const STEP: &str = "temper-step";
const IR: &str = "temper-ir";
/// The compiler's codes for what privacy refuses.
const PRIVACY: [&str; 5] = ["E0451", "E0603", "E0616", "E0624", "E0423"];
/// How long a block has to be before two of one shape are a copy. Smaller ones are the same few calls
/// in a row, which small functions over one type come to by themselves. Counted in tokens with literals
/// set aside.
const SHORTEST_COPY: usize = 100;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let [_, mode, built] = args.as_slice() else {
        eprintln!("usage: structure one-owner|no-waits <a directory to build in>");
        return ExitCode::from(2);
    };
    let built = Path::new(built);
    match mode.as_str() {
        "one-owner" => finish("one-owner", one_owner(built)),
        "no-waits" => finish("no-waits", no_waits(built)),
        other => {
            eprintln!("no mode {other}");
            ExitCode::from(2)
        }
    }
}

/// The crates the compiler reads for these rules. The tool holds no kernel code.
fn read_crates(ws: &Workspace) -> impl Iterator<Item = &Crate> {
    ws.crates.iter().filter(|krate| !krate.is_tool())
}

// ---- the compiler's dump ----

/// One line of a crate's dump with what surrounds it.
struct Place<'a> {
    line: &'a str,
    in_pattern: bool,
    /// What in this crate it sits in, past the crate's name: `loader_checks::walk`.
    owner: &'a str,
    /// The last source place the dump named.
    span: &'a str,
}

/// Runs the compiler's dump of one crate and walks it, which for a big crate is far too much to hold.
/// Returns how many functions it saw.
fn read_dump(ws: &Workspace, krate: &Crate, built: &Path, visit: &mut dyn FnMut(&Place<'_>)) -> Result<usize> {
    // In a file, since a pipe nobody reads while the dump comes out would stop the dump.
    let said = built.join("dump-said");
    let mut command = Command::new("cargo");
    command
        .args(["rustc", "-q", "--locked", "--profile", "check", "-p", &krate.name])
        .current_dir(&ws.root)
        .env("RUSTC_BOOTSTRAP", "1")
        .env("CARGO_TARGET_DIR", built.join("dump"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::from(File::create(&said).map_err(|e| format!("{}: {e}", said.display()))?));
    if krate.dir.join("src/lib.rs").exists() {
        command.arg("--lib");
    } else {
        command.args(["--bin", &krate.name]);
    }
    command.args(["--", "-Zunpretty=hir-tree"]);
    let mut child = command.spawn().map_err(|e| format!("cargo rustc: {e}"))?;
    let stdout = child.stdout.take().ok_or("cargo rustc gave no output")?;
    let mut opened_patterns: Vec<usize> = Vec::new();
    let mut owner = String::new();
    let mut span = String::new();
    let mut functions = 0;
    for line in BufReader::new(stdout).lines() {
        let line = line.map_err(|e| format!("reading {}'s dump: {e}", krate.name))?;
        let trimmed = line.trim_start();
        let indent = line.len() - trimmed.len();
        while opened_patterns.last().is_some_and(|opened| *opened >= indent) {
            opened_patterns.pop();
        }
        if trimmed.starts_with("pat: Pat {") || trimmed.starts_with("Pat {") {
            opened_patterns.push(indent);
        }
        if let Some(place) = trimmed.strip_prefix("span: ").map(|place| place.trim_end_matches(',')) {
            span.clear();
            span.push_str(place);
        }
        if trimmed.starts_with("hir_id: HirId(DefId(0:") || trimmed.starts_with("owner_id: DefId(0:") {
            if let Some(found) = local_path(trimmed) {
                owner.clear();
                owner.push_str(found);
            }
        }
        if trimmed.starts_with("kind: Fn") {
            functions += 1;
        }
        visit(&Place {
            line: trimmed,
            in_pattern: !opened_patterns.is_empty(),
            owner: &owner,
            span: &span,
        });
    }
    let status = child.wait().map_err(|e| format!("cargo rustc: {e}"))?;
    if !status.success() {
        let stderr = std::fs::read_to_string(&said).unwrap_or_default();
        return Err(format!("{} did not compile: {stderr}", krate.name));
    }
    Ok(functions)
}

/// `temper_check::loader_checks::walk` out of `DefId(0:62 ~ temper_check[a6f6]::loader_checks::walk)`, past
/// the crate's name.
fn local_path(line: &str) -> Option<&str> {
    let (_, after) = line.split_once(" ~ ")?;
    let (_, after) = after.split_once("]::")?;
    after.split(')').next()
}

/// The path into the IR this line names, if it names one: `kinds::action::Effect::Set`.
fn into_the_ir(line: &str) -> Option<&str> {
    let (_, after) = line.split_once(" ~ temper_ir[")?;
    let (_, after) = after.split_once("]::")?;
    after.split(')').next()
}

// ---- one-owner ----

fn one_owner(built: &Path) -> Result<Vec<String>> {
    let ws = workspace()?;
    let mut broken = Vec::new();
    let mut functions = 0;
    for krate in read_crates(&ws) {
        functions += read_dump(&ws, krate, built, &mut |place| {
            if let Some(path) = into_the_ir(place.line)
                && let Some(why) = refused_here(krate, place, path)
            {
                let finding = format!("{}: {path}: {why}", place.span);
                if !broken.contains(&finding) {
                    broken.push(finding);
                }
            }
        })?;
    }
    if functions == 0 {
        return Err("the compiler's dumps hold no function, so this read nothing".to_string());
    }
    broken.extend(what_compiled(&ws, built)?);
    broken.extend(copies(&ws));
    broken.extend(who_calls_the_skin(&ws)?);
    Ok(broken)
}

/// Why a crate may not name this kind here, if it may not.
fn refused_here(krate: &Crate, place: &Place<'_>, path: &str) -> Option<&'static str> {
    let is_operator = OPERATORS.iter().any(|kind| path.starts_with(kind));
    let is_meaning = MEANINGS.iter().any(|kind| path.starts_with(kind));
    if !is_operator && !is_meaning {
        return None;
    }
    let in_module = |module: &str| place.owner.starts_with(module);
    match krate.name.as_str() {
        IR => None,
        STEP if in_module("interpret") => None,
        STEP if in_module("rule_checks") && path.starts_with("kinds::expr::Expr::") => None,
        STEP => Some("the one step's meaning is in its interpret module and nowhere else in its crate"),
        CHECKING if in_module("obligation") => None,
        CHECKING if in_module("loader_checks") && !is_operator => None,
        CHECKING => Some("in the checking crate, only the obligation builder reads what an operator means"),
        SKIN if !place.in_pattern => None,
        SKIN => Some("a skin writes the IR's kinds and reads none of them"),
        _ if !krate.is_kernel() && !place.in_pattern => None,
        _ if !krate.is_kernel() => Some("the harness may write an app in these kinds, and has no copy of what they mean"),
        _ => Some("only temper-step and the obligation builder interpret the IR's kinds, computing a next record or an obligation from them"),
    }
}

/// Each program under `must-not-compile/` against the real crate: refused for privacy is a pass, and it
/// builds is a broken rule. Any other refusal means the program is out of date, so the check can't run.
fn what_compiled(ws: &Workspace, built: &Path) -> Result<Vec<String>> {
    let target = built.join("programs");
    let status = Command::new("cargo")
        .args(["build", "-q", "--locked", "-p", STEP, "-p", IR])
        .current_dir(&ws.root)
        .env("CARGO_TARGET_DIR", &target)
        .status()
        .map_err(|e| format!("cargo build: {e}"))?;
    if !status.success() {
        return Err(format!("{STEP} did not build"));
    }
    let debug = target.join("debug");
    let programs = ws.root.join("checks/one-step/must-not-compile");
    let mut paths: Vec<_> = std::fs::read_dir(&programs)
        .map_err(|e| format!("{}: {e}", programs.display()))?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .collect();
    paths.sort();
    if paths.is_empty() {
        return Err(format!("{} holds no program", programs.display()));
    }
    let mut broken = Vec::new();
    for path in paths {
        let out = Command::new("rustc")
            .args(["--edition", "2024", "--emit=metadata", "--crate-type=lib", "-o"])
            .arg(built.join("program.rmeta"))
            .arg("-L")
            .arg(format!("dependency={}", debug.join("deps").display()))
            .arg("--extern")
            .arg(format!("temper_step={}", debug.join("libtemper_step.rlib").display()))
            .arg("--extern")
            .arg(format!("temper_ir={}", debug.join("libtemper_ir.rlib").display()))
            .arg(&path)
            .output()
            .map_err(|e| format!("rustc: {e}"))?;
        let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
        if out.status.success() {
            broken.push(format!(
                "{name} compiled: a crate outside the semantics crate can reach what is private to it"
            ));
            continue;
        }
        let said = String::from_utf8_lossy(&out.stderr);
        let codes: Vec<&str> = said
            .lines()
            .filter_map(|line| line.strip_prefix("error[")?.split(']').next())
            .collect();
        if codes.is_empty() || !codes.iter().all(|code| PRIVACY.contains(code)) {
            return Err(format!("{name} is refused for something other than privacy:\n{said}"));
        }
    }
    Ok(broken)
}

/// Blocks of kernel code that are one tree once names and literals are set aside, which is what a copy
/// that was only renamed looks like. Each pair is said once, at the outermost block that is a copy.
fn copies(ws: &Workspace) -> Vec<String> {
    let mut seen: BTreeMap<String, Vec<(String, usize, usize)>> = BTreeMap::new();
    for krate in ws.crates.iter().filter(|krate| krate.is_kernel()) {
        for (file, scanned) in scans(&ws.root, &krate.dir) {
            let shapes: Vec<&str> = scanned
                .tokens
                .iter()
                .map(|token| if is_plain_name(token) && !is_keyword(token) { "_" } else { token.as_str() })
                .collect();
            for (open, token) in scanned.tokens.iter().enumerate() {
                if token != "{" {
                    continue;
                }
                let Some(close) = closer(&scanned.tokens, open) else { continue };
                if close - open >= SHORTEST_COPY {
                    let shape = shapes[open..=close].join(" ");
                    seen.entry(shape).or_default().push((file.clone(), open, close));
                }
            }
        }
    }
    let copied: Vec<&Vec<(String, usize, usize)>> = seen.values().filter(|places| places.len() > 1).collect();
    let inside_a_longer_copy = |file: &str, open: usize, close: usize| {
        copied.iter().flat_map(|places| places.iter()).any(|(other, from, to)| {
            other == file && *from < open && close < *to
        })
    };
    let mut broken = Vec::new();
    for places in &copied {
        let said: Vec<&(String, usize, usize)> = places
            .iter()
            .filter(|(file, open, close)| !inside_a_longer_copy(file, *open, *close))
            .collect();
        if said.len() > 1 {
            let shown: Vec<String> = said.iter().map(|(file, open, _)| format!("{file} at token {open}")).collect();
            broken.push(format!(
                "one syntax tree in {} places, so one concern has two implementations: {}",
                said.len(),
                shown.join(", ")
            ));
        }
    }
    broken
}

fn is_keyword(token: &str) -> bool {
    const KEYWORDS: [&str; 34] = [
        "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern", "false",
        "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return",
        "self", "Self", "static", "struct", "super", "trait", "true", "while",
    ];
    KEYWORDS.contains(&token)
}

fn metadata(ws: &Workspace) -> Result<Json> {
    let out = Command::new("cargo")
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .current_dir(&ws.root)
        .output()
        .map_err(|e| format!("cargo metadata: {e}"))?;
    Json::parse(&String::from_utf8_lossy(&out.stdout)).map_err(|e| format!("cargo metadata: {e}"))
}

fn who_calls_the_skin(ws: &Workspace) -> Result<Vec<String>> {
    let metadata = metadata(ws)?;
    let mut broken = Vec::new();
    for package in metadata.get("packages").arr() {
        let name = package.get("name").str().unwrap_or_default();
        let is_kernel = ws.crates.iter().any(|krate| krate.name == name && krate.is_kernel());
        let uses_the_skin = package
            .get("dependencies")
            .arr()
            .iter()
            .any(|dep| dep.get("name").str() == Some(SKIN));
        if is_kernel && uses_the_skin && name != CHECKING {
            broken.push(format!("{name} depends on {SKIN}: only the checking crate's one loader calls a skin"));
        }
    }
    Ok(broken)
}

// ---- no-waits ----

/// What can hold a wait, or wait, as it sits in `core`.
const WAITING_THINGS: [&str; 5] = ["::future::", "::task::", "::pin::", "::sync::atomic::", "::hint::spin_loop"];

fn no_waits(built: &Path) -> Result<Vec<String>> {
    let ws = workspace()?;
    let mut broken = Vec::new();
    let metadata = metadata(&ws)?;
    for package in metadata.get("packages").arr() {
        if package.get("name").str() != Some(STEP) {
            continue;
        }
        for dep in package.get("dependencies").arr() {
            let name = dep.get("name").str().unwrap_or_default();
            if name != IR {
                broken.push(format!("{STEP} depends on {name}: the step depends on nothing but the IR"));
            }
        }
    }
    let mut step_functions = 0;
    for krate in ws.crates.iter().filter(|krate| krate.is_core()) {
        let is_step = krate.name == STEP;
        let functions = read_dump(&ws, krate, built, &mut |place| {
            let mut found = Vec::new();
            if place.line.starts_with("kind: Coroutine(") {
                found.push("a coroutine: nothing in the core suspends");
            }
            if WAITING_THINGS.iter().any(|thing| names_in_core(place.line, thing)) {
                found.push("what suspends or spins on another thread: nothing in the core waits");
            }
            // The compiler's own `Debug` for a large type writes a trait object in its `fmt`.
            let in_fmt = place.owner.ends_with("::fmt") || place.owner.contains("::fmt::");
            if is_step && !in_fmt && place.line.starts_with("kind: TraitObject(") {
                found.push("a trait object: a handle to the outside can be carried in by one");
            }
            if is_step && place.line.starts_with("kind: FnPtr(") {
                found.push("a function pointer: a handle to the outside can be carried in by one");
            }
            for what in found {
                let finding = format!("{}: {}: {what}", place.span, krate.name);
                if !broken.contains(&finding) {
                    broken.push(finding);
                }
            }
        })?;
        if is_step {
            step_functions = functions;
        }
    }
    if step_functions == 0 {
        return Err(format!("the compiler's dump of {STEP} holds no function, so this read nothing"));
    }
    Ok(broken)
}

/// Does this line name something at this path in `core`?
fn names_in_core(line: &str, thing: &str) -> bool {
    line.split_once(" ~ core[")
        .and_then(|(_, after)| after.split_once("]"))
        .is_some_and(|(_, path)| path.contains(thing))
}
