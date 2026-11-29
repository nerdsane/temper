mod determinism;
mod dst;
mod json;
mod kept;
mod ledger;
mod plant;
mod push;
mod scenario_code;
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
                             in * is every check it starts; on main's line a part's answers count as a whole run's
  push [--approved <text>]   check what the commits touch, merge main in, and move main; main's own
                             landings go through run/pushf.sh, which is in the records, not this repo
  status [--json] [--results <dir>]
                             the promise ledger at main's tip, each check by its newest answer on main's line;
                             --results reads the dst and plant answers from the line's per-run result files,
                             <dir>/<commit>/dst and <dir>/<commit>/plants (a copy of R2's line/dst/), and
                             not from this checkout's state directory, so any machine can compute it
  dst <scenario|a,b|all> [--seeds N] [--seed S] [--twice | --twice-first N] [--shard i/n]
                             run DST and print each trace hash; --twice checks each seed repeats;
                             --twice-first N runs each seed once and repeats only the first N and
                             each seed RED.md names, and its result says twice=false; with all,
                             --shard i/n runs every nth scenario, each on all its seeds
  plant <ID|ID/name|all> [--share i/n]
                             apply each planted bug in a worktree kept for plants; its check must fail;
                             --share takes share i of n, by whole checks, of a run split over machines
  core-build                 the core is no_std, with no features or outside dependencies
  crate-graph                the crate-graph rules, from cargo metadata and the sources
  no-escapes                 kernel crates hold no lint suppressions or trust escapes
  determinism                the pinned runtime's determinism linter, over what must be deterministic
  ledger-check               the ID list, covers lines, plants and RED.md files agree
  ids [--routes] [SPEC.md]   print SPEC's IDs, or each ID and its route, to regenerate
                             promises/ids.txt and promises/routes.txt
  inputs <check>...          print each check's name, a tab, and the paths its reads line holds it to,
                             as its kept pass and the background checks take them from this tree

SPEC.md is read from the path in TEMPER_V2_SPEC, unless one is given here.

A change that could loosen what judges (see push.rs) reaches main only with --approved \"Per decision
<N>[ (<item>)]; reviewed run/reviews/<name>.md\", read from the DECISIONS.md TEMPER_V2_DECISIONS names: main's,
the one canonical copy (decision 225), taken from main outside the tree being pushed, never that tree's own. It must
hold decision N as Sesh's, and the review must be a file under run/reviews beside it. With no DECISIONS.md to read,
push takes no approval. Adding a check, a scenario, a plant or a model needs none.
";

const PROTECTED: &[&str] = &[
    "tools/",
    "crates/temper-sim/src/protocol.rs",
    "crates/temper-sim/src/protocol_log.rs",
    "crates/temper-sim/src/recording.rs",
    "models/trace-tie/",
    "AGENTS.md",
    ".claude/",
    "promises/",
    "vendor/",
    "Cargo.toml",
];
const BUILD_SETTINGS: [&str; 7] = [
    ".cargo",
    "rust-toolchain",
    "rust-toolchain.toml",
    "rustfmt.toml",
    ".rustfmt.toml",
    "clippy.toml",
    ".clippy.toml",
];
const GIT_SETTINGS: [&str; 3] = [".gitignore", ".gitattributes", ".gitmodules"];
const PROTECTED_IF_CHANGED: &[&str] = &[
    "checks/",
    "models/",
    "scenarios/",
    "plants/",
    "guard-canaries/",
    "crates/temper-scenarios/",
    "crates/temper-sim/",
    "docs/first-run/",
];
const CHECK_DATA: [&str; 4] = ["crates.txt", "dst-seeds", "plant-clean-seeds", "plant-seed-minutes"];
const BEFORE_ANY_BUILD: &str = "before-any-build";
const TREE_UNCHANGED: &str = "tree-unchanged";
pub const IN_BOX: &str = "TEMPER_V2_IN_BOX";
pub const IN_PLANT: &str = "TEMPER_V2_IN_PLANT";
pub const SHARED_BUILD: &str = "TEMPER_V2_SHARED_BUILD";
const OWN_BUILDS: &str = "TEMPER_V2_OWN_BUILDS";
pub const STOP_AT_RED: &str = "TEMPER_V2_STOP_AT_RED";
pub(crate) const RUNNER: &str = "1";
pub(crate) const INHERITED: [&str; 28] = [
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
    // The gate's own setting (0), so a check's cargo builds what the gate built: with it unset, a check's build of
    // temper-v2 is another unit, and its uplift replaced the gate's running tool (27 Nov, job 55763: 0 then unset
    // compiles again and swaps target/debug/temper-v2; 0 then 0 is Fresh and leaves it).
    "CARGO_INCREMENTAL",
    "CARGO_TARGET_DIR",
    "CARGO_PROFILE_DEV_OPT_LEVEL",
    "Z3_SYS_Z3_HEADER",
    "Z3_LIBRARY_PATH_OVERRIDE",
    "LD_LIBRARY_PATH",
    "LIBCLANG_PATH",
    "BINDGEN_EXTRA_CLANG_ARGS",
    "JAVA_HOME",
    "TEMPER_V2_SPEC",
    "TEMPER_V2_MEM",
    "TEMPER_V2_SOLVERS",
    IN_BOX,
    IN_PLANT,
    STOP_AT_RED,
];

fn main() -> ExitCode {
    kept::remember_exe();
    let args: Vec<String> = env::args().skip(1).collect();
    let rest = args.get(1..).unwrap_or(&[]);
    let outcome = match args.first().map(String::as_str) {
        Some("check") => check_cmd(rest),
        Some("push") => push::push_cmd(rest),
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
        Some("inputs") => inputs_cmd(rest),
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

fn git(dir: &Path, args: &[&str]) -> Result<String> {
    git_raw(dir, args).map(|out| out.trim().to_string())
}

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

/// `temper-v2 inputs <check>...`: each check's name, a tab, and its inputs as `kept::inputs` gives them from this
/// tree's files at HEAD, space-separated, or `no reads line` or `unnamed` (checks/86-reads-name-what-builds reads them).
/// It lives here, not in kept.rs, since a change to kept.rs starts every kept pass again (`starts_otherwise`).
fn inputs_cmd(names: &[String]) -> Result<bool> {
    let tree = repo_root()?;
    for name in names {
        let said = match kept::inputs(&tree, "HEAD", name, &tree.join("checks").join(name)) {
            kept::Inputs::Paths(paths) => paths.join(" "),
            kept::Inputs::NoLine => "no reads line".to_string(),
            kept::Inputs::Unnamed => "unnamed".to_string(),
        };
        println!("{name}\t{said}");
    }
    Ok(true)
}

fn repo_root() -> Result<PathBuf> {
    let cwd = env::current_dir().map_err(|e| e.to_string())?;
    git(&cwd, &["rev-parse", "--show-toplevel"]).map(PathBuf::from)
}

fn state_dir(root: &Path) -> Result<PathBuf> {
    let common = PathBuf::from(git(root, &["rev-parse", "--path-format=absolute", "--git-common-dir"])?);
    let dir = common.join("temper-v2");
    fs::create_dir_all(dir.join("results")).map_err(|e| e.to_string())?;
    Ok(dir)
}

fn is_ancestor(dir: &Path, a: &str, b: &str) -> bool {
    git(dir, &["merge-base", "--is-ancestor", a, b]).is_ok()
}

fn tree_hash(root: &Path) -> Result<String> {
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

fn tree_is_commit(root: &Path) -> Result<bool> {
    Ok(tree_hash(root)? == git(root, &["rev-parse", "HEAD^{tree}"])?)
}

fn is_build_setting(path: &str) -> bool {
    path.split('/').any(|part| BUILD_SETTINGS.contains(&part))
}

fn is_protected(path: &str) -> bool {
    PROTECTED.iter().any(|p| path.starts_with(p))
        || is_build_setting(path)
        || path.split('/').any(|part| GIT_SETTINGS.contains(&part))
}

fn clean_env(command: &mut Command) -> &mut Command {
    command.env_clear();
    for name in INHERITED {
        if let Some(value) = env::var_os(name) {
            command.env(name, value);
        }
    }
    // 4 jobs, not the machine's cores: a gate runs about 16 checks at once beside dst, and 16 jobs each starved dst's
    // scenario run, the gate's limiting lane (measured gate 876 s at 16 jobs, 512 s at 4, verdicts identical; 27 Nov).
    if env::var_os("CARGO_BUILD_JOBS").is_none() {
        command.env("CARGO_BUILD_JOBS", "4");
    }
    command
}

fn cargo() -> Command {
    let mut command = Command::new("cargo");
    clean_env(&mut command);
    command
}

pub struct CheckRun {
    name: String,
    ok: bool,
    secs: f64,
    /// It exited with a code `could_not_run` reads (2, the code every check gives when a tool, a store or a setting it
    /// needs is not there, or the shell's 126 or 127): it tested nothing, so it is neither a pass nor a finding.
    unrun: bool,
}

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

fn shared_build(tree: &Path) -> PathBuf {
    tree.join(env::var_os("CARGO_TARGET_DIR").map_or_else(|| PathBuf::from("target"), PathBuf::from))
}

fn run_in_box() -> Result<()> {
    if env::var_os(IN_BOX).is_some() {
        return Ok(());
    }
    if !systemd_scopes_work() {
        println!("  (systemd scopes unavailable: this runs without a memory limit)");
        return Ok(());
    }
    let exe = env::current_exe().map_err(|e| e.to_string())?;
    let mut boxed = scope_command();
    // push reads its approval's records again inside the box.
    if let Some(records) = env::var_os("TEMPER_V2_DECISIONS") {
        boxed.env("TEMPER_V2_DECISIONS", records);
    }
    let status = boxed
        .arg(exe)
        .args(env::args_os().skip(1))
        .status()
        .map_err(|e| format!("systemd-run: {e}"))?;
    std::process::exit(status.code().unwrap_or(2));
}

const SCENARIOS_BUILT_FROM: [&str; 8] = [
    "crates/",
    "vendor/",
    "scenarios/",
    "checks/admission-binary/app.qnt",
    "Cargo.lock",
    "Cargo.toml",
    ".cargo/",
    "rust-toolchain.toml",
];

enum Part {
    Every,
    Only(Vec<String>),
    Skip(Vec<String>),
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

    fn choose_in(&self, tree: &Path, scripts: Vec<PathBuf>) -> Result<Vec<PathBuf>> {
        let Part::TouchedBy(base) = self else {
            return self.choose(scripts);
        };
        let base = git(tree, &["rev-parse", "--verify", &format!("{base}^{{commit}}")])?;
        let head = git(tree, &["rev-parse", "HEAD"])?;
        let changed = git_paths(tree, &["diff", "--name-only", &base, &head])?;
        let everything = starts_otherwise(tree, &base, &head, &changed);
        println!(
            "touched-by {}: {} file(s) changed from it to {}",
            &base[..12],
            changed.len(),
            &head[..12]
        );
        let mut chosen = Vec::new();
        let mut left = 0;
        let mut to_the_background = Vec::new();
        for script in scripts {
            let name = script.file_name().unwrap_or_default().to_string_lossy().to_string();
            match touches(&name, &kept::inputs(tree, &head, &name, &script), &changed, everything) {
                Touched::Background => to_the_background.push(name),
                Touched::Take(why) => {
                    println!("  takes {name}: {why}");
                    chosen.push(script);
                }
                Touched::Not => left += 1,
            }
        }
        println!(
            "touched-by: {} check(s) to run, {left} read nothing the diff touches, and decision 186 leaves {} to the \
             background checks: {}",
            chosen.len(),
            to_the_background.len(),
            to_the_background.join(", ")
        );
        Ok(chosen)
    }

    fn word(&self) -> String {
        match self {
            Part::Every => "every".to_string(),
            Part::Only(names) => format!("only:{}", names.join(",")),
            Part::Skip(names) => format!("skip:{}", names.join(",")),
            Part::TouchedBy(base) => format!("touched-by:{base}"),
        }
    }
}

fn runner(tree: &Path, at: &str) -> Option<String> {
    let main = git(tree, &["show", &format!("{at}:tools/temper-v2/src/main.rs")]).ok()?;
    let from = main.find("pub(crate) const RUNNER")?;
    let to = from + main[from..].find("pub(crate) const INHERITED")?;
    let end = to + main[to..].find("];")?;
    Some(main[from..end].to_string())
}

/// Whether how a check is started or kept changed from `base` to `head`, which every check with a reads line reads.
fn starts_otherwise(tree: &Path, base: &str, head: &str, changed: &[String]) -> bool {
    changed.iter().any(|path| path == "tools/temper-v2/src/kept.rs")
        || runner(tree, base).is_none()
        || runner(tree, base) != runner(tree, head)
}

fn run_part(tree: &Path, stop_at_red: bool, part: &Part) -> Result<Vec<CheckRun>> {
    let stopped = |name: &str| CheckRun {
        name: name.to_string(),
        ok: false,
        secs: 0.0,
        unrun: false,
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
    let commit = tree_is_commit(tree)?
        .then(|| git(tree, &["rev-parse", "HEAD"]))
        .transpose()?;
    fs::remove_file(passed_file(&state_dir(tree)?, commit.as_deref().unwrap_or_default())).ok();
    let mut runs = Vec::new();
    let scripts = part.choose_in(tree, check_scripts(tree)?)?;
    let offline = |script: &PathBuf| {
        let runs = ["--offline", "-- plant", "checks/*"];
        fs::read_to_string(script).is_ok_and(|text| runs.iter().any(|word| text.contains(word)))
    };
    if scripts.iter().any(offline) {
        for unfetched in crates_fetched(tree) {
            println!("  (crates not fetched: {unfetched})");
        }
    }
    let mut last: &[PathBuf] = &[];
    for batch in scripts.chunk_by(|a, b| runs_beside_others(a) && runs_beside_others(b)) {
        let now = tree_hash(tree)?;
        if now != at_start {
            tree_changed(tree, &at_start, &now, last);
            runs.push(stopped(TREE_UNCHANGED));
            return Ok(runs);
        }
        last = batch;
        let done = run_batch(tree, batch, boxed, commit.as_deref(), stop_at_red)?;
        let stop = stop_at_red && done.iter().any(|run| !run.ok);
        runs.extend(done);
        if stop {
            return Ok(runs);
        }
    }
    let now = tree_hash(tree)?;
    if now != at_start {
        tree_changed(tree, &at_start, &now, last);
        runs.push(stopped(TREE_UNCHANGED));
    }
    Ok(runs)
}

/// tree-unchanged's red, with what changed: the checks that ran last, the files that differ between the tree the run
/// began with and this one (both tree objects tree_hash wrote, ignored files included, the top target left out), and
/// `git status --short` and the diff's stat, so the red names the file a check wrote (0006fd7850's gate, 27 Nov).
fn tree_changed(tree: &Path, at_start: &str, now: &str, last: &[PathBuf]) {
    let names: Vec<String> = last
        .iter()
        .filter_map(|script| script.file_name().map(|name| name.to_string_lossy().into_owned()))
        .collect();
    println!(
        "  {TREE_UNCHANGED} ... FAIL: what the last check built or ran changed the tree (after {})",
        if names.is_empty() {
            "no check".to_string()
        } else {
            names.join(", ")
        }
    );
    let said = |title: &str, args: &[&str]| {
        let text = git_raw(tree, args).unwrap_or_else(|why| why);
        let lines: Vec<&str> = text.lines().filter(|line| !line.trim().is_empty()).collect();
        println!("    {title}: {} line(s)", lines.len());
        for line in lines.iter().take(40) {
            println!("      {line}");
        }
    };
    said(
        "changed since the run began",
        &["diff", "--name-status", "--no-renames", at_start, now],
    );
    said("git status --short", &["status", "--short", "--untracked-files=all"]);
    said("git diff --stat", &["diff", "--stat", at_start, now]);
}

fn crates_fetched(tree: &Path) -> Vec<String> {
    let locks = git_paths(tree, &["ls-files", "--", "*Cargo.lock"]).unwrap_or_default();
    let locks: Vec<String> = locks.into_iter().filter(|lock| !lock.starts_with("vendor/")).collect();
    let fetch = |lock: &str, offline: bool| {
        let manifest = tree.join(lock).with_file_name("Cargo.toml");
        let mut command = Command::new("cargo");
        command
            .args(["fetch", "--locked", "-q", "--manifest-path"])
            .arg(&manifest);
        if offline {
            command.arg("--offline");
        }
        command.current_dir(tree).stdin(Stdio::null()).output()
    };
    let unfetched = Mutex::new(Vec::new());
    let per = locks.len().div_ceil(8).max(1);
    thread::scope(|scope| {
        for chunk in locks.chunks(per) {
            let (fetch, unfetched) = (&fetch, &unfetched);
            scope.spawn(move || {
                for lock in chunk {
                    if fetch(lock, true).is_ok_and(|out| out.status.success()) {
                        continue;
                    }
                    let why = match fetch(lock, false) {
                        Ok(out) if out.status.success() => continue,
                        Ok(out) => String::from_utf8_lossy(&out.stderr)
                            .lines()
                            .next()
                            .unwrap_or("")
                            .to_string(),
                        Err(e) => e.to_string(),
                    };
                    unfetched
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .push(format!("{lock}: {why}"));
                }
            });
        }
    });
    let mut unfetched = unfetched.into_inner().unwrap_or_else(|e| e.into_inner());
    unfetched.sort();
    unfetched
}

fn runs_beside_others(script: &Path) -> bool {
    let name = script.file_name().unwrap_or_default().to_string_lossy();
    (*name >= *"20" && *name < *"61") || *name >= *"72"
}

fn starts_first(script: &Path) -> bool {
    let name = script.file_name().unwrap_or_default().to_string_lossy();
    *name >= *"60" && *name < *"61"
}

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

fn passed_at(state: &Path, commit: &str) -> Vec<String> {
    let text = fs::read_to_string(passed_file(state, commit)).unwrap_or_default();
    text.lines().map(str::to_string).collect()
}

const A_SEED_FAILED: [&str; 3] = [" FAILED: ", " CRASHED, which is not red: ", " NOT DETERMINISTIC: "];
const LAST_LINES: usize = 40;

fn what_a_failure_keeps(lines: &[&str]) -> String {
    let last = lines.len().saturating_sub(LAST_LINES);
    let (above, kept) = lines.split_at(last);
    let failed = above
        .iter()
        .filter(|line| A_SEED_FAILED.iter().any(|said| line.contains(said)));
    failed.chain(kept).copied().collect::<Vec<_>>().join("\n")
}

fn run_one_check(tree: &Path, script: &Path, boxed: bool, alone: bool, commit: Option<&str>) -> Result<CheckRun> {
    let file_name = script.file_name().unwrap_or_default().to_string_lossy().to_string();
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
            unrun: false,
        }
    };
    if name != file_name {
        return Ok(refused("its name is not one plain word"));
    }
    if !is_executable(script) {
        return Ok(refused("it is not executable, so it cannot run"));
    }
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
            unrun: false,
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
    let unrun = out.status.code().is_some_and(could_not_run);
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let lines: Vec<&str> = text.lines().collect();
    let mut shown = format!("{} ({secs:.1}s)", if ok { "ok" } else { "FAIL" });
    if unrun {
        let code = out.status.code().unwrap_or_default();
        shown = format!("{shown} could not run: it exited {code}, so it tested nothing");
    }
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
    Ok(CheckRun { name, ok, secs, unrun })
}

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

struct Record {
    commit: String,
    time: u64,
    ok: bool,
    checks: Vec<(String, bool, f64)>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn write_record(state: &Path, file: &str, r: &Record) -> Result<()> {
    fs::write(state.join("results").join(file), record_text(r)).map_err(|e| e.to_string())
}

fn record_text(r: &Record) -> String {
    let mut text = format!("commit={}\ntime={}\nok={}\n", r.commit, r.time, r.ok);
    for (name, ok, secs) in &r.checks {
        text.push_str(&format!("check={name} {} {secs:.1}\n", if *ok { "ok" } else { "FAIL" }));
    }
    text
}

/// A part run's record, in a file of its own, `<commit>.part.<n>`, so that no part run at a commit replaces another's.
fn write_part(state: &Path, commit: &str, record: &Record, word: &str) -> Result<()> {
    let text = format!("{}part={word}\n", record_text(record));
    for n in 1..=100_000_u32 {
        let file = state.join("results").join(format!("{commit}.part.{n}"));
        match fs::OpenOptions::new().write(true).create_new(true).open(&file) {
            Ok(mut new) => return new.write_all(text.as_bytes()).map_err(|e| e.to_string()),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(format!("{}: {e}", file.display())),
        }
    }
    Err(format!("{commit} has too many part records to add one"))
}

fn read_record(path: &Path) -> Option<Record> {
    let text = fs::read_to_string(path).ok()?;
    let mut r = Record {
        commit: String::new(),
        time: 0,
        ok: false,
        checks: Vec::new(),
    };
    for line in text.lines() {
        let (key, value) = line.split_once('=')?;
        match key {
            "commit" => r.commit = value.to_string(),
            "time" => r.time = value.parse().unwrap_or(0),
            "ok" => r.ok = value == "true",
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

#[derive(PartialEq, Eq, Debug)]
enum Touched {
    Background,
    Take(String),
    Not,
}

fn touches(name: &str, inputs: &kept::Inputs, changed: &[String], everything: bool) -> Touched {
    let why = match inputs {
        kept::Inputs::NoLine if name == "60-dst" => match changed
            .iter()
            .find(|file| SCENARIOS_BUILT_FROM.iter().any(|from| file.starts_with(from)))
        {
            Some(file) => Some(format!("the scenarios binary is built from {file}")),
            None => return Touched::Background,
        },
        kept::Inputs::NoLine | kept::Inputs::Unnamed if background_only(name) => return Touched::Background,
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

/// Whether a check's answer from before `changed` is stale, by what `touches` reads of it: a check with no reads line
/// is stale after any change, and 60-dst after a change to what the scenarios binary is built from, to itself, to the
/// tool it runs, or to how a check is started or kept.
fn stale_by(name: &str, inputs: &kept::Inputs, changed: &[String], everything: bool) -> bool {
    if changed.is_empty() {
        return false;
    }
    let own = format!("checks/{name}");
    let runs_it = |file: &String| *file == own || file.starts_with("tools/temper-v2/");
    match touches(name, inputs, changed, everything) {
        Touched::Take(_) => true,
        Touched::Not => false,
        Touched::Background if name == "60-dst" && matches!(inputs, kept::Inputs::NoLine) => {
            everything || changed.iter().any(runs_it)
        }
        Touched::Background => true,
    }
}

const BACKGROUND_ONLY: &str = include_str!("background-only.txt");

fn background_only(name: &str) -> bool {
    let globs = BACKGROUND_ONLY
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'));
    globs.into_iter().any(|glob| fits(glob, name))
}

fn fits(glob: &str, name: &str) -> bool {
    match glob.split_once('*') {
        None => glob == name,
        Some((head, rest)) => {
            let tail = name.strip_prefix(head);
            tail.is_some_and(|tail| (0..=tail.len()).any(|at| tail.is_char_boundary(at) && fits(rest, &tail[at..])))
        }
    }
}

pub fn touched_cases() -> (usize, Vec<String>) {
    let paths = || kept::Inputs::Paths(vec!["crates/a".to_string()]);
    let (take, not, background) = (Some(true), Some(false), None);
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
        ("60-dst", kept::Inputs::NoLine, "docs/x.md", true, background),
        (
            "61-no-unrun-code",
            kept::Inputs::NoLine,
            "crates/x/src/lib.rs",
            true,
            background,
        ),
        ("10-build", paths(), "crates/a/src/lib.rs", false, take),
        ("10-build", paths(), "crates/b/src/lib.rs", false, not),
    ];
    let mut broken = vec![];
    for (name, inputs, file, everything, taken) in &cases {
        let touched = touches(name, inputs, &[(*file).to_string()], *everything);
        let said = match touched {
            Touched::Background => None,
            Touched::Take(_) => Some(true),
            Touched::Not => Some(false),
        };
        if said != *taken {
            broken.push(format!(
                "touched-by: {name} on a diff of {file} is {touched:?}, not {taken:?}"
            ));
        }
    }
    let to_the_background = [
        ("47-sim-runs-production", false),
        ("49-module-proofs", false),
        ("43-proof-gate-says-no", false),
        ("49-lean-checker", false),
        ("78-proof-on-host-calls-and-the-link", false),
        ("47-determinism", true),
        ("49-lean-translation", true),
        ("74-proof-on-host", true),
        ("60-dst", true),
        ("44-serve-sheet", true),
        ("49-lean-sheet", false),
        ("49-leaner", false),
        ("45-assertion-backends", false),
    ];
    for (name, left) in to_the_background {
        if background_only(name) != left {
            broken.push(format!(
                "touched-by: {name} left to the background checks: {left}, and is not"
            ));
        }
    }
    (cases.len() + to_the_background.len(), broken)
}

/// The one exit code a check gives when it could not run, and that `check` gives when every check that failed could
/// not run: a caller reads it as UNRUN, never as a pass or as a finding (focus, Forum a Forum post, 27 Nov).
const UNRUN_EXIT: i32 = 2;

/// A check's exit code that says it tested nothing: UNRUN_EXIT, or the shell's 126 and 127, a command it runs that is not
/// there or not executable (a `set -e` script missing git, cargo, python3 or flock ends so, with no word of its own).
fn could_not_run(code: i32) -> bool {
    matches!(code, UNRUN_EXIT | 126 | 127)
}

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
        checks: runs.iter().map(|r| (r.name.clone(), r.ok, r.secs)).collect(),
    };
    if matches!(part, Part::Every) {
        if !dirty {
            write_record(&state, &format!("{commit}.check"), &record)?;
        }
        println!("{}", if ok { "all checks pass" } else { "checks failed" });
        return unrun_or(ok, &runs);
    }
    if !dirty {
        write_part(&state, &commit, &record, &part.word())?;
    }
    println!(
        "part of the checks, {}: {}",
        part.word(),
        if ok { "none failed" } else { "some failed" }
    );
    unrun_or(ok, &runs)
}

/// `check`'s own answer: exit 2 (UNRUN_EXIT, through `Err`) when every check that failed could not run, so that a
/// caller running one check reads that check's own code; any finding among them makes it a plain failure.
fn unrun_or(ok: bool, runs: &[CheckRun]) -> Result<bool> {
    let failed: Vec<&CheckRun> = runs.iter().filter(|run| !run.ok).collect();
    if !failed.is_empty() && failed.iter().all(|run| run.unrun) {
        let names: Vec<&str> = failed.iter().map(|run| run.name.as_str()).collect();
        return Err(format!("could not run, so tested nothing: {}", names.join(", ")));
    }
    Ok(ok)
}

fn main_tip(root: &Path) -> Option<String> {
    let at = |name: &str| git_opt(root, &["rev-parse", "--verify", "--quiet", name]);
    match (at("refs/heads/main"), at("refs/remotes/origin/main")) {
        (Some(here), Some(there)) if is_ancestor(root, &here, &there) => Some(there),
        (here, there) => here.or(there),
    }
}

fn status_cmd(args: &[String]) -> Result<bool> {
    let mut json = false;
    let mut results = None;
    let mut flags = args.iter();
    while let Some(arg) = flags.next() {
        match arg.as_str() {
            "--json" => json = true,
            "--results" => results = Some(PathBuf::from(flags.next().ok_or("--results needs a directory")?)),
            other => return Err(format!("status takes --json and --results <dir>, not {other}")),
        }
    }
    if let Some(dir) = results.as_ref().filter(|dir| !dir.is_dir()) {
        return Err(format!("--results {}: no such directory", dir.display()));
    }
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
    let promises = ledger::compute(&root, &state, results.as_deref(), &main)?;
    if json {
        println!(
            "{{\"main\":{},\"sync\":{},{}}}",
            quote(&main),
            quote(sync),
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
    println!("recent pushes:");
    println!(
        "{}",
        git(&root, &["log", "--first-parent", "-10", "--format=  %h %s", &main])?
    );
    Ok(true)
}
