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

const LARGEST_FUTURE_BUDGET: u64 = 24_720;
const TYPE_LINE: &str = "print-type-size type: `";
const FUTURE: &str = "{async ";
const DECLARED_LINE: &str = "budgets declares: ";
const DECLARING: [&str; 9] = [
    "mod", "fn", "struct", "enum", "union", "trait", "type", "const", "static",
];
const TOOLCHAIN_CRATES: [&str; 5] = ["std", "core", "alloc", "proc_macro", "test"];
const LINE_BUDGETS: [(&str, u64); 0] = [];
// Raised on 23 November 2026 (Approved: Sesh, Rita, hub chat) from 91,537, after the 45 lines of room left made every
// worker queue and rebase around one another. Main at 0980b9cc counts 91,501, and v2-wake's cuts take 474 off. The
// planned work is the switchover's (finding 286's caches and fewer bucket trips, Imported times about 216, lost-owner
// phases 1 and 2, the 281 authorizer and 48-scope about 43) and the Automaton's (K4 messages between apps, K6 file bytes,
// K12 and K13). The ceiling leaves room for that work and no more. Each diff is still read for size: room in the
// budget is not a reason to add lines.
// Raised again on 25 November 2026 (Approved: Rita, "Yes all 1-7", item 2, standing in for Sesh) from 95,000, for
// typed telemetry (about 383), issuer-keys, index-skew and the search leak fixes, alongside 59 lines of dead and
// duplicate code taken out (t-v2-budget-subtract). Each diff is still read for size.
// Raised again on 25 November 2026 (Approved: Rita, hub chat 12:30 ET, "ok fine, go", up to 96,800) from 95,500, for the
// JSON and calendar guest kit admission holds (guest_kits.rs, about 1,140 lines), which 13 of Axia's modules each
// carried word for word before (t-v2-app-ergonomics).
// Raised on 27 November 2026 from 96,800 (Approved: hub on Rita's behalf 27 Nov 09:54Z overnight authority, to 97,100;
// then Approved: hub for Rita, 27 Nov 11:53Z, to the exact count rounded up to the next 100) for S-READ-10's
// simulation, t-v2-sim-anywhere. Main at ef2dfdc173 counted 95,614 (node 53,787, admission 41,827); the branch added
// 1,684: temper-simulate (the World that runs an app's moves over the one step, authorizer and modules as a node does, the
// forecast front, seeded draws), counted among admission's crates, and the seam that carries a request through the node
// (route, snapshot ask, the program run), net of the 583 lines of temper-sim-app's old engine it replaced. 108 lines
// were then cut from what the branch adds (dead code, one-use helpers, one copy of the readers both programs share);
// with its typed request error the head counted 97,212 on a box, so the budget is 97,300.
const IMPLEMENTATION_LINES_BELOW: u64 = 97_300;
const NODE_CRATES: [&str; 14] = [
    "temper-serve",
    "temper-stores",
    "temper-api",
    "temper-host",
    "temper-egress",
    "temper-policy",
    "temper-io",
    "temper-wasm",
    "temper-module-engine",
    "temper-module-load",
    "temper-kernel",
    "temper-load",
    "temper-step",
    "temper-ir",
];
const ADMISSION_CRATES: [&str; 10] = [
    "temper-check",
    "temper-quint",
    "temper-quint-parser",
    "temper-solvers",
    "temper-admission",
    "temper-lean",
    "temper-bundle",
    "temper-source",
    "temper-sim-app",
    "temper-simulate",
];
const ADMISSION_FOLDERS: [&str; 1] = ["tools/module-compile"];
const REPORTED_CRATES: [&str; 3] = ["temper-sim", "temper-scenarios", "temper-v2"];
const REPORTED_FOLDERS: [&str; 3] = ["models", "checks", "scenarios"];
const OUTSIDE_PACKAGES_BELOW: usize = 664;
const APPROVED_OUTSIDE_PACKAGES: &str = include_str!("outside-packages.txt");
const PINNED_RUNTIME: &str = "vendor/temperd";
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

fn largest_future() -> Result<bool> {
    let crates = crates_in_the_build()?;
    if crates.own.is_empty() {
        return Err("cargo metadata lists no crate in the workspace".to_string());
    }
    let selected: Vec<&str> = crates.own.keys().flat_map(|name| ["-p", name.as_str()]).collect();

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

fn rustc_reporting_sizes(rustc: &str, args: &[String]) -> ExitCode {
    let mut command = Command::new(rustc);
    command.args(args);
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

fn name_and_bytes(described: &str) -> Option<(&str, u64)> {
    let (name, size) = described.rsplit_once("`: ")?;
    let (bytes, _) = size.split_once(" bytes")?;
    Some((name, bytes.parse().ok()?))
}

fn is_kernel_code(name: &str, outside: &BTreeSet<String>) -> bool {
    let written_at = match name.strip_prefix("{async fn body of ") {
        Some(path) => path,
        None => name.split_once('@').map_or(name, |(_, path)| path),
    };
    let is_ours = |path: &str| !outside.contains(crate_of(path));
    match written_at.strip_prefix('<') {
        Some(head) => is_ours(head) || trait_of_impl(head).is_some_and(is_ours),
        None => is_ours(written_at),
    }
}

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

fn lines_and_packages() -> Result<bool> {
    let root = env::current_dir().map_err(|e| e.to_string())?;
    let crates = crates_in_the_build()?;
    let runtime_dir = root.join(PINNED_RUNTIME);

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

    let total = kernel;
    for (name, count) in &lines {
        println!("lines: {name}: {count}");
    }
    let code_of = |dirs: Vec<PathBuf>| -> Result<(u64, u64)> {
        let counts = dirs.iter().map(|dir| code_under(dir, &root)).collect::<Result<Vec<_>>>()?;
        Ok(counts.iter().fold((0, 0), |(code, other), (more, others)| (code + more, other + others)))
    };
    let dirs_of = |names: &[&str]| names.iter().filter_map(|name| crates.own.get(*name).cloned()).collect::<Vec<_>>();
    let (node, node_other) = code_of(dirs_of(&NODE_CRATES))?;
    let folders = ADMISSION_FOLDERS.iter().map(|folder| root.join(folder));
    let (admission, admission_other) = code_of(dirs_of(&ADMISSION_CRATES).into_iter().chain(folders).collect())?;
    let implementation = node + admission;
    println!(
        "lines: implementation {implementation}, budget below {IMPLEMENTATION_LINES_BELOW}: what a node runs {node} \
         and admission {admission}"
    );
    println!(
        "lines: the counted crates' other files {}, not counted",
        node_other + admission_other
    );
    let mut reported = vec![format!("v2's crates, every newline {total}")];
    for name in REPORTED_CRATES {
        reported.push(format!("{name} {}", code_of(dirs_of(&[name]))?.0));
    }
    for folder in REPORTED_FOLDERS {
        let (code, other) = code_under(&root.join(folder), &root)?;
        reported.push(format!("{folder}/ {}", code + other));
    }
    println!("lines: reported, not counted: {}", reported.join(", "));
    println!("lines: pinned runtime {runtime}, in {PINNED_RUNTIME}, no part of the total");
    println!(
        "outside packages: {}, budget below {OUTSIDE_PACKAGES_BELOW}",
        outside.len()
    );

    let mut within = true;
    let groups = [&NODE_CRATES[..], &ADMISSION_CRATES, &REPORTED_CRATES];
    let grouped = |name: &&str| groups.iter().any(|group| group.contains(name));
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
    if implementation >= IMPLEMENTATION_LINES_BELOW {
        println!("lines: the implementation's {implementation} is not below {IMPLEMENTATION_LINES_BELOW}");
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

fn crates_listed(root: &Path) -> Result<Vec<String>> {
    let path = root.join(CRATE_LIST);
    let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let name = |line: &str| match line.split_whitespace().collect::<Vec<_>>()[..] {
        ["crate", name, ..] => Some(name.to_string()),
        _ => None,
    };
    Ok(text.lines().filter_map(name).collect())
}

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

fn code_under(dir: &Path, root: &Path) -> Result<(u64, u64)> {
    let (mut code, mut other) = (0, 0);
    for file in source::all_files(dir, root) {
        let inside = file.strip_prefix(dir).unwrap_or(&file);
        let rust = inside.extension().is_some_and(|ext| ext == "rs");
        if rust && !counts_as_lines(inside) {
            continue;
        }
        let bytes = fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        let text = String::from_utf8_lossy(&bytes);
        if rust {
            let lines = lines_with_tokens(&text)
                .ok_or_else(|| format!("{}: a literal or comment never closes", file.display()))?;
            code += lines as u64;
        } else {
            other += text.lines().filter(|line| !line.trim().is_empty()).count() as u64;
        }
    }
    Ok((code, other))
}

fn lines_with_tokens(src: &str) -> Option<usize> {
    let text = src.strip_prefix('\u{feff}').unwrap_or(src);
    let scanned = source::scan(text);
    if scanned.unterminated {
        return None;
    }
    let mut line_of = Vec::new();
    let mut line = 0;
    for c in text.chars() {
        line_of.push(line);
        line += usize::from(c == '\n');
    }
    let mut held = vec![false; line + 1];
    for &(from, to) in &scanned.spans {
        let (first, last) = (line_of.get(from)?, line_of.get(to.checked_sub(1)?)?);
        held.get_mut(*first..=*last)?.iter_mut().for_each(|held| *held = true);
    }
    Some(held.iter().filter(|held| **held).count())
}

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

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct LockedPackage {
    name: String,
    version: String,
    source: String,
}

impl LockedPackage {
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
