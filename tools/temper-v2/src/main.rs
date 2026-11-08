//! `temper-v2`: the build's check runner, and the way to main.
//!
//! - `check`: run every executable in `checks/`, each in its own memory-limited scope.
//! - `push`: check what the commits touch, merge main in, and move main, here and on GitHub.
//! - `gate --watch`: the whole `check` on main's tip, one at a time, in the background.
//! - `status`: the promise ledger as of the last green gate, what is open, and how the gate stands.
//! - `dst`, `plant`, and the structure checks: see their modules.
//!
//! Results live in the repository's git directory (`temper-v2/results/<commit>`, `dst/<commit>`
//! and `plants/<commit>`), shared by every worktree and never committed. A gate's record is
//! `results/<commit>`, and a `check` of that commit writes `results/<commit>.check` beside it.

mod determinism;
mod dst;
mod gate;
mod json;
mod ledger;
mod plant;
mod push;
mod source;
mod structure;
mod toml;

use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use json::quote;
use source::is_plain_name;

type Result<T> = std::result::Result<T, String>;

const USAGE: &str = "\
usage: temper-v2 <command>

  check                      run every check in checks/ on this tree
  push [--approved <text>]   check what the commits touch, merge main in, and move main
  gate --watch               the whole check on main's tip, one run at a time; a row counts only here
  status [--json]            the promise ledger as of the last green gate, how the gate stands
  dst <scenario|a,b|all> [--seeds N] [--seed S] [--twice]
                             run DST and print each trace hash; --twice checks each seed repeats
  plant <ID|ID/name|all>     apply each planted bug in a throwaway worktree; its check must fail
  core-build                 the core is no_std, with no features or outside dependencies
  crate-graph                the crate-graph rules, from cargo metadata and the sources
  no-escapes                 kernel crates hold no lint suppressions or trust escapes
  determinism                the pinned runtime's determinism linter, over what must be deterministic
  ledger-check               the ID list, covers lines, plants and RED.md files agree
  ids [--routes] [SPEC.md]   print SPEC's IDs, or each ID and its route, to regenerate
                             promises/ids.txt and promises/routes.txt

SPEC.md is read from the path in TEMPER_V2_SPEC, unless one is given here.

A change that could loosen what judges (see push.rs) reaches main only with --approved, carrying
Sesh's words and where they were said. Adding a check, a scenario, a plant or a model needs none.
";

/// Paths whose every change needs Sesh's approval.
const PROTECTED: &[&str] = &[
    "tools/",
    // What the trace check judges, and what it is told, decide what a run may do: they judge as checks do.
    "crates/temper-sim/src/protocol.rs",
    "crates/temper-sim/src/protocol_log.rs",
    "crates/temper-sim/src/recording.rs",
    "crates/temper-scenarios/src/trace_check.rs",
    "models/trace-tie/",
    "AGENTS.md",
    ".claude/",
    "promises/",
    "vendor/",
    "Cargo.toml",
];
/// Names that change how the tree is built, linted or formatted, in whatever directory: each can
/// lower a lint, swap a target or turn formatting off, and cargo and rustfmt look for them upward.
const BUILD_SETTINGS: [&str; 7] = [
    ".cargo",
    "rust-toolchain",
    "rust-toolchain.toml",
    "rustfmt.toml",
    ".rustfmt.toml",
    "clippy.toml",
    ".clippy.toml",
];
/// Names that change what git sees in the tree, in whatever directory.
const GIT_SETTINGS: [&str; 3] = [".gitignore", ".gitattributes", ".gitmodules"];
/// Paths where adding is free but changing or deleting needs approval. The scenarios crate holds what
/// scenarios share, and a line there can loosen every one of them.
const PROTECTED_IF_CHANGED: &[&str] = &[
    "checks/",
    "models/",
    "scenarios/",
    "plants/",
    "guard-canaries/",
    "crates/temper-scenarios/",
];
/// Files in `checks/` that are its data. Every other file there is a check.
const CHECK_DATA: [&str; 2] = ["crates.txt", "dst-seeds"];
/// Set in place of a check's name in the results, when the checks can't go on.
const BEFORE_ANY_BUILD: &str = "before-any-build";
const TREE_UNCHANGED: &str = "tree-unchanged";
/// Set inside a memory-limited scope, so nested commands don't start another.
pub const IN_BOX: &str = "TEMPER_V2_IN_BOX";
/// Set while a plant's check runs, so a check can't start plants of its own.
pub const IN_PLANT: &str = "TEMPER_V2_IN_PLANT";
/// Set by the gate: a run of many seeds ends at the first one that fails, since the line is stopped by then.
pub const STOP_AT_RED: &str = "TEMPER_V2_STOP_AT_RED";
/// All that a check or a build inherits. Any other variable stays out: one could swap the tool a
/// script runs, lower every lint (`RUSTFLAGS`) or wrap the compiler (`RUSTC_WRAPPER`).
const INHERITED: [&str; 25] = [
    "PATH",
    "HOME",
    "USER",
    "LOGNAME",
    "LANG",
    "LC_ALL",
    "TERM",
    "TMPDIR",
    "XDG_RUNTIME_DIR",
    "DBUS_SESSION_BUS_ADDRESS",
    "CARGO_HOME",
    "RUSTUP_HOME",
    "CARGO_BUILD_JOBS",
    "CARGO_TARGET_DIR",
    "Z3_SYS_Z3_HEADER",
    "Z3_LIBRARY_PATH_OVERRIDE",
    "LD_LIBRARY_PATH",
    "LIBCLANG_PATH",
    "BINDGEN_EXTRA_CLANG_ARGS",
    "JAVA_HOME",
    "TEMPER_V2_SPEC",
    "TEMPER_V2_MEM",
    IN_BOX,
    IN_PLANT,
    STOP_AT_RED,
];

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let rest = args.get(1..).unwrap_or(&[]);
    let outcome = match args.first().map(String::as_str) {
        Some("check") => check_cmd(),
        Some("push") => push::push_cmd(rest),
        Some("gate") => gate::gate_cmd(rest),
        Some("status") => status_cmd(rest),
        Some("dst") => dst::dst_cmd(rest),
        Some("plant") => plant::plant_cmd(rest),
        Some("core-build") => structure::core_build_cmd(),
        Some("crate-graph") => structure::crate_graph_cmd(),
        Some("no-escapes") => structure::no_escapes_cmd(),
        Some("determinism") => determinism::determinism_cmd(),
        Some("ledger-check") => ledger::check_cmd(),
        Some("ids") => ledger::ids_cmd(rest),
        _ => {
            print!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    match outcome {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(message) => {
            eprintln!("temper-v2: {message}");
            ExitCode::from(2)
        }
    }
}

// ---- git ----

fn git(dir: &Path, args: &[&str]) -> Result<String> {
    git_raw(dir, args).map(|out| out.trim().to_string())
}

/// What a git command lists, each path whole: with `-z` it quotes none of them.
fn git_paths(dir: &Path, args: &[&str]) -> Result<Vec<String>> {
    let (command, rest) = args.split_first().ok_or("git needs a command")?;
    let args: Vec<&str> = [*command, "-z"].iter().chain(rest).copied().collect();
    let out = git_raw(dir, &args)?;
    Ok(out.split('\0').filter(|p| !p.is_empty()).map(str::to_string).collect())
}

fn git_raw(dir: &Path, args: &[&str]) -> Result<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("git: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

fn git_opt(dir: &Path, args: &[&str]) -> Option<String> {
    git(dir, args).ok().filter(|s| !s.is_empty())
}

fn repo_root() -> Result<PathBuf> {
    let cwd = env::current_dir().map_err(|e| e.to_string())?;
    git(&cwd, &["rev-parse", "--show-toplevel"]).map(PathBuf::from)
}

/// The git directory every worktree shares; results and the gate's state live here.
fn state_dir(root: &Path) -> Result<PathBuf> {
    let common = PathBuf::from(git(root, &["rev-parse", "--path-format=absolute", "--git-common-dir"])?);
    let dir = common.join("temper-v2");
    fs::create_dir_all(dir.join("results")).map_err(|e| e.to_string())?;
    Ok(dir)
}

fn is_ancestor(dir: &Path, a: &str, b: &str) -> bool {
    git(dir, &["merge-base", "--is-ancestor", a, b]).is_ok()
}

/// The hash of the files on disk. `git status` can't say: skip-worktree, assume-unchanged and exclude
/// files hide changes from it. So hash them all afresh, in an index of their own. Only the build
/// output is left out.
fn tree_hash(root: &Path) -> Result<String> {
    let index = state_dir(root)?.join(format!("tree-check-{}", std::process::id()));
    let hash = |args: &[&str]| -> Result<String> {
        let out = Command::new("git")
            .arg("-C")
            .arg(root)
            .args(args)
            .env("GIT_INDEX_FILE", &index)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("git: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "git {}: {}",
                args.join(" "),
                String::from_utf8_lossy(&out.stderr)
            ));
        }
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    };
    let everything = ["add", "--all", "--force", "--", ".", ":(exclude,top)target"];
    let tree = hash(&everything).and_then(|_| hash(&["write-tree"]));
    fs::remove_file(&index).ok();
    tree
}

/// Do the files on disk hash to HEAD's tree?
fn tree_is_commit(root: &Path) -> Result<bool> {
    Ok(tree_hash(root)? == git(root, &["rev-parse", "HEAD^{tree}"])?)
}

/// Does this path change how the tree is built?
fn is_build_setting(path: &str) -> bool {
    path.split('/').any(|part| BUILD_SETTINGS.contains(&part))
}

fn is_protected(path: &str) -> bool {
    PROTECTED.iter().any(|p| path.starts_with(p))
        || is_build_setting(path)
        || path.split('/').any(|part| GIT_SETTINGS.contains(&part))
}

// ---- what a child process sees ----

fn clean_env(command: &mut Command) -> &mut Command {
    command.env_clear();
    for name in INHERITED {
        if let Some(value) = env::var_os(name) {
            command.env(name, value);
        }
    }
    if env::var_os("CARGO_BUILD_JOBS").is_none() {
        command.env("CARGO_BUILD_JOBS", "4");
    }
    command
}

/// Cargo with a clean environment and at most four jobs.
fn cargo() -> Command {
    let mut command = Command::new("cargo");
    clean_env(&mut command);
    command
}

// ---- checks ----

pub struct CheckRun {
    name: String,
    ok: bool,
    secs: f64,
    /// All it said, for whoever has to name what failed.
    said: String,
}

/// Every check in `checks/`. One that can't run is still a check, and it counts as failed.
pub fn check_scripts(tree: &Path) -> Result<Vec<PathBuf>> {
    let dir = tree.join("checks");
    let is_check = |p: &PathBuf| p.is_file() && !CHECK_DATA.iter().any(|name| p.ends_with(name));
    let mut scripts: Vec<PathBuf> = fs::read_dir(&dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(is_check)
        .collect();
    scripts.sort();
    if scripts.is_empty() {
        return Err(format!("no checks in {}", dir.display()));
    }
    Ok(scripts)
}

fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.is_file()
        && fs::metadata(path)
            .map(|m| m.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
}

fn systemd_scopes_work() -> bool {
    Command::new("systemd-run")
        .args(["--user", "--scope", "--quiet", "--collect", "--", "true"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// A systemd scope with a memory limit and no swap, so a spike kills this job and not the
/// desktop app. What runs in it finds IN_BOX set, and at most four cargo jobs.
fn scope_command() -> Command {
    let mem = env::var("TEMPER_V2_MEM").unwrap_or_else(|_| "16G".to_string());
    let mut c = Command::new("systemd-run");
    clean_env(&mut c);
    c.args(["--user", "--scope", "--quiet", "--collect"])
        .arg(format!("--property=MemoryMax={mem}"))
        .arg("--property=MemorySwapMax=0")
        .arg("--")
        .env(IN_BOX, "1");
    c
}

/// Runs one check in its own scope, with a clean environment. Without systemd it runs unboxed.
pub fn run_boxed(tree: &Path, script: &Path, boxed: bool) -> io::Result<std::process::Output> {
    let mut cmd = if boxed {
        let mut c = scope_command();
        c.arg(script);
        c
    } else {
        let mut c = Command::new(script);
        clean_env(&mut c);
        c
    };
    cmd.current_dir(tree).stdin(Stdio::null()).output()
}

/// Re-runs this very command inside one scope and ends with its exit code, unless it is in one.
fn run_in_box() -> Result<()> {
    if env::var_os(IN_BOX).is_some() {
        return Ok(());
    }
    if !systemd_scopes_work() {
        println!("  (systemd scopes unavailable: this runs without a memory limit)");
        return Ok(());
    }
    let exe = env::current_exe().map_err(|e| e.to_string())?;
    let status = scope_command()
        .arg(exe)
        .args(env::args_os().skip(1))
        .status()
        .map_err(|e| format!("systemd-run: {e}"))?;
    std::process::exit(status.code().unwrap_or(2));
}

/// Runs every check on one tree. The tree judges itself here, so two things keep it honest: nothing
/// in it runs until cargo has said that no code of its own runs at build time, and each check runs
/// only while the tree still is what the first one saw. A check runs from the tree, so a tree that
/// changed could have changed the checks.
fn run_checks(tree: &Path, stop_at_red: bool) -> Result<Vec<CheckRun>> {
    let stopped = |name: &str| CheckRun {
        name: name.to_string(),
        ok: false,
        secs: 0.0,
        said: String::new(),
    };
    let found = structure::build_time_code(tree).unwrap_or_else(|error| vec![error]);
    if !found.is_empty() {
        println!("  {BEFORE_ANY_BUILD} ... FAIL\n{}", found.join("\n"));
        return Ok(vec![stopped(BEFORE_ANY_BUILD)]);
    }
    let boxed = systemd_scopes_work();
    if !boxed {
        println!("  (systemd scopes unavailable: checks run without a memory limit)");
    }
    let at_start = tree_hash(tree)?;
    let mut runs = Vec::new();
    for script in check_scripts(tree)? {
        if tree_hash(tree)? != at_start {
            println!("  {TREE_UNCHANGED} ... FAIL: what the last check built or ran changed the tree");
            runs.push(stopped(TREE_UNCHANGED));
            return Ok(runs);
        }
        let file_name = script.file_name().unwrap_or_default().to_string_lossy().to_string();
        // A name is a word in the results, so anything else in it could write a result of its own.
        let name: String = file_name
            .chars()
            .map(|c| if is_plain_name(&c.to_string()) { c } else { '_' })
            .collect();
        print!("  {name} ... ");
        io::stdout().flush().ok();
        if name != file_name {
            println!("FAIL (its name is not one plain word)");
            runs.push(stopped(&name));
            continue;
        }
        if !is_executable(&script) {
            println!("FAIL (it is not executable, so it cannot run)");
            runs.push(stopped(&name));
            continue;
        }
        let start = Instant::now();
        let out = run_boxed(tree, &script, boxed).map_err(|e| format!("{name}: {e}"))?;
        let secs = start.elapsed().as_secs_f64();
        let ok = out.status.success();
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let lines: Vec<&str> = text.lines().collect();
        let tail = lines[lines.len().saturating_sub(40)..].join("\n");
        println!("{} ({secs:.1}s)", if ok { "ok" } else { "FAIL" });
        if !ok {
            println!("{tail}");
        }
        runs.push(CheckRun {
            name,
            ok,
            secs,
            said: text,
        });
        if !ok && stop_at_red {
            return Ok(runs);
        }
    }
    if tree_hash(tree)? != at_start {
        println!("  {TREE_UNCHANGED} ... FAIL: what the last check built or ran changed the tree");
        runs.push(stopped(TREE_UNCHANGED));
    }
    Ok(runs)
}

// ---- results ----

struct Record {
    commit: String,
    time: u64,
    ok: bool,
    /// A gate's run, and no one's `check` of their own tree.
    gate: bool,
    checks: Vec<(String, bool, f64)>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// `file` is the commit for a gate, and `<commit>.check` for a check, which never overwrites one.
fn write_record(state: &Path, file: &str, r: &Record) -> Result<()> {
    let mut text = format!("commit={}\ntime={}\nok={}\ngate={}\n", r.commit, r.time, r.ok, r.gate);
    for (name, ok, secs) in &r.checks {
        text.push_str(&format!("check={name} {} {secs:.1}\n", if *ok { "ok" } else { "FAIL" }));
    }
    fs::write(state.join("results").join(file), text).map_err(|e| e.to_string())
}

fn read_record(path: &Path) -> Option<Record> {
    let text = fs::read_to_string(path).ok()?;
    let mut r = Record {
        commit: String::new(),
        time: 0,
        ok: false,
        gate: false,
        checks: Vec::new(),
    };
    for line in text.lines() {
        let (key, value) = line.split_once('=')?;
        match key {
            "commit" => r.commit = value.to_string(),
            "time" => r.time = value.parse().unwrap_or(0),
            "ok" => r.ok = value == "true",
            "gate" => r.gate = value == "true",
            "check" => {
                let parts: Vec<&str> = value.split(' ').collect();
                if let [name, verdict, secs] = parts[..] {
                    r.checks
                        .push((name.to_string(), verdict == "ok", secs.parse().unwrap_or(0.0)));
                }
            }
            _ => {}
        }
    }
    Some(r)
}

fn all_records(state: &Path) -> Vec<Record> {
    let mut records: Vec<Record> = fs::read_dir(state.join("results"))
        .map(|dir| {
            dir.filter_map(|e| e.ok())
                .filter_map(|e| read_record(&e.path()))
                .collect()
        })
        .unwrap_or_default();
    records.sort_by_key(|r| r.time);
    records
}

// ---- commands ----

fn check_cmd() -> Result<bool> {
    let root = repo_root()?;
    let state = state_dir(&root)?;
    let commit = git(&root, &["rev-parse", "HEAD"])?;
    let dirty = !tree_is_commit(&root)?;
    println!(
        "check {}{}",
        &commit[..12],
        if dirty { " (with uncommitted changes)" } else { "" }
    );
    let runs = run_checks(&root, false)?;
    let ok = runs.iter().all(|r| r.ok);
    if !dirty {
        write_record(
            &state,
            &format!("{commit}.check"),
            &Record {
                commit: commit.clone(),
                time: now(),
                ok,
                gate: false,
                checks: runs.iter().map(|r| (r.name.clone(), r.ok, r.secs)).collect(),
            },
        )?;
    }
    println!("{}", if ok { "all checks pass" } else { "checks failed" });
    Ok(ok)
}

/// Removes a throwaway worktree however its run ends.
struct Worktree<'a> {
    root: &'a Path,
    path: PathBuf,
}

impl Drop for Worktree<'_> {
    fn drop(&mut self) {
        let path = self.path.to_string_lossy().to_string();
        git(self.root, &["worktree", "remove", "--force", &path]).ok();
    }
}

/// `main`, as far as this machine knows it: GitHub's if that has moved past this checkout's.
fn main_tip(root: &Path) -> Option<String> {
    let at = |name: &str| git_opt(root, &["rev-parse", "--verify", "--quiet", name]);
    match (at("refs/heads/main"), at("refs/remotes/origin/main")) {
        (Some(here), Some(there)) if is_ancestor(root, &here, &there) => Some(there),
        (here, there) => here.or(there),
    }
}

fn status_cmd(args: &[String]) -> Result<bool> {
    let json = args.iter().any(|a| a == "--json");
    let root = repo_root()?;
    let state = state_dir(&root)?;
    let main = main_tip(&root).unwrap_or_default();
    let origin = git_opt(&root, &["rev-parse", "--verify", "--quiet", "refs/remotes/origin/main"]).unwrap_or_default();
    let sync = if main.is_empty() {
        "no main yet"
    } else if main == origin {
        "in sync with origin"
    } else if !origin.is_empty() && is_ancestor(&root, &origin, &main) {
        "ahead of origin"
    } else {
        "origin/main moved past this checkout"
    };
    let green = gate::last_green(&root, &state, &main);
    let promises = ledger::compute(&root, &state, green.as_deref().unwrap_or_default())?;
    let red = gate::Red::read(&state);
    let pushes = push::recent(&state);
    if json {
        let or_null = |value: &Option<String>| value.as_deref().map_or("null".to_string(), quote);
        let items: Vec<String> = pushes
            .iter()
            .map(|p| {
                format!(
                    "{{\"commit\":{},\"time\":{},\"secs\":{},\"approved\":{}}}",
                    quote(&p.commit),
                    p.time,
                    p.secs,
                    quote(&p.approved)
                )
            })
            .collect();
        println!(
            "{{\"main\":{},\"sync\":{},\"gate\":{{\"green\":{},\"red\":{}}},\"pushes\":[{}],{}}}",
            quote(&main),
            quote(sync),
            or_null(&green),
            or_null(&red.as_ref().map(gate::Red::line)),
            items.join(","),
            promises.json()
        );
        return Ok(true);
    }
    promises.print();
    if main.is_empty() {
        println!("main: none yet");
        return Ok(true);
    }
    let subject = git(&root, &["log", "-1", "--format=%s", &main])?;
    println!("main {} {subject}\n  {sync}", &main[..12]);
    match &green {
        Some(commit) if *commit == main => println!("  the gate is green at main's tip"),
        Some(commit) => println!("  rows count as of the last green gate, {}", &commit[..12]),
        None => println!("  no green gate yet"),
    }
    if let Some(red) = &red {
        println!("  {}", red.line());
    }
    for r in all_records(&state).iter().rev().filter(|r| r.gate).take(5) {
        let secs: f64 = r.checks.iter().map(|c| c.2).sum();
        let verdict = if r.ok { "green" } else { "red" };
        println!("  gate {} {verdict}, {secs:.0}s", &r.commit[..12]);
    }
    println!("recent pushes:");
    for p in pushes.iter().rev().take(10) {
        let approved = if p.approved.is_empty() {
            String::new()
        } else {
            format!(" (approved: {})", p.approved)
        };
        println!("  {} in {}s{approved}", &p.commit[..12], p.secs);
    }
    Ok(true)
}
