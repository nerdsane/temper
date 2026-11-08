//! `temper-v2 gate --watch`: the whole `check` on main's tip, one run at a time, in a checkout of its own
//! whose build output stays between runs. A row counts only at a green gate. A red one names the push
//! that broke it in a line starting `GATE RED`, and the line stays stopped until what failed passes
//! on main: `push` reads the same state.

use std::env;
use std::fs;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use crate::{
    CheckRun, Record, Result, STOP_AT_RED, clean_env, git, git_paths, main_tip, now, read_record, repo_root,
    run_checks, state_dir, write_record,
};

/// How often to look at main when there is nothing new on it.
const LOOK_SECS: u64 = 15;
/// The tool's tree this watcher runs as. A push that changes it restarts the watcher as the tip's tool.
const RUNS_AS: &str = "TEMPER_V2_GATE_TOOL";

/// What failed, as what runs it alone: a script, or a command of this tool.
fn what_failed(run: &CheckRun) -> Vec<String> {
    let plain = |words: &[&str]| words.iter().map(|word| word.to_string()).collect();
    for line in run.said.lines() {
        let words: Vec<&str> = line.split(' ').collect();
        match words[..] {
            [scenario, "seed", seed, ..]
                if [" FAILED: ", " CRASHED", " NOT DETERMINISTIC"]
                    .iter()
                    .any(|said| line.contains(said)) =>
            {
                return plain(&["dst", scenario, "--seed", seed, "--twice"]);
            }
            [plant, "missed" | "error", "by", ..] => return plain(&["plant", plant.trim_end_matches(':')]),
            _ => {}
        }
    }
    vec![format!("checks/{}", run.name)]
}

/// Does what failed pass in this tree? What this tree has not got yet passes.
pub fn passes(item: &[String], tree: &Path) -> Result<bool> {
    let mut command = match item.first().map(|word| tree.join(word)) {
        Some(script) if item.len() == 1 && script.exists() => Command::new(script),
        Some(_) if item.len() == 1 => return Ok(true),
        _ => {
            let mut tool = Command::new("cargo");
            tool.args(["run", "-q", "--locked", "-p", "temper-v2", "--"]).args(item);
            tool
        }
    };
    let out = clean_env(&mut command)
        .current_dir(tree)
        .output()
        .map_err(|e| e.to_string())?;
    Ok(out.status.success() || String::from_utf8_lossy(&out.stderr).contains("does not list the scenario"))
}

/// The line stopped: what failed, the push that broke it, and what a fix must touch.
pub struct Red {
    pub at: String,
    pub check: String,
    pub item: Vec<String>,
    pub culprit: String,
    pub subject: String,
    pub area: Vec<String>,
}

impl Red {
    pub fn read(state: &Path) -> Option<Red> {
        let text = fs::read_to_string(state.join("gate-red")).ok()?;
        let mut lines = text.lines().map(str::to_string);
        Some(Red {
            at: lines.next()?,
            check: lines.next()?,
            item: lines.next()?.split(' ').map(str::to_string).collect(),
            culprit: lines.next()?,
            subject: lines.next()?,
            area: lines.collect(),
        })
    }

    fn write(&self, state: &Path) -> Result<()> {
        let (item, area) = (self.item.join(" "), self.area.join("\n"));
        let text = format!(
            "{}\n{}\n{item}\n{}\n{}\n{area}\n",
            self.at, self.check, self.culprit, self.subject
        );
        fs::write(state.join("gate-red"), text).map_err(|e| e.to_string())
    }

    pub fn line(&self) -> String {
        format!(
            "GATE RED at {}: {} failed in {}, broken by {} \"{}\"",
            &self.at[..12],
            self.item.join(" "),
            self.check,
            &self.culprit[..12],
            self.subject
        )
    }
}

fn gate_record(state: &Path, commit: &str) -> Option<Record> {
    read_record(&state.join("results").join(commit)).filter(|record| record.gate)
}

/// The last commit on main's line of pushes with a green gate.
pub fn last_green(root: &Path, state: &Path, main: &str) -> Option<String> {
    let line = git(root, &["rev-list", "--first-parent", main]).ok()?;
    let found = line
        .lines()
        .find(|commit| gate_record(state, commit).is_some_and(|r| r.ok));
    found.map(str::to_string)
}

fn checkout(tree: &Path, commit: &str) -> Result<()> {
    git(tree, &["reset", "--quiet", "--hard"])?;
    git(tree, &["clean", "--quiet", "-fdx", "-e", "/target"])?;
    git(tree, &["checkout", "--quiet", "--detach", commit]).map(|_| ())
}

/// The first push after the last green gate that fails this. The tip is known to.
fn culprit(tree: &Path, green: Option<&str>, tip: &str, item: &[String]) -> Result<String> {
    let Some(green) = green else { return Ok(tip.to_string()) };
    let range = format!("{green}..{tip}");
    let pushes = git(tree, &["rev-list", "--first-parent", "--reverse", &range])?;
    let pushes: Vec<&str> = pushes.lines().collect();
    let (mut low, mut high) = (0, pushes.len());
    while low + 1 < high {
        let middle = low.midpoint(high);
        checkout(tree, pushes[middle - 1])?;
        if passes(item, tree)? {
            low = middle;
        } else {
            high = middle;
        }
    }
    Ok(pushes.get(high.wrapping_sub(1)).map_or(tip, |push| *push).to_string())
}

/// One run of the whole check at this commit.
fn one_run(root: &Path, tree: &Path, state: &Path, tip: &str) -> Result<()> {
    let start = Instant::now();
    checkout(tree, tip)?;
    if let Some(red) = Red::read(state) {
        if !passes(&red.item, tree)? {
            println!("{} (still, at {})", red.line(), &tip[..12]);
            return Ok(());
        }
        fs::remove_file(state.join("gate-red")).ok();
        println!(
            "the line is open again: {} passes at {}",
            red.item.join(" "),
            &tip[..12]
        );
    }
    let runs = run_checks(tree, true)?;
    let checks = runs.iter().map(|r| (r.name.clone(), r.ok, r.secs)).collect();
    let ok = runs.iter().all(|run| run.ok);
    let (commit, time, gate) = (tip.to_string(), now(), true);
    write_record(
        state,
        tip,
        &Record {
            commit,
            time,
            ok,
            gate,
            checks,
        },
    )?;
    let secs = start.elapsed().as_secs();
    let Some(failing) = runs.iter().find(|run| !run.ok) else {
        println!("GATE GREEN at {} in {secs}s", &tip[..12]);
        return Ok(());
    };
    let item = what_failed(failing);
    let culprit = culprit(tree, last_green(root, state, tip).as_deref(), tip, &item)?;
    let parent = format!("{culprit}^");
    let mut area = git_paths(tree, &["diff", "--name-only", "--no-renames", &parent, &culprit]).unwrap_or_default();
    area.extend(failed_files(tree, tip, &item));
    let subject = git(tree, &["log", "-1", "--format=%s", &culprit])?;
    let (at, check) = (tip.to_string(), failing.name.clone());
    let red = Red {
        at,
        check,
        item,
        culprit,
        subject,
        area,
    };
    red.write(state)?;
    println!("{} ({secs}s)", red.line());
    Ok(())
}

/// The file of what failed, as far as its name says.
fn failed_files(tree: &Path, tip: &str, item: &[String]) -> Vec<String> {
    match item.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["dst", name, ..] => {
            let found = git_paths(tree, &["grep", "--name-only", "-F", name, tip, "--", "scenarios"]);
            let file_of = |path: &String| path.split_once(':').map_or(path.as_str(), |(_, file)| file).to_string();
            found.unwrap_or_default().iter().map(file_of).collect()
        }
        ["plant", key] => vec![format!("plants/{key}.patch")],
        [script] => vec![script.to_string()],
        _ => vec![],
    }
}

/// Become the tip's tool, if that is not what is running.
fn run_as_the_tip(tree: &Path, tip: &str) -> Result<()> {
    let tool = git(tree, &["rev-parse", &format!("{tip}:tools/temper-v2")])?;
    if env::var(RUNS_AS).is_ok_and(|running| running == tool) {
        return Ok(());
    }
    checkout(tree, tip)?;
    let mut build = Command::new("cargo");
    clean_env(&mut build)
        .args(["build", "-q", "--locked", "-p", "temper-v2"])
        .current_dir(tree);
    if !build.status().map_err(|e| e.to_string())?.success() {
        return Ok(()); // A tool that does not build is for the run to find.
    }
    println!("gate: running as the tool of {}", &tip[..12]);
    let binary = tree.join("target/debug/temper-v2");
    let mut watcher = Command::new(binary);
    watcher
        .args(["gate", "--watch"])
        .env(RUNS_AS, &tool)
        .env(STOP_AT_RED, "1")
        .current_dir(tree);
    Err(format!("restarting the gate: {}", watcher.exec()))
}

pub fn gate_cmd(args: &[String]) -> Result<bool> {
    if args != ["--watch"] {
        return Err("usage: temper-v2 gate --watch".to_string());
    }
    let root = repo_root()?;
    let state = state_dir(&root)?;
    let tree = state.join("gate-tree");
    if !tree.exists() {
        git(
            &root,
            &[
                "worktree",
                "add",
                "--quiet",
                "--detach",
                &tree.to_string_lossy(),
                "HEAD",
            ],
        )?;
    }
    let mut last = None;
    loop {
        git(
            &root,
            &[
                "fetch",
                "--quiet",
                "origin",
                "+refs/heads/main:refs/remotes/origin/main",
            ],
        )
        .ok();
        let tip = main_tip(&root).ok_or("there is no main yet")?;
        let done = gate_record(&state, &tip).is_some() && Red::read(&state).is_none();
        if done || last.as_ref() == Some(&tip) {
            thread::sleep(Duration::from_secs(LOOK_SECS));
            continue;
        }
        run_as_the_tip(&tree, &tip)?;
        println!("gate: {} starts at {}", &tip[..12], now());
        one_run(&root, &tree, &state, &tip)?;
        last = Some(tip);
    }
}
