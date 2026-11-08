//! `temper-v2 gate --watch`: the whole `check` on main's tip, one run at a time, in a checkout of its own
//! whose build output stays between runs. A row counts only at a green gate. On a red one, this names the
//! push that broke it, says so in a line starting `GATE RED`, and the line stays stopped until what
//! failed passes on main: `push` reads the same state.

use std::env;
use std::fs;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use crate::{
    CheckRun, Record, Result, STOP_AT_RED, clean_env, git, git_opt, git_paths, main_tip, now, read_record, repo_root,
    run_checks, state_dir, write_record,
};

/// How often to look at main when there is nothing new on it.
const LOOK_SECS: u64 = 15;
/// The tool's tree this watcher was built from. A push that changes the tool restarts it, as the tool
/// of the tip it watches.
const BUILT_FROM: &str = "TEMPER_V2_GATE_TOOL";
const TOOL: &str = "tools/temper-v2";

/// What failed, as far as it can be run alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failed {
    Script(String),
    Scenario(String, u64),
    Plant(String),
}

impl Failed {
    /// The first thing this check says failed. A check that names nothing is itself what failed.
    fn from_run(run: &CheckRun) -> Failed {
        for line in run.said.lines() {
            let words: Vec<&str> = line.split(' ').collect();
            match words[..] {
                [scenario, "seed", seed, ..]
                    if line.contains(" FAILED: ") || line.contains(" CRASHED") || line.contains(" NOT DETERMINISTIC") =>
                {
                    if let Ok(seed) = seed.parse() {
                        return Failed::Scenario(scenario.to_string(), seed);
                    }
                }
                [plant, "missed" | "error", "by", ..] => {
                    return Failed::Plant(plant.trim_end_matches(':').to_string());
                }
                _ => {}
            }
        }
        Failed::Script(run.name.clone())
    }

    fn name(&self) -> String {
        match self {
            Failed::Script(name) | Failed::Plant(name) => name.clone(),
            Failed::Scenario(name, seed) => format!("{name} seed {seed}"),
        }
    }

    /// Whether it passes in this tree. A plant or a scenario this tree has not got yet passes.
    pub fn passes(&self, tree: &Path) -> Result<bool> {
        let tool = |args: &[&str]| -> Result<bool> {
            let mut command = Command::new("cargo");
            clean_env(&mut command)
                .args(["run", "-q", "--locked", "-p", "temper-v2", "--"])
                .args(args)
                .current_dir(tree);
            let out = command.output().map_err(|e| e.to_string())?;
            let said = String::from_utf8_lossy(&out.stderr);
            Ok(out.status.success() || said.contains("does not list the scenario"))
        };
        match self {
            Failed::Script(name) => {
                let script = tree.join("checks").join(name);
                if !script.exists() {
                    return Ok(true);
                }
                let mut command = Command::new(script);
                clean_env(&mut command).current_dir(tree);
                Ok(command.output().map_err(|e| e.to_string())?.status.success())
            }
            Failed::Scenario(name, seed) => tool(&["dst", name, "--seed", &seed.to_string(), "--twice"]),
            Failed::Plant(key) => tool(&["plant", key]),
        }
    }
}

/// The line stopped: what failed, and the push that broke it.
pub struct Red {
    pub at: String,
    pub check: String,
    pub failed: Failed,
    pub culprit: String,
    pub subject: String,
    /// What the breaking push changed, and what failed lives in: a fix touches one of these.
    pub area: Vec<String>,
}

impl Red {
    fn path(state: &Path) -> PathBuf {
        state.join("gate-red")
    }

    pub fn read(state: &Path) -> Option<Red> {
        let text = fs::read_to_string(Red::path(state)).ok()?;
        let mut lines = text.lines();
        let mut next = || lines.next().map(str::to_string);
        let (at, check, kind, name, seed, culprit, subject) =
            (next()?, next()?, next()?, next()?, next()?, next()?, next()?);
        let failed = match kind.as_str() {
            "scenario" => Failed::Scenario(name, seed.parse().ok()?),
            "plant" => Failed::Plant(name),
            _ => Failed::Script(name),
        };
        Some(Red {
            at,
            check,
            failed,
            culprit,
            subject,
            area: lines.map(str::to_string).collect(),
        })
    }

    fn write(&self, state: &Path) -> Result<()> {
        let (kind, name, seed) = match &self.failed {
            Failed::Script(name) => ("script", name.clone(), 0),
            Failed::Scenario(name, seed) => ("scenario", name.clone(), *seed),
            Failed::Plant(key) => ("plant", key.clone(), 0),
        };
        let text = format!(
            "{}\n{}\n{kind}\n{name}\n{seed}\n{}\n{}\n{}\n",
            self.at,
            self.check,
            self.culprit,
            self.subject,
            self.area.join("\n")
        );
        fs::write(Red::path(state), text).map_err(|e| e.to_string())
    }

    pub fn line(&self) -> String {
        format!(
            "GATE RED at {}: {} {} failed, broken by {} \"{}\"",
            short(&self.at),
            self.check,
            self.failed.name(),
            short(&self.culprit),
            self.subject
        )
    }

    /// A fix touches a file the breaking push changed, or what failed.
    pub fn is_touched_by(&self, changed: &[String]) -> bool {
        changed.iter().any(|path| self.area.contains(path))
    }
}

fn short(commit: &str) -> &str {
    commit.get(..12).unwrap_or(commit)
}

fn gate_record(state: &Path, commit: &str) -> Option<Record> {
    read_record(&state.join("results").join(commit)).filter(|record| record.gate)
}

/// The last commit on main's line of pushes with a green gate.
pub fn last_green(root: &Path, state: &Path, main: &str) -> Option<String> {
    if main.is_empty() {
        return None;
    }
    let line = git(root, &["rev-list", "--first-parent", main]).ok()?;
    let found = line.lines().find(|commit| gate_record(state, commit).is_some_and(|r| r.ok));
    found.map(str::to_string)
}

/// The push that broke what failed: the first on main's line after the last green one with it failing.
fn culprit(tree: &Path, green: Option<&str>, tip: &str, failed: &Failed) -> Result<String> {
    let Some(green) = green else {
        return Ok(tip.to_string());
    };
    let range = format!("{green}..{tip}");
    let line: Vec<String> = git(tree, &["rev-list", "--first-parent", "--reverse", &range])?
        .lines()
        .map(str::to_string)
        .collect();
    // The first one failing lies in (low, high], and the tip is known to fail.
    let (mut low, mut high) = (0, line.len());
    while low + 1 < high {
        let middle = usize::midpoint(low, high);
        checkout(tree, &line[middle - 1])?;
        if failed.passes(tree)? {
            low = middle;
        } else {
            high = middle;
        }
    }
    line.get(high - 1).cloned().ok_or_else(|| "nothing between the green gate and the tip".to_string())
}

fn checkout(tree: &Path, commit: &str) -> Result<()> {
    git(tree, &["reset", "--quiet", "--hard"])?;
    git(tree, &["clean", "--quiet", "-fdx", "-e", "/target"])?;
    git(tree, &["checkout", "--quiet", "--detach", commit])?;
    Ok(())
}

/// One run of the whole check, at this commit.
fn one_run(root: &Path, tree: &Path, state: &Path, tip: &str) -> Result<()> {
    let start = Instant::now();
    checkout(tree, tip)?;
    // While the line is stopped, what stopped it goes first.
    if let Some(red) = &Red::read(state) {
        if !red.failed.passes(tree)? {
            println!("{} (still, at {})", red.line(), short(tip));
            return Ok(());
        }
        fs::remove_file(Red::path(state)).ok();
        println!("the line is open again: {} passes at {}", red.failed.name(), short(tip));
    }
    let runs = run_checks(tree, true)?;
    let ok = runs.iter().all(|run| run.ok);
    let secs = start.elapsed().as_secs();
    write_record(
        state,
        tip,
        &Record {
            commit: tip.to_string(),
            time: now(),
            ok,
            gate: true,
            checks: runs.iter().map(|r| (r.name.clone(), r.ok, r.secs)).collect(),
        },
    )?;
    if ok {
        println!("GATE GREEN at {} in {secs}s", short(tip));
        return Ok(());
    }
    let failing = runs.iter().find(|run| !run.ok).ok_or("a red run with nothing red")?;
    let failed = Failed::from_run(failing);
    let green = last_green(root, state, tip);
    let culprit = culprit(tree, green.as_deref(), tip, &failed)?;
    let subject = git(tree, &["log", "-1", "--format=%s", &culprit])?;
    let parent = git_opt(tree, &["rev-parse", "--verify", "--quiet", &format!("{culprit}^")]);
    let mut area = match parent {
        Some(parent) => git_paths(tree, &["diff", "--name-only", "--no-renames", &parent, &culprit])?,
        None => Vec::new(),
    };
    area.extend(checked_file(tree, tip, &failed));
    let red = Red {
        at: tip.to_string(),
        check: failing.name.clone(),
        failed,
        culprit,
        subject,
        area,
    };
    red.write(state)?;
    println!("{} ({secs}s)", red.line());
    Ok(())
}

/// The file of what failed, on this commit.
fn checked_file(tree: &Path, tip: &str, failed: &Failed) -> Vec<String> {
    match failed {
        Failed::Script(name) => vec![format!("checks/{name}")],
        Failed::Plant(key) => vec![format!("plants/{key}.patch")],
        Failed::Scenario(name, _) => {
            let found = git_paths(tree, &["grep", "--name-only", "-F", name, tip, "--", "scenarios"]);
            let prefix = format!("{tip}:");
            let file_of = |path: &String| path.strip_prefix(&prefix).unwrap_or(path).to_string();
            found.unwrap_or_default().iter().map(file_of).collect()
        }
    }
}

/// The tool of the tip takes over from the one that is running, when they differ.
fn restart_if_stale(tree: &Path, tip: &str) -> Result<()> {
    let tool_at_tip = git(tree, &["rev-parse", &format!("{tip}:{TOOL}")])?;
    if env::var(BUILT_FROM).is_ok_and(|built| built == tool_at_tip) {
        return Ok(());
    }
    checkout(tree, tip)?;
    let mut build = Command::new("cargo");
    clean_env(&mut build)
        .args(["build", "-q", "--locked", "-p", "temper-v2"])
        .current_dir(tree);
    if !build.status().map_err(|e| e.to_string())?.success() {
        // A tool that doesn't build is for the run to find.
        return Ok(());
    }
    println!("the tool changed: restarting as the tool of {}", short(tip));
    let error = Command::new(tree.join("target/debug/temper-v2"))
        .args(["gate", "--watch"])
        .env(BUILT_FROM, &tool_at_tip)
        .env(STOP_AT_RED, "1")
        .current_dir(tree)
        .exec();
    Err(format!("restarting the gate: {error}"))
}

pub fn gate_cmd(args: &[String]) -> Result<bool> {
    if args != ["--watch"] {
        return Err("usage: temper-v2 gate --watch".to_string());
    }
    let root = repo_root()?;
    let state = state_dir(&root)?;
    let tree = state.join("gate-tree");
    if !tree.exists() {
        let path = tree.to_string_lossy().to_string();
        git(&root, &["worktree", "add", "--quiet", "--detach", &path, "HEAD"])?;
    }
    let mut last: Option<String> = None;
    loop {
        git(&root, &["fetch", "--quiet", "origin", "+refs/heads/main:refs/remotes/origin/main"]).ok();
        let tip = main_tip(&root).ok_or("there is no main yet")?;
        let done = gate_record(&state, &tip).is_some();
        if last.as_deref() == Some(tip.as_str()) || (done && Red::read(&state).is_none()) {
            thread::sleep(Duration::from_secs(LOOK_SECS));
            continue;
        }
        restart_if_stale(&tree, &tip)?;
        println!("gate: {} at {}", short(&tip), now());
        one_run(&root, &tree, &state, &tip)?;
        last = Some(tip);
    }
}
