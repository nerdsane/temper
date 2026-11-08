//! `temper-v2`: the build's check runner, and the only way main moves.
//!
//! - `check`: run every executable in `checks/`, each in its own memory-limited scope.
//! - `land <branch>`: rebase the branch on main in a fresh worktree, run `check` there,
//!   and only if every check passes, push it and move main.
//! - `status`: the promise ledger, what landed, what is open, and each one's last check result.
//! - `dst`, `plant`, and the structure checks: see their modules.
//!
//! Results live in the repository's git directory (`temper-v2/results/<commit>`, `dst/<commit>`
//! and `plants/<commit>`), shared by every worktree and never committed.

mod dst;
mod json;
mod ledger;
mod plant;
mod source;
mod structure;

use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

type Result<T> = std::result::Result<T, String>;

const USAGE: &str = "\
usage: temper-v2 <command>

  check                      run every check in checks/ on this tree
  land <branch> [--approved <text>]
                             rebase <branch> on main, run every check, and move main if all pass
  status [--json]            the promise ledger, what landed, what is open, each last check result
  dst <scenario|all> [--seeds N] [--seed S] [--twice]
                             run DST and print each trace hash; --twice checks each seed repeats
  plant <ID|all|touched>     apply each planted bug in a throwaway worktree; its check must fail
  core-build                 the core is no_std, with no features or outside dependencies
  crate-graph                the crate-graph rules, from cargo metadata and the sources
  no-escapes                 kernel crates hold no lint suppressions or trust escapes
  ledger-check               the ID list, covers lines, plants and RED.md files agree
  ids [SPEC.md]              print the IDs in SPEC's headings, to regenerate promises/ids.txt

A change to a protected path (checks/, tools/, AGENTS.md, .claude/, rust-toolchain.toml,
promises/, an existing model, scenario or plant, or the external dependency set) lands only
with --approved, carrying Sesh's words and where they were said.
";

/// Paths whose every change needs Sesh's approval (D56).
const PROTECTED: &[&str] = &[
    "checks/",
    "tools/",
    "AGENTS.md",
    ".claude/",
    "rust-toolchain.toml",
    "promises/",
];
/// Paths where adding is free but changing or deleting needs approval (D56).
const PROTECTED_IF_CHANGED: &[&str] = &["models/", "scenarios/", "plants/"];
/// Set inside a memory-limited scope, so nested commands don't start another.
const IN_BOX: &str = "TEMPER_V2_IN_BOX";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let rest = args.get(1..).unwrap_or(&[]);
    let outcome = match args.first().map(String::as_str) {
        Some("check") => check_cmd(),
        Some("land") => land_cmd(rest),
        Some("status") => status_cmd(rest),
        Some("dst") => dst::dst_cmd(rest),
        Some("plant") => plant::plant_cmd(rest),
        Some("core-build") => structure::core_build_cmd(),
        Some("crate-graph") => structure::crate_graph_cmd(),
        Some("no-escapes") => structure::no_escapes_cmd(),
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
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn git_opt(dir: &Path, args: &[&str]) -> Option<String> {
    git(dir, args).ok().filter(|s| !s.is_empty())
}

fn repo_root() -> Result<PathBuf> {
    let cwd = env::current_dir().map_err(|e| e.to_string())?;
    git(&cwd, &["rev-parse", "--show-toplevel"]).map(PathBuf::from)
}

/// The git directory every worktree shares; results and the landing lock live here.
fn state_dir(root: &Path) -> Result<PathBuf> {
    let common = PathBuf::from(git(root, &["rev-parse", "--path-format=absolute", "--git-common-dir"])?);
    let dir = common.join("temper-v2");
    fs::create_dir_all(dir.join("results")).map_err(|e| e.to_string())?;
    Ok(dir)
}

fn is_ancestor(dir: &Path, a: &str, b: &str) -> bool {
    git(dir, &["merge-base", "--is-ancestor", a, b]).is_ok()
}

// ---- checks ----

struct CheckRun {
    name: String,
    ok: bool,
    secs: f64,
}

fn check_scripts(tree: &Path) -> Result<Vec<PathBuf>> {
    let dir = tree.join("checks");
    let mut scripts: Vec<PathBuf> = fs::read_dir(&dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|p| is_executable(p))
        .collect();
    scripts.sort();
    if scripts.is_empty() {
        return Err(format!("no executable checks in {}", dir.display()));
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
/// desktop app (N20). What runs in it finds IN_BOX set, and at most four cargo jobs.
fn scope_command() -> Command {
    let mem = env::var("TEMPER_V2_MEM").unwrap_or_else(|_| "16G".to_string());
    let mut c = Command::new("systemd-run");
    c.args(["--user", "--scope", "--quiet", "--collect"])
        .arg(format!("--property=MemoryMax={mem}"))
        .arg("--property=MemorySwapMax=0")
        .arg("--")
        .env(IN_BOX, "1");
    if env::var_os("CARGO_BUILD_JOBS").is_none() {
        c.env("CARGO_BUILD_JOBS", "4");
    }
    c
}

/// Runs one check in its own scope. Without systemd it runs unboxed.
fn run_boxed(tree: &Path, script: &Path, boxed: bool) -> io::Result<std::process::Output> {
    let mut cmd = if boxed {
        let mut c = scope_command();
        c.arg(script);
        c
    } else {
        Command::new(script)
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

fn run_checks(tree: &Path) -> Result<Vec<CheckRun>> {
    let boxed = systemd_scopes_work();
    if !boxed {
        println!("  (systemd scopes unavailable: checks run without a memory limit)");
    }
    let mut runs = Vec::new();
    for script in check_scripts(tree)? {
        let name = script.file_name().unwrap_or_default().to_string_lossy().to_string();
        print!("  {name} ... ");
        io::stdout().flush().ok();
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
        runs.push(CheckRun { name, ok, secs });
    }
    Ok(runs)
}

// ---- results ----

struct Record {
    commit: String,
    branch: String,
    branch_tip: String,
    time: u64,
    ok: bool,
    landed: bool,
    approved: String,
    checks: Vec<(String, bool, f64)>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn write_record(state: &Path, r: &Record) -> Result<()> {
    let mut text = format!(
        "commit={}\nbranch={}\nbranch_tip={}\ntime={}\nok={}\nlanded={}\napproved={}\n",
        r.commit,
        r.branch,
        r.branch_tip,
        r.time,
        r.ok,
        r.landed,
        r.approved.replace('\n', " ")
    );
    for (name, ok, secs) in &r.checks {
        text.push_str(&format!("check={name} {} {secs:.1}\n", if *ok { "ok" } else { "FAIL" }));
    }
    fs::write(state.join("results").join(&r.commit), text).map_err(|e| e.to_string())
}

fn read_record(path: &Path) -> Option<Record> {
    let text = fs::read_to_string(path).ok()?;
    let mut r = Record {
        commit: String::new(),
        branch: String::new(),
        branch_tip: String::new(),
        time: 0,
        ok: false,
        landed: false,
        approved: String::new(),
        checks: Vec::new(),
    };
    for line in text.lines() {
        let (key, value) = line.split_once('=')?;
        match key {
            "commit" => r.commit = value.to_string(),
            "branch" => r.branch = value.to_string(),
            "branch_tip" => r.branch_tip = value.to_string(),
            "time" => r.time = value.parse().unwrap_or(0),
            "ok" => r.ok = value == "true",
            "landed" => r.landed = value == "true",
            "approved" => r.approved = value.to_string(),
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
    let dirty = !git(&root, &["status", "--porcelain"])?.is_empty();
    println!(
        "check {}{}",
        &commit[..12],
        if dirty { " (with uncommitted changes)" } else { "" }
    );
    let runs = run_checks(&root)?;
    let ok = runs.iter().all(|r| r.ok);
    if !dirty {
        let branch = git_opt(&root, &["symbolic-ref", "--short", "HEAD"]).unwrap_or_default();
        write_record(
            &state,
            &Record {
                commit: commit.clone(),
                branch,
                branch_tip: commit,
                time: now(),
                ok,
                landed: false,
                approved: String::new(),
                checks: runs.iter().map(|r| (r.name.clone(), r.ok, r.secs)).collect(),
            },
        )?;
    }
    println!("{}", if ok { "all checks pass" } else { "checks failed" });
    Ok(ok)
}

/// Holds the landing lock for as long as it lives, so one landing runs at a time.
struct Lock(PathBuf);

impl Lock {
    fn take(state: &Path) -> Result<Lock> {
        let path = state.join("land.lock");
        match fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut f) => {
                writeln!(f, "{}", std::process::id()).ok();
                Ok(Lock(path))
            }
            Err(_) => Err(format!(
                "another landing holds {} (pid {}); if that process is gone, delete the file",
                path.display(),
                fs::read_to_string(&path).unwrap_or_default().trim()
            )),
        }
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        fs::remove_file(&self.0).ok();
    }
}

/// Removes the landing worktree however `land` ends.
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

fn protected_changes(dir: &Path, from: &str, to: &str) -> Result<Vec<String>> {
    let mut hits = Vec::new();
    let range = format!("{from}..{to}");
    for line in git(dir, &["diff", "--name-status", "--no-renames", &range])?.lines() {
        let (status, path) = line.split_once('\t').unwrap_or(("", line));
        let always = PROTECTED.iter().any(|p| path.starts_with(p));
        let changed = status != "A" && PROTECTED_IF_CHANGED.iter().any(|p| path.starts_with(p));
        if always || changed {
            hits.push(format!("{status} {path}"));
        }
    }
    // A change to the external dependency set shows as an added or removed `source =` line.
    let lock_diff = git(dir, &["diff", "--unified=0", &range, "--", "Cargo.lock"])?;
    if lock_diff
        .lines()
        .any(|l| l.starts_with("+source = ") || l.starts_with("-source = "))
    {
        hits.push("Cargo.lock: the external dependency set changed".to_string());
    }
    Ok(hits)
}

fn land_cmd(args: &[String]) -> Result<bool> {
    let mut branch = None;
    let mut approved = String::new();
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--approved" {
            approved = args.get(i + 1).cloned().ok_or("--approved needs Sesh's words")?;
            i += 2;
        } else {
            branch = Some(args[i].clone());
            i += 1;
        }
    }
    let branch = branch.ok_or("land needs a branch name")?;
    let root = repo_root()?;
    let state = state_dir(&root)?;
    let _lock = Lock::take(&state)?;

    // Main moves only through land: a main on GitHub that land did not push is a stop.
    git(&root, &["fetch", "--quiet", "origin"]).ok();
    let main = git_opt(&root, &["rev-parse", "--verify", "--quiet", "refs/heads/main"]);
    let origin = git_opt(&root, &["rev-parse", "--verify", "--quiet", "refs/remotes/origin/main"]);
    if let (Some(m), Some(o)) = (&main, &origin)
        && m != o
        && !is_ancestor(&root, o, m)
    {
        return Err(format!(
            "origin/main ({}) moved outside land; look at it before landing anything",
            &o[..12]
        ));
    }
    let main = main.ok_or("there is no main branch yet")?;
    let primary_on_main = git_opt(&root, &["symbolic-ref", "--short", "HEAD"]).as_deref() == Some("main");
    if primary_on_main && !git(&root, &["status", "--porcelain"])?.is_empty() {
        return Err("this checkout is on main with uncommitted changes".to_string());
    }

    let tip = git(&root, &["rev-parse", "--verify", &format!("refs/heads/{branch}")])?;
    let wt = Worktree {
        root: &root,
        path: state.join("land-worktree"),
    };
    let wt_path = wt.path.to_string_lossy().to_string();
    git(&root, &["worktree", "remove", "--force", &wt_path]).ok();
    git(&root, &["worktree", "add", "--quiet", "--detach", &wt_path, &tip])?;
    if git(&wt.path, &["rebase", "--quiet", &main]).is_err() {
        git(&wt.path, &["rebase", "--abort"]).ok();
        println!("{branch} does not rebase cleanly on main; rebase it and land again");
        return Ok(false);
    }
    let new = git(&wt.path, &["rev-parse", "HEAD"])?;
    if new == main {
        println!("{branch} has nothing that is not already on main");
        return Ok(true);
    }
    ledger::record_rebase(&root, &main, &tip, &new)?;

    let protected = protected_changes(&wt.path, &main, &new)?;
    if !protected.is_empty() {
        println!("protected changes:\n  {}", protected.join("\n  "));
        if approved.is_empty() {
            println!("these need Sesh's approval: land again with --approved \"<Sesh's words, and where>\"");
            return Ok(false);
        }
        println!("approved: {approved}");
    }

    println!("land {branch} ({} on {})", &new[..12], &main[..12]);
    let runs = run_checks(&wt.path)?;
    let ok = runs.iter().all(|r| r.ok);
    let mut record = Record {
        commit: new.clone(),
        branch: branch.clone(),
        branch_tip: tip.clone(),
        time: now(),
        ok,
        landed: false,
        approved,
        checks: runs.iter().map(|r| (r.name.clone(), r.ok, r.secs)).collect(),
    };
    if !ok {
        write_record(&state, &record)?;
        println!("not landed: checks failed");
        return Ok(false);
    }

    // Push first: if GitHub's main moved meanwhile, nothing changes here.
    git(&root, &["push", "--quiet", "origin", &format!("{new}:refs/heads/main")])?;
    if primary_on_main {
        git(&root, &["merge", "--quiet", "--ff-only", &new])?;
    } else {
        git(&root, &["update-ref", "refs/heads/main", &new, &main])?;
    }
    if git(&root, &["update-ref", &format!("refs/heads/{branch}"), &new, &tip]).is_err() {
        println!("note: {branch} could not be moved to the landed commit");
    }
    record.landed = true;
    write_record(&state, &record)?;
    println!("landed {branch} as {} and pushed main", &new[..12]);
    Ok(true)
}

fn status_cmd(args: &[String]) -> Result<bool> {
    let json = args.iter().any(|a| a == "--json");
    let root = repo_root()?;
    let state = state_dir(&root)?;
    let records = all_records(&state);
    let main = git_opt(&root, &["rev-parse", "--verify", "--quiet", "refs/heads/main"]).unwrap_or_default();
    let promises = ledger::compute(&root, &state, &main)?;
    let origin = git_opt(&root, &["rev-parse", "--verify", "--quiet", "refs/remotes/origin/main"]).unwrap_or_default();
    let sync = if main.is_empty() {
        "no main yet"
    } else if main == origin {
        "in sync with origin"
    } else if !origin.is_empty() && is_ancestor(&root, &origin, &main) {
        "ahead of origin"
    } else {
        "origin/main moved outside land"
    };
    let verdict = |commit: &str| -> String {
        match records.iter().rev().find(|r| r.commit == commit) {
            Some(r) if r.ok => "pass".to_string(),
            Some(r) => {
                let failed: Vec<&str> = r.checks.iter().filter(|c| !c.1).map(|c| c.0.as_str()).collect();
                format!("fail: {}", failed.join(", "))
            }
            None => "not checked".to_string(),
        }
    };
    let mut branches = Vec::new();
    for line in git(
        &root,
        &["for-each-ref", "--format=%(refname:short) %(objectname)", "refs/heads"],
    )?
    .lines()
    {
        let Some((name, sha)) = line.split_once(' ') else {
            continue;
        };
        if name == "main" {
            continue;
        }
        let state = if !main.is_empty() && is_ancestor(&root, sha, &main) {
            "landed".to_string()
        } else if records.iter().any(|r| r.landed && r.branch_tip == sha) {
            "landed (rebased)".to_string()
        } else {
            verdict(sha)
        };
        branches.push((name.to_string(), sha.to_string(), state));
    }
    let landed: Vec<&Record> = records.iter().filter(|r| r.landed).collect();

    if json {
        let esc = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
        let items: Vec<String> = branches
            .iter()
            .map(|(n, s, st)| {
                format!(
                    "{{\"branch\":\"{}\",\"commit\":\"{}\",\"state\":\"{}\"}}",
                    esc(n),
                    s,
                    esc(st)
                )
            })
            .collect();
        let lands: Vec<String> = landed
            .iter()
            .map(|r| {
                format!(
                    "{{\"branch\":\"{}\",\"commit\":\"{}\",\"time\":{},\"approved\":\"{}\"}}",
                    esc(&r.branch),
                    r.commit,
                    r.time,
                    esc(&r.approved)
                )
            })
            .collect();
        println!(
            "{{\"main\":\"{main}\",\"sync\":\"{sync}\",\"main_check\":\"{}\",\"branches\":[{}],\"landed\":[{}],{}}}",
            esc(&verdict(&main)),
            items.join(","),
            lands.join(","),
            promises.json()
        );
        return Ok(true);
    }
    promises.print();
    if main.is_empty() {
        println!("main: none yet");
    } else {
        let subject = git(&root, &["log", "-1", "--format=%s", &main])?;
        println!(
            "main {} {subject}\n  {sync}; last check: {}",
            &main[..12],
            verdict(&main)
        );
    }
    println!("open branches:");
    for (name, sha, st) in branches.iter().filter(|b| !b.2.starts_with("landed")) {
        println!("  {name} {} {st}", &sha[..12]);
    }
    println!("recent landings:");
    for r in landed.iter().rev().take(10) {
        let approved = if r.approved.is_empty() {
            String::new()
        } else {
            format!(" (approved: {})", r.approved)
        };
        println!("  {} {}{approved}", &r.commit[..12], r.branch);
    }
    Ok(true)
}
