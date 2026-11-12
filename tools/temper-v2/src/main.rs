//! `temper-v2`: the build's check runner, and the way to main.
//!
//! - `check`: run every executable in `checks/`, each in its own memory-limited scope. `--only` and
//!   `--skip` run part of them, for an answer sooner: that is feedback, and it never counts.
//! - `push`: check what the commits touch, merge main in, and move main, here and on GitHub.
//! - `gate --watch`: the whole `check` on main's tip, one at a time, in the background.
//! - `status`: the promise ledger as of the last green gate, what is open, and how the gate stands.
//! - `dst`, `plant`, and the structure checks: see their modules.
//!
//! Results live in the repository's git directory (`temper-v2/results/<commit>`, `dst/<commit>`
//! and `plants/<commit>`), shared by every worktree and never committed. A gate's record is
//! `results/<commit>`, and a `check` of that commit writes `results/<commit>.check` beside it, or
//! `results/<commit>.part` if it ran part of them, naming what it left out.

mod determinism;
mod dst;
mod gate;
mod json;
mod kept;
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
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use json::quote;
use source::is_plain_name;

type Result<T> = std::result::Result<T, String>;

const USAGE: &str = "\
usage: temper-v2 <command>

  check [--only a,b | --skip a,b]
                             run every check in checks/ on this tree, or part of them; a name ending
                             in * is every check it starts; a part is feedback and counts for nothing
  push [--approved <text>]   check what the commits touch, merge main in, and move main
  gate --watch               the whole check on main's tip, one run at a time; a row counts only here
  status [--json]            the promise ledger as of the last green gate, how the gate stands
  dst <scenario|a,b|all> [--seeds N] [--seed S] [--twice | --twice-first N] [--shard i/n]
                             run DST and print each trace hash; --twice checks each seed repeats;
                             --twice-first N runs each seed once and repeats only the first N and
                             each seed RED.md names, and its result says twice=false; with all,
                             --shard i/n runs every nth scenario, each on all its seeds
  plant <ID|ID/name|all>     apply each planted bug in a worktree kept for plants; its check must fail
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
/// scenarios share, and a line there can loosen every one of them. The simulator is what every scenario runs on, so a
/// line there can loosen all of them too: a fault it stops drawing, a bound it widens, a copy of production it holds
/// in place of production (decision 183, rule 11).
const PROTECTED_IF_CHANGED: &[&str] = &[
    "checks/",
    "models/",
    "scenarios/",
    "plants/",
    "guard-canaries/",
    "crates/temper-scenarios/",
    "crates/temper-sim/",
    // The bundles the first-run scripts and the checks on a real process (the 44-serve-* checks) run, so a line changed in
    // one can hollow out a protected check (the lead, 11 November, about 8:34 pm).
    "docs/first-run/",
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
/// Set for each check: where the checks of this tree share their builds (`shared_build`).
pub const SHARED_BUILD: &str = "TEMPER_V2_SHARED_BUILD";
/// Set by whoever runs the checks to keep each check's builds in its own directory, as before the shared one.
const OWN_BUILDS: &str = "TEMPER_V2_OWN_BUILDS";
/// Set by the gate: a run of many seeds ends at the first one that fails, since the line is stopped by then.
pub const STOP_AT_RED: &str = "TEMPER_V2_STOP_AT_RED";
/// How this runner starts a check: in a scope of its own or not, in the tree's root, with only `INHERITED` from the
/// environment, its exit read as its answer. A pass kept for a check's inputs holds it too (`kept.rs`), so a change
/// to how a check is started, scoped or judged takes a new word here, and every kept pass goes.
pub(crate) const RUNNER: &str = "1";
/// All that a check or a build inherits. Any other variable stays out: one could swap the tool a
/// script runs, lower every lint (`RUSTFLAGS`) or wrap the compiler (`RUSTC_WRAPPER`).
pub(crate) const INHERITED: [&str; 27] = [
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
    // checks/60-dst and the canaries build scenarios at another opt-level. No lint or assertion goes by this.
    "CARGO_PROFILE_DEV_OPT_LEVEL",
    "Z3_SYS_Z3_HEADER",
    "Z3_LIBRARY_PATH_OVERRIDE",
    "LD_LIBRARY_PATH",
    "LIBCLANG_PATH",
    "BINDGEN_EXTRA_CLANG_ARGS",
    "JAVA_HOME",
    "TEMPER_V2_SPEC",
    "TEMPER_V2_MEM",
    // Where checks/43-small-checker finds the solvers, whose bytes it pins, so this swaps no tool.
    "TEMPER_V2_SOLVERS",
    IN_BOX,
    IN_PLANT,
    STOP_AT_RED,
];

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let rest = args.get(1..).unwrap_or(&[]);
    let outcome = match args.first().map(String::as_str) {
        Some("check") => check_cmd(rest),
        Some("push") => push::push_cmd(rest),
        Some("gate") => gate::gate_cmd(rest),
        Some("status") => status_cmd(rest),
        Some("dst") => dst::dst_cmd(rest),
        Some("plant") => plant::plant_cmd(rest),
        Some("core-build") => structure::core_build_cmd(),
        Some("crate-graph") => structure::crate_graph_cmd(),
        Some("no-escapes") => structure::no_escapes_cmd(),
        Some("one-unsafe-call") => structure::one_unsafe_call_cmd(),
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
    // Plants hash their trees side by side in one process, each with an index of its own.
    static NEXT_INDEX: AtomicUsize = AtomicUsize::new(0);
    let index = state_dir(root)?.join(format!(
        "tree-check-{}-{}",
        std::process::id(),
        NEXT_INDEX.fetch_add(1, Ordering::Relaxed)
    ));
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
    if env::var_os(OWN_BUILDS).is_none() {
        cmd.env(SHARED_BUILD, shared_build(tree));
    }
    cmd.current_dir(tree).stdin(Stdio::null()).output()
}

/// Where the checks of one tree build what they share: the tree's own target directory, which checks/10-build builds,
/// named as the cargo build directory (`CARGO_BUILD_BUILD_DIR`) of a check's builds of the workspace's crates, while
/// the check keeps its own target directory for what it links and runs. So a crate and every dependency of it compile
/// once a tree for every check that builds it with the same features, where each check's own directory compiled them
/// again. It is no cache: cargo compiles into it as into any build directory, and holds it locked while it does, so
/// the builds of checks beside each other take turns. A check that builds with flags or a compiler of its own does
/// not take it, and a plant's run never has it.
fn shared_build(tree: &Path) -> PathBuf {
    tree.join(env::var_os("CARGO_TARGET_DIR").map_or_else(|| PathBuf::from("target"), PathBuf::from))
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
    run_part(tree, stop_at_red, &Part::Every)
}

/// What the scenarios binary is built from: a diff that touches one of these changes what checks/60-dst runs.
const SCENARIOS_BUILT_FROM: [&str; 7] = [
    "crates/",
    "vendor/",
    "scenarios/",
    "Cargo.lock",
    "Cargo.toml",
    ".cargo/",
    "rust-toolchain.toml",
];

/// Which of the checks a run takes. Only `check` can ask for less than every one, and the gate never does.
enum Part {
    Every,
    Only(Vec<String>),
    Skip(Vec<String>),
    /// The checks whose inputs, as their kept keys hold them, the diff from this base to HEAD touches, and every
    /// check whose inputs are not written down, but those of them decision 186 leaves to the gate: what a landing must
    /// check again.
    TouchedBy(String),
}

impl Part {
    fn parse(args: &[String]) -> Result<Part> {
        let names = |list: &str| -> Result<Vec<String>> {
            let names: Vec<String> = list.split(',').map(str::to_string).collect();
            match names.iter().any(String::is_empty) {
                true => Err(format!("check: {list:?} holds an empty name")),
                false => Ok(names),
            }
        };
        match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
            [] => Ok(Part::Every),
            ["--only", list] => Ok(Part::Only(names(list)?)),
            ["--skip", list] => Ok(Part::Skip(names(list)?)),
            ["--touched-by", base] => Ok(Part::TouchedBy(base.to_string())),
            _ => Err("usage: temper-v2 check [--only a,b | --skip a,b | --touched-by <base>]".to_string()),
        }
    }

    fn names(&self) -> &[String] {
        match self {
            Part::Every | Part::TouchedBy(_) => &[],
            Part::Only(names) | Part::Skip(names) => names,
        }
    }

    /// Which of these scripts this run takes. A name that is no check stops it: a typo or a check since
    /// renamed must not leave a check out, or run nothing and say so as a pass, unseen.
    fn choose(&self, scripts: Vec<PathBuf>) -> Result<Vec<PathBuf>> {
        let name_of = |script: &PathBuf| script.file_name().unwrap_or_default().to_string_lossy().to_string();
        let is = |pattern: &str, name: &str| match pattern.strip_suffix('*') {
            Some(start) => name.starts_with(start),
            None => name == pattern,
        };
        for pattern in self.names() {
            if !scripts.iter().any(|script| is(pattern, &name_of(script))) {
                return Err(format!("check: {pattern} names no check in checks/"));
            }
        }
        let named = |script: &PathBuf| self.names().iter().any(|pattern| is(pattern, &name_of(script)));
        let chosen: Vec<PathBuf> = match self {
            Part::Every | Part::TouchedBy(_) => scripts,
            Part::Only(_) => scripts.into_iter().filter(named).collect(),
            Part::Skip(_) => scripts.into_iter().filter(|script| !named(script)).collect(),
        };
        if chosen.is_empty() {
            return Err("check: that leaves no check to run".to_string());
        }
        Ok(chosen)
    }

    /// Which of this tree's scripts this run takes. `--touched-by` says which it took and why, and may take none.
    fn choose_in(&self, tree: &Path, scripts: Vec<PathBuf>) -> Result<Vec<PathBuf>> {
        let Part::TouchedBy(base) = self else {
            return self.choose(scripts);
        };
        let base = git(tree, &["rev-parse", "--verify", &format!("{base}^{{commit}}")])?;
        let head = git(tree, &["rev-parse", "HEAD"])?;
        let changed = git_paths(tree, &["diff", "--name-only", &base, &head])?;
        // A change to how a check is started or how its pass is kept changes every key, so every check runs.
        let runner = |at: &str| -> Option<String> {
            let main = git(tree, &["show", &format!("{at}:tools/temper-v2/src/main.rs")]).ok()?;
            let from = main.find("pub(crate) const RUNNER")?;
            let to = from + main[from..].find("pub(crate) const INHERITED")?;
            let end = to + main[to..].find("];")?;
            Some(main[from..end].to_string())
        };
        let everything = changed.iter().any(|path| path == "tools/temper-v2/src/kept.rs")
            || runner(&base).is_none()
            || runner(&base) != runner(&head);
        println!(
            "touched-by {}: {} file(s) changed from it to {}",
            &base[..12],
            changed.len(),
            &head[..12]
        );
        let mut chosen = Vec::new();
        let mut left = 0;
        let mut to_the_gate = Vec::new();
        for script in scripts {
            let name = script.file_name().unwrap_or_default().to_string_lossy().to_string();
            match touches(&name, &kept::inputs(tree, &head, &name, &script), &changed, everything) {
                Touched::Gate => to_the_gate.push(name),
                Touched::Take(why) => {
                    println!("  takes {name}: {why}");
                    chosen.push(script);
                }
                Touched::Not => left += 1,
            }
        }
        println!(
            "touched-by: {} check(s) to run, {left} read nothing the diff touches, and decision 186 leaves {} to the \
             gate: {}",
            chosen.len(),
            to_the_gate.len(),
            to_the_gate.join(", ")
        );
        Ok(chosen)
    }

    /// How a record says what this run left out.
    fn word(&self) -> String {
        match self {
            Part::Every => "every".to_string(),
            Part::Only(names) => format!("only:{}", names.join(",")),
            Part::Skip(names) => format!("skip:{}", names.join(",")),
            Part::TouchedBy(base) => format!("touched-by:{base}"),
        }
    }
}

fn run_part(tree: &Path, stop_at_red: bool, part: &Part) -> Result<Vec<CheckRun>> {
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
    // Only a commit's checks can speak for that commit.
    let commit = tree_is_commit(tree)?
        .then(|| git(tree, &["rev-parse", "HEAD"]))
        .transpose()?;
    fs::remove_file(passed_file(&state_dir(tree)?, commit.as_deref().unwrap_or_default())).ok();
    let mut runs = Vec::new();
    let scripts = part.choose_in(tree, check_scripts(tree)?)?;
    for batch in scripts.chunk_by(|a, b| runs_beside_others(a) && runs_beside_others(b)) {
        if tree_hash(tree)? != at_start {
            println!("  {TREE_UNCHANGED} ... FAIL: what the last check built or ran changed the tree");
            runs.push(stopped(TREE_UNCHANGED));
            return Ok(runs);
        }
        let done = run_batch(tree, batch, boxed, commit.as_deref(), stop_at_red)?;
        let stop = stop_at_red && done.iter().any(|run| !run.ok);
        runs.extend(done);
        if stop {
            return Ok(runs);
        }
    }
    if tree_hash(tree)? != at_start {
        println!("  {TREE_UNCHANGED} ... FAIL: what the last check built or ran changed the tree");
        runs.push(stopped(TREE_UNCHANGED));
    }
    Ok(runs)
}

/// The build comes first, alone, since the rest build on what it leaves. The coverage, the plants and the trace
/// canaries, 61 to 71, each want every core there is, and build the tree anew besides. The others take a core or a
/// few each, for a compile, a read of what one dumps, a model on four threads or one simulated measurement, so they
/// share: none measures wall-clock time, and each search's limit is many times what it takes. The checks from 72 up
/// ran one at a time on 16 cores in 2,702 s at 1f1a329f, mostly on one core each. The simulator, 60, shares too: it
/// runs a copy of the program the build left, one seed a process, and a seed's trace is of simulated time alone.
fn runs_beside_others(script: &Path) -> bool {
    let name = script.file_name().unwrap_or_default().to_string_lossy();
    (*name >= *"20" && *name < *"61") || *name >= *"72"
}

/// The simulator takes every core it is given for as long as the others together, so it starts first, on a worker of
/// its own, and the others share what is left: 797 s of seeds at 6f208e2f7 on 16 cores, and 50 checks in 350 s.
fn starts_first(script: &Path) -> bool {
    let name = script.file_name().unwrap_or_default().to_string_lossy();
    *name >= *"60" && *name < *"61"
}

/// Runs these checks, side by side if there are many, and returns them in this order. The tree is hashed
/// before and after the lot: a check may rewrite a file of its own with the same bytes, and until it ends
/// its neighbour would see a tree that changed. Past a red when `stop_at_red` says so, only what has
/// already started goes on.
fn run_batch(
    tree: &Path,
    batch: &[PathBuf],
    boxed: bool,
    commit: Option<&str>,
    stop_at_red: bool,
) -> Result<Vec<CheckRun>> {
    let cores = thread::available_parallelism().map_or(1, |n| n.get());
    let first = batch.iter().filter(|script| starts_first(script)).count();
    let workers = (cores / 3 + first).clamp(1, batch.len());
    // Where each worker takes its next check from: those that start first, then the rest in their order.
    let order: Vec<usize> = (0..batch.len())
        .filter(|&at| starts_first(&batch[at]))
        .chain((0..batch.len()).filter(|&at| !starts_first(&batch[at])))
        .collect();
    let next = AtomicUsize::new(0);
    let stop = AtomicBool::new(false);
    let done = Mutex::new(Vec::new());
    thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let Some(&at) = order.get(next.fetch_add(1, Ordering::Relaxed)) else {
                        return;
                    };
                    let Some(script) = batch.get(at).filter(|_| !stop.load(Ordering::Relaxed)) else {
                        return;
                    };
                    let run = run_one_check(tree, script, boxed, workers == 1, commit);
                    stop.fetch_or(
                        run.as_ref().map_or(true, |run| !run.ok && stop_at_red),
                        Ordering::Relaxed,
                    );
                    if let (Ok(run), Some(commit)) = (&run, commit)
                        && run.ok
                    {
                        note_passed(tree, commit, &run.name);
                    }
                    if let Ok(mut done) = done.lock() {
                        done.push((at, run));
                    }
                }
            });
        }
    });
    let mut done = done.into_inner().unwrap_or_default();
    done.sort_by_key(|(at, _)| *at);
    done.into_iter().map(|(_, run)| run).collect()
}

/// Where this commit's run of the checks says which have passed so far, so that plants need not run a
/// check clean that this gate has just seen pass on this very commit.
fn passed_file(state: &Path, commit: &str) -> PathBuf {
    state.join("passed").join(commit)
}

fn note_passed(tree: &Path, commit: &str, check: &str) {
    let Ok(state) = state_dir(tree) else { return };
    fs::create_dir_all(state.join("passed")).ok();
    let opened = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(passed_file(&state, commit));
    if let Ok(mut file) = opened {
        file.write_all(format!("{check}\n").as_bytes()).ok();
    }
}

/// The checks seen to pass at this commit, in the run of them going on or the last one.
fn passed_at(state: &Path, commit: &str) -> Vec<String> {
    let text = fs::read_to_string(passed_file(state, commit)).unwrap_or_default();
    text.lines().map(str::to_string).collect()
}

/// What a check's last lines don't have to be: the lines `dst` says a seed failed by, each with its scenario, its seed
/// and why, which a run of many passing seeds after it would otherwise push out of a gate's log.
const A_SEED_FAILED: [&str; 3] = [" FAILED: ", " CRASHED, which is not red: ", " NOT DETERMINISTIC: "];
/// How many of a failed check's last lines a log keeps.
const LAST_LINES: usize = 40;

/// What a failed check says in a log: each line above its last ones that says a seed failed, and then its last ones.
fn what_a_failure_keeps(lines: &[&str]) -> String {
    let last = lines.len().saturating_sub(LAST_LINES);
    let (above, kept) = lines.split_at(last);
    let failed = above
        .iter()
        .filter(|line| A_SEED_FAILED.iter().any(|said| line.contains(said)));
    failed.chain(kept).copied().collect::<Vec<_>>().join("\n")
}

/// One check, in a scope of its own if `boxed`. Alone it says its name as it starts, and side by side, as it ends.
fn run_one_check(tree: &Path, script: &Path, boxed: bool, alone: bool, commit: Option<&str>) -> Result<CheckRun> {
    let file_name = script.file_name().unwrap_or_default().to_string_lossy().to_string();
    // A name is a word in the results, so anything else in it could write a result of its own.
    let name: String = file_name
        .chars()
        .map(|c| if is_plain_name(&c.to_string()) { c } else { '_' })
        .collect();
    let refused = |why: &str| {
        println!("  {name} ... FAIL ({why})");
        CheckRun {
            name: name.clone(),
            ok: false,
            secs: 0.0,
            said: String::new(),
        }
    };
    if name != file_name {
        return Ok(refused("its name is not one plain word"));
    }
    if !is_executable(script) {
        return Ok(refused("it is not executable, so it cannot run"));
    }
    // A check that passed on inputs the same as these, byte for byte, gives that answer: decision 116.
    let kept = commit.and_then(|commit| kept::lookup(tree, commit, &name, script));
    if let Some(kept::Kept {
        passed_at: Some(at), ..
    }) = &kept
    {
        let said = format!(
            "kept: it passed at {} on inputs the same as these",
            &at[..at.len().min(12)]
        );
        println!("  {name} ... ok (0.0s, {said})");
        return Ok(CheckRun {
            name,
            ok: true,
            secs: 0.0,
            said,
        });
    }
    if alone {
        print!("  {name} ... ");
        io::stdout().flush().ok();
    }
    let start = Instant::now();
    let out = run_boxed(tree, script, boxed).map_err(|e| format!("{name}: {e}"))?;
    let secs = start.elapsed().as_secs_f64();
    let ok = out.status.success();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let lines: Vec<&str> = text.lines().collect();
    let mut shown = format!("{} ({secs:.1}s)", if ok { "ok" } else { "FAIL" });
    if !ok {
        shown = format!("{shown}\n{}", what_a_failure_keeps(&lines));
        if let Some(file) = keep_whole_output(tree, &name, &text) {
            shown = format!(
                "{shown}\n  (its whole output, {} lines: {})",
                lines.len(),
                file.display()
            );
        }
    } else {
        // A check that passes says nothing here, but for what it left another machine to judge.
        for line in lines.iter().filter(|line| line.starts_with("judged elsewhere: ")) {
            shown = format!("{shown}\n{line}");
        }
    }
    if alone {
        println!("{shown}");
    } else {
        println!("  {name} ... {shown}");
    }
    if let (true, Some(kept), Some(commit)) = (ok, &kept, commit) {
        kept.record(commit);
    }
    Ok(CheckRun {
        name,
        ok,
        secs,
        said: text,
    })
}

/// A failing check's whole output, in a file of its own: the log keeps its last 40 lines, and a count read from those is
/// wrong. In `TEMPER_V2_OUTPUTS` if that names a directory, which the gate's loops set beside each run's log, and else
/// under `outputs/<commit>` in the state directory, where only the newest 30 commits' stay.
fn keep_whole_output(tree: &Path, name: &str, text: &str) -> Option<PathBuf> {
    let dir = match env::var_os("TEMPER_V2_OUTPUTS") {
        Some(dir) => PathBuf::from(dir),
        None => {
            let outputs = state_dir(tree).ok()?.join("outputs");
            let commit = git(tree, &["rev-parse", "--short=12", "HEAD"]).ok()?;
            let mut kept: Vec<(SystemTime, PathBuf)> = fs::read_dir(&outputs)
                .map(|dir| {
                    dir.filter_map(|entry| entry.ok())
                        .filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.path())))
                        .collect()
                })
                .unwrap_or_default();
            kept.sort();
            let old = kept.len().saturating_sub(30);
            for (_, path) in kept.into_iter().take(old) {
                fs::remove_dir_all(path).ok();
            }
            outputs.join(commit)
        }
    };
    fs::create_dir_all(&dir).ok()?;
    let file = dir.join(format!("{name}.out"));
    fs::write(&file, text).ok()?;
    Some(file)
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
    fs::write(state.join("results").join(file), record_text(r)).map_err(|e| e.to_string())
}

fn record_text(r: &Record) -> String {
    let mut text = format!("commit={}\ntime={}\nok={}\ngate={}\n", r.commit, r.time, r.ok, r.gate);
    for (name, ok, secs) in &r.checks {
        text.push_str(&format!("check={name} {} {secs:.1}\n", if *ok { "ok" } else { "FAIL" }));
    }
    text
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

/// What `--touched-by` does with one check.
#[derive(PartialEq, Eq, Debug)]
enum Touched {
    /// Decision 186 leaves it to the gate after the push, and no reads line says what touches it (`gate_only`).
    Gate,
    /// The diff touches it, for this reason.
    Take(String),
    Not,
}

/// What `--touched-by` does with a check. One whose reads aren't written down, or can't be followed, is taken by every
/// diff, since no diff can say it is untouched (F and the lead, about 6:48 pm: 45-assertion-backends broke 171b unseen),
/// but one decision 186 leaves to the gate stays there (61-no-unrun-code, 70-plants), and 60-dst stays there unless
/// the diff touches what the scenarios binary is built from. Any other, a gate-only one
/// among them, is taken when the diff touches what it reads, or how a check is started or kept, as before (the lead,
/// about 7:37 pm).
fn touches(name: &str, inputs: &kept::Inputs, changed: &[String], everything: bool) -> Touched {
    let why = match inputs {
        // The simulator keeps its answer by its binary's bytes, so a landing runs 60-dst when the diff touches what that
        // binary is built from, as main did, and its 3 seeds then run as the gate's do.
        kept::Inputs::NoLine if name == "60-dst" => match changed
            .iter()
            .find(|file| SCENARIOS_BUILT_FROM.iter().any(|from| file.starts_with(from)))
        {
            Some(file) => Some(format!("the scenarios binary is built from {file}")),
            None => return Touched::Gate,
        },
        kept::Inputs::NoLine | kept::Inputs::Unnamed if gate_only(name) => return Touched::Gate,
        kept::Inputs::NoLine => Some("it has no reads line, so every diff touches it".to_string()),
        kept::Inputs::Unnamed => {
            Some("its reads line names what this can't follow, so every diff touches it".to_string())
        }
        _ if everything => Some("how a check is started or kept changed".to_string()),
        kept::Inputs::Paths(paths) => {
            let reads = |file: &&String| {
                paths.iter().any(|path| {
                    *file == path
                        || file
                            .strip_prefix(path.as_str())
                            .is_some_and(|rest| rest.starts_with('/'))
                })
            };
            let hits: Vec<&String> = changed.iter().filter(reads).collect();
            hits.first().map(|first| match hits.len() {
                1 => format!("it reads {first}"),
                more => format!("it reads {first} and {} more changed", more - 1),
            })
        }
    };
    why.map_or(Touched::Not, Touched::Take)
}

/// The checks a push leaves to the gate (decision 186): one list, which run/pre-push.sh reads too (D, on the lead's
/// word, about 6:56 pm).
const GATE_ONLY: &str = include_str!("gate-only.txt");

fn gate_only(name: &str) -> bool {
    let globs = GATE_ONLY
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'));
    globs.into_iter().any(|glob| fits(glob, name))
}

/// A glob in which `*` stands for any run of characters.
fn fits(glob: &str, name: &str) -> bool {
    match glob.split_once('*') {
        None => glob == name,
        Some((head, rest)) => {
            let tail = name.strip_prefix(head);
            tail.is_some_and(|tail| (0..=tail.len()).any(|at| tail.is_char_boundary(at) && fits(rest, &tail[at..])))
        }
    }
}

/// `touches` on a few checks and diffs, and the gate's list on a few names, for ledger-check.
pub fn touched_cases() -> (usize, Vec<String>) {
    let paths = || kept::Inputs::Paths(vec!["crates/a".to_string()]);
    let (take, not, gate) = (Some(true), Some(false), None);
    let cases = [
        (
            "45-assertion-backends",
            kept::Inputs::NoLine,
            "crates/x/src/lib.rs",
            false,
            take,
        ),
        ("50-ledger", kept::Inputs::NoLine, "docs/x.md", false, take),
        ("49-x", kept::Inputs::Unnamed, "docs/x.md", false, take),
        ("49-x", paths(), "crates/a/src/lib.rs", false, take),
        ("49-x", paths(), "crates/ab/src/lib.rs", false, not),
        ("49-x", paths(), "crates/b/src/lib.rs", true, take),
        ("60-dst", kept::Inputs::NoLine, "scenarios/x/it.rs", false, take),
        ("60-dst", kept::Inputs::NoLine, "docs/x.md", true, gate),
        (
            "61-no-unrun-code",
            kept::Inputs::NoLine,
            "crates/x/src/lib.rs",
            true,
            gate,
        ),
        ("10-build", paths(), "crates/a/src/lib.rs", false, take),
        ("10-build", paths(), "crates/b/src/lib.rs", false, not),
    ];
    let mut broken = vec![];
    for (name, inputs, file, everything, taken) in &cases {
        let touched = touches(name, inputs, &[(*file).to_string()], *everything);
        let said = match touched {
            Touched::Gate => None,
            Touched::Take(_) => Some(true),
            Touched::Not => Some(false),
        };
        if said != *taken {
            broken.push(format!(
                "touched-by: {name} on a diff of {file} is {touched:?}, not {taken:?}"
            ));
        }
    }
    let to_the_gate = [
        ("47-sim-runs-production", true),
        ("49-module-proofs", true),
        ("60-dst", true),
        ("49-lean-sheet", true),
        ("49-leaner", false),
        ("45-assertion-backends", false),
    ];
    for (name, left) in to_the_gate {
        if gate_only(name) != left {
            broken.push(format!("touched-by: {name} left to the gate: {left}, and is not"));
        }
    }
    (cases.len() + to_the_gate.len(), broken)
}

// ---- commands ----

fn check_cmd(args: &[String]) -> Result<bool> {
    let part = Part::parse(args)?;
    let root = repo_root()?;
    let state = state_dir(&root)?;
    let commit = git(&root, &["rev-parse", "HEAD"])?;
    let dirty = !tree_is_commit(&root)?;
    println!(
        "check {}{}{}",
        &commit[..12],
        if dirty { " (with uncommitted changes)" } else { "" },
        if matches!(part, Part::Every) {
            String::new()
        } else {
            format!(" {}", part.word())
        }
    );
    let runs = run_part(&root, false, &part)?;
    let ok = runs.iter().all(|r| r.ok);
    let record = Record {
        commit: commit.clone(),
        time: now(),
        ok,
        gate: false,
        checks: runs.iter().map(|r| (r.name.clone(), r.ok, r.secs)).collect(),
    };
    if matches!(part, Part::Every) {
        if !dirty {
            write_record(&state, &format!("{commit}.check"), &record)?;
        }
        println!("{}", if ok { "all checks pass" } else { "checks failed" });
        return Ok(ok);
    }
    // Part of the checks says nothing of the rest, so nothing here can read as a whole run's answer.
    if !dirty {
        let text = format!("{}part={}\n", record_text(&record), part.word());
        let file = state.join("results").join(format!("{commit}.part"));
        fs::write(file, text).map_err(|e| e.to_string())?;
    }
    println!(
        "part of the checks, {}: {}. This is feedback, not the gate",
        part.word(),
        if ok { "none failed" } else { "some failed" }
    );
    Ok(ok)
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
    if json {
        let or_null = |value: &Option<String>| value.as_deref().map_or("null".to_string(), quote);
        println!(
            "{{\"main\":{},\"sync\":{},\"gate\":{{\"green\":{},\"red\":{}}},{}}}",
            quote(&main),
            quote(sync),
            or_null(&green),
            or_null(&red.as_ref().map(gate::Red::line)),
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
    println!(
        "{}",
        git(&root, &["log", "--first-parent", "-10", "--format=  %h %s", &main])?
    );
    Ok(true)
}
