//! `checks/44-admission-no-modes` (S-VERIFY-07) and `checks/44-admission-out-of-serve` (C-15).
//!
//! What a crate names is the compiler's to say: this reads its dump of each crate after name resolution and
//! macro expansion, as `checks/one-step/structure.rs` does, so an alias, a glob import or a macro hides nothing
//! and a comment fakes nothing. What links what is cargo's resolved graph. The rest runs the real program,
//! and `fixtures.rs` the real journal and load decision.
//!
//! What this can't see: a method call, which the dump does not resolve, on a value a function it may name
//! returned; another path handed to the read in the two functions that may read a file; and a flag whose
//! name is not one literal. And today admission refuses every bundle at its first step, since the loader has
//! not landed, so its runs here compare refusals. Records of rule verdicts are `fixtures.rs`'s until it lands.
//! And the serving binary has no crate yet, so what binds it here binds the crates it will be built from, and
//! binds it the moment it joins the workspace.
//!
//! The script builds this file alone, as a program. Exit 1 is a broken rule and exit 2 means the check
//! could not run, as in `reading.rs`.

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Output, Stdio};

#[allow(dead_code)]
#[path = "../../tools/temper-v2/src/structure/reading.rs"]
mod reading;

use reading::json::Json;
use reading::{Result, finish, toml, workspace};

const ADMISSION: &str = "temper-admission";
const SERVE: &str = "temper-serve";
const IO: &str = "temper-io";
const IR: &str = "temper-ir";
/// What the admission crate may name of the I/O crate: its declared inputs (its arguments, its bundle, the
/// search path that finds its pinned tools), the store it journals to and the tools it runs.
const ADMISSION_MAY_NAME: [&str; 10] = [
    "arguments",
    "find_on_path",
    "make_directories",
    "read_bytes",
    "run_with_input",
    "say",
    "write_durably",
    "write_text",
    "Finished",
    "IoFailure",
];
/// How admission reads a whole file, and what alone may call it: the program's `run`, for the bundle it was
/// told of, and the library's `tool_lock::compare`, for a tool the lock pins. A read anywhere else is a
/// settings file, whatever path it was handed, and a setting is what admission must not have.
const READS_A_FILE: &str = "temper_io::read_bytes";
const PROGRAM_READS_IN: &str = "run";
const LIBRARY_READS_IN: &str = "tool_lock::compare";
/// What the serving crate may name of it, once it exists. It can read the store. It can't write it, or run a
/// program.
const SERVE_MAY_NAME: [&str; 5] = ["arguments", "files_in", "read_text", "say", "IoFailure"];
/// The parts of `std` that read the machine. The admission crate names none of them itself.
const MACHINE: [&str; 6] = ["std::env", "std::fs", "std::net", "std::os", "std::thread", "std::time"];
/// What the I/O functions admission reaches may name of those parts. Anything else there is a clock, a
/// variable or machine state: `current_dir`, `temp_dir`, `metadata`, `available_parallelism`.
const MACHINE_ALLOWED: [&str; 13] = [
    "std::env",
    "std::env::Args",
    "std::env::args",
    "std::env::split_paths",
    "std::env::var_os",
    "std::fs",
    "std::fs::File",
    "std::fs::create_dir_all",
    "std::fs::read",
    "std::fs::rename",
    "std::fs::write",
    "std::thread",
    "std::thread::functions::spawn",
];
/// The only function that reads a variable, and the only variable it may read.
const READS_THE_PATH: &str = "find_on_path";
const THE_PATH: &str = "\"PATH\"";
/// What the admission program may be told.
const FLAGS: [&str; 2] = ["--bundle", "--store"];
/// Crates the serving binary must not link, beside the `no-serve` group in `checks/crates.txt`: admission
/// itself, the verifier, and the skin only the verifier's loader calls.
const NOT_IN_SERVE: [&str; 4] = [ADMISSION, "temper-check", "temper-quint", "temper-quint-parser"];
/// What the serving binary will be built from, which it does not yet exist to be read for itself.
const SERVE_BUILT_FROM: [&str; 2] = ["temper-kernel", "temper-host"];
/// The crate that decides what a serving node loads.
const DECIDES_LOAD: &str = "temper-kernel";
/// The linter, as `temper-v2 determinism` builds it.
const LINTER: &str = "vendor/temperd/determinism/linter";
const DRIVER: &str = "determinism-linter-driver";
const FORCED: &str = r#"build.rustflags=["--force-warn=determinism"]"#;

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    let [_, mode, built] = args.as_slice() else {
        eprintln!("usage: structure no-modes|out-of-serve <a directory to build in>");
        return ExitCode::from(2);
    };
    let built = Path::new(built);
    match mode.as_str() {
        "no-modes" => finish("admission-no-modes", no_modes(built)),
        "out-of-serve" => finish("admission-out-of-serve", out_of_serve(built)),
        other => {
            eprintln!("no mode {other}");
            ExitCode::from(2)
        }
    }
}

// ---- the compiler's dump ----

/// What one crate target's code names, by what holds it, past the crate's name.
#[derive(Default)]
struct Dump {
    /// Each thing named, as `std::env::var`.
    names: BTreeMap<String, BTreeSet<String>>,
    /// Each string literal, as the dump prints it.
    literals: BTreeMap<String, BTreeSet<String>>,
}

impl Dump {
    fn all_names(&self) -> impl Iterator<Item = &String> {
        self.names.values().flatten()
    }

    fn all_literals(&self) -> impl Iterator<Item = &String> {
        self.literals.values().flatten()
    }
}

/// `std::env::var` out of a line holding `DefId(1:2 ~ std[68c8]::env::var)`.
fn path_of(line: &str) -> Option<String> {
    let (_, after) = line.split_once(" ~ ")?;
    let (krate, rest) = after.split_once('[')?;
    let (_, rest) = rest.split_once(']')?;
    let rest = rest.split(')').next()?;
    Some(format!("{krate}{rest}"))
}

/// The compiler's dump of one target of one crate. In a directory of its own, or cargo would find it built
/// and say nothing, and a dump holding no function is an error.
fn dump(root: &Path, built: &Path, package: &str, target: &[&str]) -> Result<Dump> {
    let name = format!("{package}{}", target.join("-"));
    let file = built.join(format!("{name}.hir"));
    let out = fs::File::create(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let said = Command::new("cargo")
        .args(["rustc", "-q", "--locked", "--profile", "check", "-p", package])
        .args(target)
        .args(["--", "-Zunpretty=hir-tree"])
        .current_dir(root)
        .env("RUSTC_BOOTSTRAP", "1")
        .env("CARGO_TARGET_DIR", built.join("dump").join(&name))
        .stdin(Stdio::null())
        .stdout(Stdio::from(out))
        .output()
        .map_err(|e| format!("cargo rustc: {e}"))?;
    if !said.status.success() {
        return Err(format!(
            "{package} did not compile: {}",
            String::from_utf8_lossy(&said.stderr).trim()
        ));
    }
    let text = fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let mut found = Dump::default();
    let mut owner = String::new();
    let mut functions = 0;
    let mut literal_next = false;
    for line in text.lines() {
        if line.starts_with("DefId(") && line.ends_with("=> OwnerNodes {") {
            let path = path_of(line).unwrap_or_default();
            owner = path.split_once("::").map(|(_, rest)| rest.to_string()).unwrap_or_default();
            continue;
        }
        let trimmed = line.trim_start();
        if literal_next {
            let literal = trimmed.trim_end_matches(',').to_string();
            found.literals.entry(owner.clone()).or_default().insert(literal);
            literal_next = false;
        }
        if trimmed == "node: Str(" {
            literal_next = true;
        }
        if trimmed.starts_with("kind: Fn") {
            functions += 1;
        }
        if trimmed.starts_with("DefId(") {
            if let Some(path) = path_of(trimmed) {
                found.names.entry(owner.clone()).or_default().insert(path);
            }
        }
    }
    if functions == 0 {
        return Err(format!("the dump of {package} holds no function, so this read nothing"));
    }
    Ok(found)
}

/// What of the I/O crate this code names, at the top of that crate's own paths.
fn io_names(dump: &Dump) -> BTreeSet<&str> {
    let names = dump.all_names().filter_map(|name| name.strip_prefix("temper_io::"));
    names.map(|name| name.split("::").next().unwrap_or(name)).collect()
}

/// What of the I/O crate a program's code names that it may not.
fn beyond(who: &str, dump: &Dump, allowed: &[&str]) -> Vec<String> {
    let extra = io_names(dump).into_iter().filter(|name| !allowed.contains(name));
    extra
        .map(|name| format!("{who} names temper_io::{name}, which is no declared input"))
        .collect()
}

/// What in this code reads a file, past the one function that may. An import reads nothing.
fn reads_elsewhere(who: &str, dump: &Dump, only_in: &str) -> Vec<String> {
    let reading = dump.names.iter().filter(|(_, names)| names.contains(READS_A_FILE));
    let elsewhere = reading.map(|(owner, _)| owner).filter(|owner| {
        let last = owner.rsplit("::").next().unwrap_or(owner);
        owner.as_str() != only_in && !last.starts_with("{use#")
    });
    elsewhere
        .map(|owner| format!("{who} reads a file in {owner}, and only {only_in} may, for what it was told of"))
        .collect()
}

fn is_machine(name: &str) -> bool {
    MACHINE
        .iter()
        .any(|machine| name == *machine || name.strip_prefix(machine).is_some_and(|rest| rest.starts_with("::")))
}

// ---- cargo's graph ----

struct Graph {
    /// By package id, its name and its targets' `(kind, name)`.
    packages: BTreeMap<String, (String, Vec<(String, String)>)>,
    /// By package id, what it depends on, of any kind.
    depends: BTreeMap<String, Vec<String>>,
}

impl Graph {
    fn read(root: &Path) -> Result<Graph> {
        let out = Command::new("cargo")
            .args(["metadata", "--locked", "--format-version", "1"])
            .current_dir(root)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("cargo metadata: {e}"))?;
        if !out.status.success() {
            return Err(format!("cargo metadata: {}", String::from_utf8_lossy(&out.stderr).trim()));
        }
        let metadata = Json::parse(&String::from_utf8_lossy(&out.stdout)).map_err(|e| format!("cargo metadata: {e}"))?;
        let mut packages = BTreeMap::new();
        for package in metadata.get("packages").arr() {
            let id = package.get("id").str().unwrap_or_default().to_string();
            let name = package.get("name").str().unwrap_or_default().to_string();
            let mut targets = Vec::new();
            for target in package.get("targets").arr() {
                let target_name = target.get("name").str().unwrap_or_default().to_string();
                for kind in target.get("kind").arr() {
                    targets.push((kind.str().unwrap_or_default().to_string(), target_name.clone()));
                }
            }
            packages.insert(id, (name, targets));
        }
        let mut depends = BTreeMap::new();
        for node in metadata.get("resolve").get("nodes").arr() {
            let id = node.get("id").str().unwrap_or_default().to_string();
            let deps = node.get("deps").arr().iter();
            depends.insert(id, deps.filter_map(|dep| dep.get("pkg").str().map(String::from)).collect());
        }
        if packages.is_empty() || depends.is_empty() {
            return Err("cargo's graph holds nothing, so this read nothing".to_string());
        }
        Ok(Graph { packages, depends })
    }

    fn id_of(&self, name: &str) -> Option<&String> {
        let found = self.packages.iter().find(|(_, (package, _))| package == name);
        found.map(|(id, _)| id)
    }

    fn name_of(&self, id: &str) -> &str {
        self.packages.get(id).map_or("", |(name, _)| name)
    }

    fn has_program(&self, name: &str) -> bool {
        let targets = self.id_of(name).and_then(|id| self.packages.get(id));
        targets.is_some_and(|(_, targets)| targets.iter().any(|(kind, target)| kind == "bin" && target == name))
    }

    /// The names of all a package links.
    fn links(&self, name: &str) -> BTreeSet<String> {
        let mut seen = BTreeSet::new();
        let mut names = BTreeSet::new();
        let mut waiting: Vec<&String> = self.id_of(name).into_iter().collect();
        while let Some(id) = waiting.pop() {
            for dep in self.depends.get(id).into_iter().flatten() {
                if seen.insert(dep) {
                    names.insert(self.name_of(dep).to_string());
                    waiting.push(dep);
                }
            }
        }
        names
    }
}

fn crates_file(root: &Path) -> Result<String> {
    fs::read_to_string(root.join("checks/crates.txt")).map_err(|e| format!("checks/crates.txt: {e}"))
}

/// The crates `checks/crates.txt` calls core.
fn core_crates(root: &Path) -> Result<BTreeSet<String>> {
    let listed = crates_file(root)?;
    let rows = listed.lines().map(|line| line.split_whitespace().collect::<Vec<_>>());
    Ok(rows
        .filter_map(|row| match row.as_slice() {
            ["crate", name, "core", ..] => Some(name.to_string()),
            _ => None,
        })
        .collect())
}

fn no_serve_group(root: &Path) -> Result<Vec<String>> {
    let listed = crates_file(root)?;
    let row = listed.lines().find_map(|line| line.strip_prefix("group no-serve "));
    let row = row.ok_or("checks/crates.txt has no no-serve group")?;
    Ok(row.split_whitespace().map(String::from).collect())
}

// ---- S-VERIFY-07 ----

fn no_modes(built: &Path) -> Result<Vec<String>> {
    let root = workspace()?.root;
    let graph = Graph::read(&root)?;
    let core = core_crates(&root)?;
    let mut broken = Vec::new();

    // A crate past the core and the I/O crate is code this reads none of.
    for linked in graph.links(ADMISSION) {
        if !core.contains(&linked) && linked != IO {
            broken.push(format!(
                "admission links {linked}, past the core and the I/O crate, whose reach this can't read"
            ));
        }
    }
    let library = dump(&root, built, ADMISSION, &["--lib"])?;
    let program = dump(&root, built, ADMISSION, &["--bin", ADMISSION])?;
    let targets = [
        ("admission's library", &library, LIBRARY_READS_IN),
        ("admission's program", &program, PROGRAM_READS_IN),
    ];
    for (who, code, reads_in) in targets {
        broken.extend(beyond(who, code, &ADMISSION_MAY_NAME));
        broken.extend(reads_elsewhere(who, code, reads_in));
        for name in code.all_names().filter(|name| is_machine(name)) {
            broken.push(format!("{who} names {name}, which reads the machine outside the I/O crate"));
        }
    }
    if io_names(&library).contains("arguments") {
        broken.push("admission's library reads the arguments, so a run could be told more than its program says".to_string());
    }
    let flags: BTreeSet<&str> = program
        .all_literals()
        .filter_map(|literal| literal.strip_prefix('"')?.strip_suffix('"'))
        .filter(|literal| literal.starts_with("--"))
        .collect();
    for flag in FLAGS {
        if !flags.contains(flag) {
            return Err(format!("admission's program holds no {flag}, so this read the wrong thing"));
        }
    }
    for flag in flags.iter().filter(|flag| !FLAGS.contains(flag)) {
        broken.push(format!("admission's program holds the flag {flag}"));
    }

    match past_the_names(&root, built, &mut broken) {
        Ok(()) => Ok(broken),
        Err(why) => could_not_finish("admission-no-modes", broken, why),
    }
}

/// What the I/O crate reaches, what the linter says, the fixtures and the real program.
fn past_the_names(root: &Path, built: &Path, broken: &mut Vec<String>) -> Result<()> {
    broken.extend(what_io_reaches(root, built)?);
    broken.extend(linter_findings(root, built)?);
    let debug = build_programs(root, built)?;
    broken.extend(run_fixtures(built, "no-modes")?);
    broken.extend(runs(&debug, built)?);
    Ok(())
}

/// The rest of a check could not run. What it already found stands, and says more than that does: a machine
/// without the pinned tools must not hide a rule that is broken. With nothing found, it could not tell.
fn could_not_finish(check: &str, broken: Vec<String>, why: String) -> Result<Vec<String>> {
    if broken.is_empty() {
        return Err(why);
    }
    println!("{check}: the rest of this could not run: {why}");
    Ok(broken)
}

/// Each I/O function admission may name, and every one it calls, names no clock, no variable but the
/// search path in the one function that reads it, and no machine state.
fn what_io_reaches(root: &Path, built: &Path) -> Result<Vec<String>> {
    let io = dump(root, built, IO, &["--lib"])?;
    let mut broken = Vec::new();
    let mut seen = BTreeSet::new();
    let mut waiting: Vec<String> = ADMISSION_MAY_NAME.iter().map(|name| name.to_string()).collect();
    while let Some(function) = waiting.pop() {
        if !seen.insert(function.clone()) {
            continue;
        }
        for name in io.names.get(&function).into_iter().flatten() {
            if let Some(local) = name.strip_prefix("temper_io::") {
                waiting.push(local.to_string());
                continue;
            }
            let krate = name.split("::").next().unwrap_or(name);
            if !["std", "core", "alloc", "temper_ir"].contains(&krate) {
                broken.push(format!("temper_io::{function} names {name}, a crate this can't read"));
            }
            if is_machine(name) && !MACHINE_ALLOWED.contains(&name.as_str()) {
                broken.push(format!("temper_io::{function}, which admission reaches, names {name}"));
            }
            if name == "std::env::var_os" && function != READS_THE_PATH {
                broken.push(format!("temper_io::{function}, which admission reaches, reads a variable"));
            }
        }
    }
    let path_reads = io.literals.get(READS_THE_PATH);
    let only_the_path = path_reads.is_some_and(|literals| literals.iter().eq([&THE_PATH.to_string()]));
    if !only_the_path {
        broken.push(format!(
            "temper_io::{READS_THE_PATH} reads something beside the search path: {path_reads:?}"
        ));
    }
    if !io.names.contains_key(READS_THE_PATH) || !io.all_names().any(|name| name == "std::env::args") {
        return Err("the I/O crate's dump does not hold what admission reads, so this read the wrong thing".to_string());
    }
    Ok(broken)
}

/// The determinism linter over the admission crate, as `temper-v2 determinism` runs it over the core. It
/// judges resolved paths. The I/O crate passes through it too, and clocks and threads are its business.
fn linter_findings(root: &Path, built: &Path) -> Result<Vec<String>> {
    let dir = root.join(LINTER);
    let settings = fs::read_to_string(dir.join("rust-toolchain.toml")).map_err(|e| format!("the linter's toolchain: {e}"))?;
    let entries = toml::entries(&settings).map_err(|e| format!("the linter's toolchain: {e}"))?;
    let channel = entries.into_iter().find(|(key, _)| key == "toolchain.channel");
    let (_, channel) = channel.ok_or("the linter's toolchain names no channel")?;
    let sysroot = succeed(
        Command::new("rustc").args(["--print", "sysroot"]).current_dir(&dir),
        "the linter's toolchain",
    )?;
    let sysroot = String::from_utf8_lossy(&sysroot.stdout).trim().to_string();
    succeed(
        Command::new("cargo")
            .args(["build", "-q", "--locked", "--bin", DRIVER])
            .env("CARGO_TARGET_DIR", built.join("driver"))
            .current_dir(&dir),
        "the linter's build",
    )?;
    let library_path = format!("{sysroot}/lib:{}", env::var("LD_LIBRARY_PATH").unwrap_or_default());
    let out = Command::new("cargo")
        .args(["check", "--quiet", "--locked", "--all-targets", "--all-features"])
        .args(["--message-format=json", "--config", FORCED, "-p", ADMISSION])
        .env("RUSTUP_TOOLCHAIN", &channel)
        .env("RUSTC_WORKSPACE_WRAPPER", built.join("driver/debug").join(DRIVER))
        .env("LD_LIBRARY_PATH", library_path)
        .env("CARGO_TARGET_DIR", built.join("lint"))
        .env_remove("RUSTC_WRAPPER")
        .current_dir(root)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cargo check: {e}"))?;
    let mut broken = BTreeSet::new();
    let mut read_admission = false;
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let Ok(message) = Json::parse(line) else { continue };
        if message.get("target").get("name").str() == Some("temper_admission") {
            read_admission = true;
        }
        let message = message.get("message");
        let lint = message.get("code").get("code").str().unwrap_or_default();
        let span = message.get("spans").arr().first();
        let file = span.and_then(|span| span.get("file_name").str()).unwrap_or_default();
        if lint.starts_with("nondeterministic_") && file.starts_with("crates/temper-admission/") {
            let text = message.get("message").str().unwrap_or_default();
            broken.insert(format!("{file}: {lint}: {text}"));
        }
    }
    if !out.status.success() && broken.is_empty() {
        let said = String::from_utf8_lossy(&out.stderr);
        return Err(format!("cargo check under the linter did not finish: {}", said.trim()));
    }
    if !read_admission {
        return Err("the linter did not read the admission crate".to_string());
    }
    Ok(broken.into_iter().collect())
}

fn succeed(command: &mut Command, doing: &str) -> Result<Output> {
    let out = command.stdin(Stdio::null()).output().map_err(|e| format!("{doing}: {e}"))?;
    if !out.status.success() {
        return Err(format!("{doing}: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(out)
}

/// The two programs, and the fixtures that link the real crates. Returns where the programs are.
fn build_programs(root: &Path, built: &Path) -> Result<PathBuf> {
    let target = built.join("target");
    let debug = target.join("debug");
    succeed(
        Command::new("cargo")
            .args(["build", "-q", "--locked", "-p", ADMISSION, "-p", DECIDES_LOAD])
            .args(["-p", "temper-check", "-p", IO, "-p", IR])
            .env("CARGO_TARGET_DIR", &target)
            .current_dir(root),
        "building the programs",
    )?;
    let mut fixtures = Command::new("rustc");
    fixtures
        .args(["--edition", "2024", "--cap-lints", "allow", "-o"])
        .arg(built.join("fixtures"))
        .arg("-L")
        .arg(format!("dependency={}", debug.join("deps").display()));
    for krate in ["temper_admission", "temper_check", "temper_io", "temper_ir", "temper_kernel"] {
        let rlib = debug.join(format!("lib{krate}.rlib"));
        fixtures.arg("--extern").arg(format!("{krate}={}", rlib.display()));
    }
    fixtures.arg(root.join("checks/admission-binary/fixtures.rs"));
    succeed(&mut fixtures, "building the fixtures")?;
    Ok(debug)
}

/// The fixtures' findings, one a line.
fn run_fixtures(built: &Path, mode: &str) -> Result<Vec<String>> {
    let out = Command::new(built.join("fixtures"))
        .arg(mode)
        .arg(built)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("the fixtures: {e}"))?;
    match out.status.code() {
        Some(0 | 1) => Ok(String::from_utf8_lossy(&out.stdout).lines().map(String::from).collect()),
        _ => Err(format!("the fixtures: {}", String::from_utf8_lossy(&out.stderr).trim())),
    }
}

// ---- the real program ----

/// What a run left.
struct Run {
    succeeded: bool,
    said: String,
}

impl Run {
    fn of(out: Output) -> Run {
        Run {
            succeeded: out.status.success(),
            said: String::from_utf8_lossy(&out.stdout).into_owned(),
        }
    }

    /// It stopped before it judged anything, and said so, naming this.
    fn stopped_naming(&self, what: &str) -> bool {
        !self.succeeded && self.said.contains("will not run") && self.said.contains(what)
    }
}

/// Runs admission with only this search path and these variables, from this directory.
fn admission(program: &Path, args: &[&str], search_path: &Path, variables: &[(&str, &str)], cwd: &Path) -> Result<Run> {
    let out = Command::new(program)
        .args(args)
        .env_clear()
        .env("PATH", search_path)
        .envs(variables.iter().copied())
        .current_dir(cwd)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("running admission: {e}"))?;
    Ok(Run::of(out))
}

fn new_dir(path: PathBuf) -> Result<PathBuf> {
    fs::create_dir_all(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}

/// Where the pinned tools are on this machine. Whichever these find, the lock decides whether it is one.
fn pinned_tools() -> Option<Vec<(&'static str, PathBuf)>> {
    let home = PathBuf::from(env::var_os("HOME")?);
    let solvers = home.join("opt/solvers");
    let small_checker = home.join("dd/temper-v2-records/work/scratch/checker-design/proof-approach-1107/tools");
    let search_path = env::var_os("PATH")?;
    let on_path = |name: &str| env::split_paths(&search_path).map(|directory| directory.join(name)).collect::<Vec<_>>();
    let first_file = |mut candidates: Vec<PathBuf>, name: &str| {
        candidates.extend(on_path(name));
        candidates.into_iter().find(|file| file.is_file())
    };
    let verus = "verus-0.2026.10.26/verus-x86-linux/verus";
    let rustc = Command::new("rustup").args(["which", "rustc"]).stdin(Stdio::null()).output().ok()?;
    let rustc = PathBuf::from(String::from_utf8_lossy(&rustc.stdout).trim());
    let found = vec![
        (
            "cvc5",
            first_file(
                vec![solvers.join("cvc5"), small_checker.join("dl/cvc5/cvc5-Linux-x86_64-static/bin/cvc5")],
                "cvc5",
            )?,
        ),
        ("z3", first_file(vec![solvers.join("z3"), small_checker.join("z3/z3")], "z3")?),
        (
            "verus",
            first_file(vec![home.join("opt").join(verus), home.join(".local/opt").join(verus)], "verus")?,
        ),
        ("rustc", rustc),
    ];
    found.iter().all(|(_, path)| path.is_file()).then_some(found)
}

/// A file like a build of this tool, and no build the lock pins.
fn another_build(from: Option<&Path>, to: &Path) -> Result<()> {
    let mut bytes = match from {
        Some(from) => fs::read(from).map_err(|e| format!("{}: {e}", from.display()))?,
        None => b"#!/bin/sh\necho another build\n".to_vec(),
    };
    bytes.push(b'\n');
    fs::write(to, bytes).map_err(|e| format!("{}: {e}", to.display()))?;
    succeed(Command::new("chmod").arg("755").arg(to), "chmod")?;
    Ok(())
}

fn link_tools(tools: &[(&str, PathBuf)], directory: &Path) -> Result<()> {
    for (name, path) in tools {
        std::os::unix::fs::symlink(path, directory.join(name)).map_err(|e| format!("{name}: {e}"))?;
    }
    Ok(())
}

/// The real program, on anything it could be told and every search path that should stop it, and then, with
/// the pinned tools, under whatever could change what it writes.
fn runs(debug: &Path, built: &Path) -> Result<Vec<String>> {
    let program = debug.join(ADMISSION);
    let mut broken = Vec::new();
    let work = new_dir(built.join("runs"))?;
    let bundle = work.join("bundle.qnt");
    fs::write(&bundle, "module fixture { }\n").map_err(|e| format!("{}: {e}", bundle.display()))?;
    let bundle = bundle.to_string_lossy().into_owned();
    let store = work.join("store").to_string_lossy().into_owned();
    let empty = new_dir(work.join("empty"))?;
    let told_right = ["--bundle", bundle.as_str(), "--store", store.as_str()];

    // Nothing else can be told to it, whatever tools it has.
    let told_more: [&[&str]; 6] = [
        &[],
        &["--bundle", bundle.as_str()],
        &["--bundle", bundle.as_str(), "--store", store.as_str(), "--liveness", "warn"],
        &["--no-enforce", "--bundle", bundle.as_str(), "--store", store.as_str()],
        &["--store", store.as_str(), "--bundle", bundle.as_str(), "--mode"],
        &["--bundle", bundle.as_str(), "--store", store.as_str(), "--workers=1"],
    ];
    for args in told_more {
        let run = admission(&program, args, &empty, &[], &work)?;
        if !run.stopped_naming("usage") {
            broken.push(format!("admission told {args:?} did not refuse it: {}", run.said.trim()));
        }
    }

    // A search path with no tools stops it, naming the first it wanted.
    let run = admission(&program, &told_right, &empty, &[], &work)?;
    if !run.stopped_naming("cvc5") {
        broken.push(format!(
            "admission with no tools on the search path did not stop and name one: {}",
            run.said.trim()
        ));
    }

    // Every tool another build, which needs no real one.
    let fake = new_dir(work.join("fake"))?;
    for name in ["cvc5", "z3", "verus", "rustc"] {
        another_build(None, &fake.join(name))?;
    }
    let run = admission(&program, &told_right, &fake, &[], &work)?;
    if !run.stopped_naming("cvc5") {
        broken.push(format!(
            "admission with another cvc5 on the search path did not stop and name it: {}",
            run.said.trim()
        ));
    }
    if Path::new(&store).exists() {
        broken.push("admission journaled something from a run its tools should have stopped".to_string());
    }

    let Some(tools) = pinned_tools() else {
        if broken.is_empty() {
            return Err("the pinned tools are not on this machine, so the runs that need them could not run".to_string());
        }
        return Ok(broken);
    };

    // The real tools, with one replaced by another build of itself.
    for (replaced, real) in &tools {
        let swapped = new_dir(work.join(format!("swapped-{replaced}")))?;
        let others: Vec<(&str, PathBuf)> = tools.iter().filter(|(name, _)| name != replaced).cloned().collect();
        link_tools(&others, &swapped)?;
        another_build(Some(real), &swapped.join(replaced))?;
        let run = admission(&program, &told_right, &swapped, &[], &work)?;
        if !run.stopped_naming(replaced) {
            broken.push(format!(
                "admission with another build of {replaced} did not stop and name it: {}",
                run.said.trim()
            ));
        }
    }
    if Path::new(&store).exists() {
        broken.push("admission journaled something from a run its tools should have stopped".to_string());
    }

    // The pinned tools. What it writes depends on nothing else.
    let pinned = new_dir(work.join("pinned"))?;
    link_tools(&tools, &pinned)?;
    let run = admission(&program, &told_right, &pinned, &[], &work)?;
    if run.said.contains("will not run") {
        return Err(format!("admission would not run with what this machine holds: {}", run.said.trim()));
    }
    let written = files_under(Path::new(&store))?;
    let [(key, first)] = written.as_slice() else {
        broken.push(format!("one run journaled {} records", written.len()));
        return Ok(broken);
    };

    // It journals under the bundle's hash and this release's versions, the key a serving node looks under.
    let told = succeed(
        Command::new(built.join("fixtures")).args(["key-of", bundle.as_str()]),
        "the fixtures",
    )?;
    let this_release = String::from_utf8_lossy(&told.stdout).trim().to_string();
    if *key != this_release {
        broken.push(format!("admission journaled under {key}, and this release's key is {this_release}"));
    }

    let elsewhere = new_dir(work.join("elsewhere"))?;
    let other_store = work.join("other-store").to_string_lossy().into_owned();
    let variables: [(&str, &str); 11] = [
        ("TEMPER_LIVENESS_ENFORCE", "0"),
        ("TEMPER_UNDECLARED_PARAMS", "allow"),
        ("TEMPER_ADMISSION_MODE", "warn"),
        ("RAYON_NUM_THREADS", "1"),
        ("TZ", "Pacific/Kiritimati"),
        ("LC_ALL", "tr_TR.UTF-8"),
        ("LANG", "tr_TR.UTF-8"),
        ("HOME", "/nonexistent"),
        ("TMPDIR", "/nonexistent"),
        ("USER", "someone-else"),
        ("RUST_BACKTRACE", "full"),
    ];
    // The same builds found somewhere else on the search path are the same tools.
    let pinned_elsewhere = new_dir(work.join("pinned-elsewhere"))?;
    link_tools(&tools, &pinned_elsewhere)?;
    // The same bytes under another name too, since a verdict rests on what a bundle holds and not on where.
    let moved = elsewhere.join("the-same-bytes.qnt");
    fs::copy(&bundle, &moved).map_err(|e| format!("{}: {e}", moved.display()))?;
    let moved = moved.to_string_lossy().into_owned();
    let told = ["--bundle", moved.as_str(), "--store", other_store.as_str()];
    let again = admission(&program, &told, &pinned_elsewhere, &variables, &elsewhere)?;
    let same_as_first = |again: &Run, store: &str| -> Result<bool> {
        let written = files_under(Path::new(store))?;
        Ok(again.succeeded == run.succeeded && written.as_slice() == [(key.clone(), first.clone())])
    };
    if !same_as_first(&again, &other_store)? {
        broken.push(format!(
            "admission wrote something else under another environment and directory, the same bytes at another path: {}",
            again.said.trim()
        ));
    }

    // One processor at the lowest priority, where the machine has what that takes.
    let squeezed_store = work.join("squeezed-store").to_string_lossy().into_owned();
    let squeezed = Command::new("taskset")
        .args(["-c", "0", "nice", "-n", "19"])
        .arg(&program)
        .args(["--bundle", bundle.as_str(), "--store", squeezed_store.as_str()])
        .env_clear()
        .env("PATH", &pinned)
        .current_dir(&elsewhere)
        .stdin(Stdio::null())
        .output();
    if let Ok(out) = squeezed {
        let again = Run::of(out);
        if !same_as_first(&again, &squeezed_store)? {
            broken.push(format!(
                "admission wrote something else on one processor at the lowest priority: {}",
                again.said.trim()
            ));
        }
    }

    // The verdict's basis names each tool's hash, and another bundle is another key.
    let record = String::from_utf8_lossy(first).into_owned();
    for (name, path) in &tools {
        let out = succeed(Command::new("sha256sum").arg(path), "sha256sum")?;
        let hash = String::from_utf8_lossy(&out.stdout);
        let hash = hash.split_whitespace().next().unwrap_or_default();
        let names_it = record.lines().any(|line| {
            let words: Vec<&str> = line.split(' ').collect();
            matches!(words.as_slice(), ["tool", tool, _, sha] if tool == name && *sha == hash)
        });
        if !names_it {
            broken.push(format!("the verdict's basis does not name {name} with its hash {hash}"));
        }
    }
    let other_bundle = work.join("other-bundle.qnt");
    fs::write(&other_bundle, "module other { }\n").map_err(|e| format!("{}: {e}", other_bundle.display()))?;
    let other_bundle = other_bundle.to_string_lossy().into_owned();
    let third_store = work.join("third-store").to_string_lossy().into_owned();
    let told = ["--bundle", other_bundle.as_str(), "--store", third_store.as_str()];
    admission(&program, &told, &pinned, &[], &work)?;
    let third = files_under(Path::new(&third_store))?;
    if third.len() != 1 || third.first().is_some_and(|(name, _)| name == key) {
        broken.push("another bundle's bytes did not give another key".to_string());
    }

    // What it journaled is what a serving node decides on.
    let bundle_hash = key.split('/').next().unwrap_or_default();
    let loads = Command::new(built.join("fixtures"))
        .args(["would-load", store.as_str(), bundle_hash])
        .stdin(Stdio::null())
        .status()
        .map_err(|e| format!("the fixtures: {e}"))?;
    if loads.success() != run.succeeded {
        broken.push(format!("admission said {:?} and the load decision says {loads}", run.said.trim()));
    }
    Ok(broken)
}

/// Every file under a directory, by its path under it, with its bytes.
fn files_under(top: &Path) -> Result<Vec<(String, Vec<u8>)>> {
    let mut found = Vec::new();
    let mut waiting = vec![top.to_path_buf()];
    while let Some(directory) = waiting.pop() {
        let Ok(entries) = fs::read_dir(&directory) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                waiting.push(path);
            } else {
                let bytes = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
                let name = path.strip_prefix(top).unwrap_or(&path).to_string_lossy().into_owned();
                found.push((name, bytes));
            }
        }
    }
    found.sort();
    Ok(found)
}

// ---- C-15 ----

fn out_of_serve(built: &Path) -> Result<Vec<String>> {
    let root = workspace()?.root;
    let graph = Graph::read(&root)?;
    let mut broken = Vec::new();

    if !graph.has_program(ADMISSION) {
        broken.push(format!("{ADMISSION} is no program of its own"));
    }
    let serve_exists = graph.id_of(SERVE).is_some();
    let group = no_serve_group(&root)?;
    let builds_serve = SERVE_BUILT_FROM.iter().copied().chain(serve_exists.then_some(SERVE));
    let ir_of = |name: &str| {
        let deps = graph.depends.get(graph.id_of(name)?)?;
        deps.iter().find(|dep| graph.name_of(dep) == IR).cloned()
    };
    let admission_ir = ir_of(ADMISSION);
    if admission_ir.is_none() {
        broken.push("admission is not built from the IR crate".to_string());
    }
    for name in builds_serve {
        if graph.id_of(name).is_none() {
            return Err(format!("no package {name}, so this read the wrong thing"));
        }
        for linked in graph.links(name) {
            if linked == name {
                continue;
            }
            if NOT_IN_SERVE.contains(&linked.as_str()) || group.contains(&linked) {
                broken.push(format!("{name}, which the serving binary is built from, links {linked}"));
            }
        }
    }
    for name in [DECIDES_LOAD].into_iter().chain(serve_exists.then_some(SERVE)) {
        if ir_of(name) != admission_ir {
            broken.push(format!("{name} and admission are not built from one IR crate"));
        }
    }
    for (id, deps) in &graph.depends {
        if deps.iter().any(|dep| graph.name_of(dep) == ADMISSION) {
            let name = graph.name_of(id);
            broken.push(format!("{name} links admission, the only thing that writes a verdict"));
        }
    }

    if serve_exists {
        if !graph.has_program(SERVE) {
            broken.push(format!("{SERVE} is no program of its own"));
        }
        let library = dump(&root, built, SERVE, &["--lib"]);
        let program = dump(&root, built, SERVE, &["--bin", SERVE]);
        for (who, code) in [("serve's library", library), ("serve's program", program)] {
            if let Ok(code) = code {
                broken.extend(beyond(who, &code, &SERVE_MAY_NAME));
            }
        }
    } else {
        println!("admission-out-of-serve: not yet: the serving binary has no crate, so its own links and code wait");
    }

    let fixtures = build_programs(&root, built).and_then(|_| run_fixtures(built, "out-of-serve"));
    match fixtures {
        Ok(found) => {
            broken.extend(found);
            Ok(broken)
        }
        Err(why) => could_not_finish("admission-out-of-serve", broken, why),
    }
}
