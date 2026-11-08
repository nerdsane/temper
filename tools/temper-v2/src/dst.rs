//! `temper-v2 dst`: runs the scenarios binary, prints each trace hash, and with `--twice` checks
//! that one seed gives one trace.
//!
//! The binary comes from the crate `temper-scenarios`, which must link `temper-sim`. It runs with no
//! environment, in an empty directory:
//! - `--list` prints one scenario name per line;
//! - `--run <name> --seed <n>` prints exactly one line `trace <hash>` and exits 0 when the scenario
//!   holds;
//! - a failed assertion exits 1 with that line and ends stderr with `<name> seed <n>: <what failed>`,
//!   or fails an `assert!` in the workspace's code. Any other ending is a crash, which is not red and
//!   catches no plant.

use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;

use crate::ledger::{Tree, decls, red_seeds};
use crate::source::is_plain_name;
use crate::{
    IN_PLANT, Result, STOP_AT_RED, cargo, git, now, plant, repo_root, run_in_box, state_dir, structure, tree_is_commit,
};

const BINARY: &str = "temper-scenarios";

/// One run of many seeds shares one list of work, on every core there is, and each seed is one
/// process on one thread. A plant's run, stopping at its first red, shares them with the plants beside it.
fn workers() -> usize {
    let cores = thread::available_parallelism().map_or(4, |n| n.get());
    if env::var_os(IN_PLANT).is_some() && env::var_os(STOP_AT_RED).is_some() {
        (cores / plant::slots()).max(1)
    } else {
        cores
    }
}

/// One scenario's finished run at one commit. A stopped run writes nothing, so it is no result.
pub struct DstLine {
    pub scenario: String,
    pub first: u64,
    pub seeds: u64,
    /// Seeds outside the run of `seeds` from `first`: those its `RED.md` names.
    pub also: Vec<u64>,
    pub twice: bool,
    pub assertion: Vec<u64>,
    pub crash: Vec<u64>,
    pub mismatch: Vec<u64>,
}

impl DstLine {
    pub fn clean(&self) -> bool {
        self.assertion.is_empty() && self.crash.is_empty() && self.mismatch.is_empty()
    }

    /// Did this run try this seed?
    pub fn ran(&self, seed: u64) -> bool {
        (self.first..self.first.saturating_add(self.seeds)).contains(&seed) || self.also.contains(&seed)
    }

    pub fn parse(line: &str) -> Option<DstLine> {
        let field = |key: &str| line.split(' ').find_map(|w| w.strip_prefix(key)?.strip_prefix('='));
        let seeds = |key: &str| -> Vec<u64> {
            let list = field(key).unwrap_or_default().split(',');
            list.filter_map(|s| s.parse().ok()).collect()
        };
        Some(DstLine {
            scenario: field("scenario")?.to_string(),
            first: field("first").and_then(|first| first.parse().ok()).unwrap_or(0),
            seeds: field("seeds")?.parse().ok()?,
            also: seeds("also"),
            twice: field("twice")? == "true",
            assertion: seeds("assertion"),
            crash: seeds("crash"),
            mismatch: seeds("mismatch"),
        })
    }

    fn write(&self, time: u64) -> String {
        let csv = |seeds: &[u64]| seeds.iter().map(u64::to_string).collect::<Vec<_>>().join(",");
        format!(
            "scenario={} first={} seeds={} also={} twice={} assertion={} crash={} mismatch={} time={time}\n",
            self.scenario,
            self.first,
            self.seeds,
            csv(&self.also),
            self.twice,
            csv(&self.assertion),
            csv(&self.crash),
            csv(&self.mismatch)
        )
    }
}

enum Outcome {
    Pass,
    Assertion(String),
    Crash(String),
    Mismatch(String, String),
}

struct Run {
    code: Option<i32>,
    stdout: String,
    hash: Option<String>,
    outcome: Outcome,
}

pub fn dst_cmd(args: &[String]) -> Result<bool> {
    let mut target = None;
    let mut count = None;
    let mut first = None;
    let mut twice = false;
    let mut flags = args.iter();
    while let Some(arg) = flags.next() {
        let mut number = |name: &str| -> Result<u64> {
            let value = flags.next().ok_or(format!("{name} needs a number"))?;
            value.parse().map_err(|_| format!("{name}: {value} is not a number"))
        };
        match arg.as_str() {
            "--seeds" => count = Some(number("--seeds")?),
            "--seed" => first = Some(number("--seed")?),
            "--twice" => twice = true,
            other if !other.starts_with("--") => target = Some(other.to_string()),
            other => return Err(format!("dst: unknown flag {other}")),
        }
    }
    let target = target.ok_or("dst needs a scenario name, names with commas, or all")?;
    if count == Some(0) {
        return Err("--seeds 0 runs nothing, which is no result".to_string());
    }
    run_in_box()?;

    let root = repo_root()?;
    let declared: Vec<String> = decls(&root, &Tree::Work)
        .into_iter()
        .filter(|decl| decl.route == "dst" && decl.file.starts_with("scenarios/"))
        .map(|decl| decl.check)
        .collect();
    let (members, target_dir) = structure::members(&root)?;
    if !members.iter().any(|m| m.name == BINARY) {
        if target == "all" && declared.is_empty() {
            println!("dst: no scenarios yet");
            return Ok(true);
        }
        return Err(format!("the {BINARY} crate is not in the workspace"));
    }
    if let Some(why) = structure::scenarios_miss_the_simulator(&root, BINARY)? {
        return Err(format!("{why}, so what it runs is not a simulation"));
    }
    let binary = target_dir.join("debug").join(BINARY);
    build(&root)?;
    let state = state_dir(&root)?;
    let nowhere = Nowhere::make(&state)?;
    let listed = list(&binary, &nowhere.0)?;

    let mut ok = true;
    let all = target == "all";
    let scenarios = if all {
        // The lists must agree, or a covers line names what never runs. Only `all` asks: one
        // scenario's verdict is about that scenario.
        for name in declared.iter().filter(|name| !listed.contains(name)) {
            println!("dst: {name} declares a covers line, but {BINARY} does not list it, so it never runs");
            ok = false;
        }
        for name in listed.iter().filter(|name| !declared.contains(name)) {
            println!("dst: {BINARY} lists {name}, but no file under scenarios/ declares a covers line for it");
            ok = false;
        }
        listed
    } else {
        let asked: Vec<String> = target.split(',').map(str::to_string).collect();
        if let Some(name) = asked.iter().find(|name| !listed.contains(name)) {
            return Err(format!("{BINARY} does not list the scenario {name}"));
        }
        asked
    };

    let commit = git(&root, &["rev-parse", "HEAD"])?;
    let clean_tree = tree_is_commit(&root)?;
    let run = SeedRun {
        first: first.unwrap_or(0),
        count: count.unwrap_or(1),
        // One seed asked for by name is that seed, and a run of many also tries every seed red.
        reds: if first.is_some() && count.is_none() {
            Vec::new()
        } else {
            red_seeds(&root)
        },
        twice,
        stop_at_red: env::var_os(STOP_AT_RED).is_some(),
    };
    let bench = Bench {
        root: &root,
        binary: &binary,
        cwd: &nowhere.0,
    };
    let mut crashed = false;
    let mut assertion = false;
    let lines = run_scenarios(&bench, &scenarios, &run, &commit, clean_tree);
    // A run stopped at a seed that failed did not try the others, so it is no result.
    let finished = !run.stop_at_red || lines.iter().all(DstLine::clean);
    for line in &lines {
        crashed |= !line.crash.is_empty();
        assertion |= !line.assertion.is_empty() || !line.mismatch.is_empty();
        ok &= line.clean();
        if clean_tree && finished {
            record(&state, &commit, line)?;
        }
    }
    println!("dst: {} scenario(s), {} seed(s) each", scenarios.len(), run.count);
    // Which seed a run stops at is a race, and any assertion is an answer: the crash beside it is no less wrong.
    if crashed && !(run.stop_at_red && assertion) {
        return Err("a scenario crashed instead of finishing or failing an assertion".to_string());
    }
    Ok(ok)
}

fn build(root: &Path) -> Result<()> {
    let out = cargo()
        .args(["build", "-q", "--locked", "-p", BINARY])
        .current_dir(root)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cargo build: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    Err(format!(
        "{BINARY} did not build:\n{}",
        String::from_utf8_lossy(&out.stderr).trim()
    ))
}

/// An empty directory the binary runs in, gone when the run ends.
struct Nowhere(PathBuf);

impl Nowhere {
    fn make(state: &Path) -> Result<Nowhere> {
        let dir = state.join(format!("dst-nowhere-{}", std::process::id()));
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        Ok(Nowhere(dir))
    }
}

impl Drop for Nowhere {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

/// The binary runs with nothing from the environment and in an empty directory, so no variable and
/// no file beside the commit can turn a scenario red: `target/` lies outside what a commit holds.
fn scenario_command(binary: &Path, cwd: &Path) -> Command {
    let mut command = Command::new(binary);
    command.env_clear().current_dir(cwd).stdin(Stdio::null());
    command
}

fn list(binary: &Path, cwd: &Path) -> Result<Vec<String>> {
    let out = scenario_command(binary, cwd)
        .arg("--list")
        .output()
        .map_err(|e| format!("{}: {e}", binary.display()))?;
    if !out.status.success() {
        return Err(format!("{BINARY} --list failed"));
    }
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let names: Vec<String> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect();
    if let Some(name) = names.iter().find(|name| !is_plain_name(name)) {
        return Err(format!("{BINARY} lists {name:?}, which is not one plain word"));
    }
    Ok(names)
}

/// Is this ending one of the two ways an assertion can fail? Text alone can't say: a scenario may
/// print anything, and a crash may have printed first.
fn classify(root: &Path, scenario: &str, seed: u64, out: &Output) -> Outcome {
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    let traces = stdout.lines().filter(|l| l.starts_with("trace ")).count();
    let mut lines = stderr
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with("note:"));
    let said = lines.next_back().unwrap_or_default();
    if traces > 1 {
        return Outcome::Crash(format!("{traces} trace lines, not one"));
    }
    match out.status.code() {
        Some(0) if traces == 1 => Outcome::Pass,
        Some(0) => Outcome::Crash("exited 0 with no trace line".to_string()),
        Some(1) => match said.strip_prefix(&format!("{scenario} seed {seed}: ")) {
            Some(what) if traces == 1 => Outcome::Assertion(what.to_string()),
            _ => Outcome::Crash(format!("exit 1 with no failed assertion: {said}")),
        },
        Some(101) => failed_assert(root, &stderr).map_or_else(|| Outcome::Crash(said.to_string()), Outcome::Assertion),
        code => Outcome::Crash(format!("exit {code:?}: {said}")),
    }
}

/// A panic is a failed assertion only if the code at its location is an `assert`, which its message
/// can't show: `assert!(ok, "text")` and `panic!("text")` print the same. Returns the message.
fn failed_assert(root: &Path, stderr: &str) -> Option<String> {
    let mut lines = stderr.lines();
    let location = lines.find_map(|l| l.split_once(" panicked at ").map(|(_, at)| at.trim_end_matches(':')))?;
    let mut parts = location.rsplitn(3, ':');
    let column: usize = parts.next()?.parse().ok()?;
    let line: usize = parts.next()?.parse().ok()?;
    let source = fs::read_to_string(root.join(parts.next()?)).ok()?;
    let text = source.lines().nth(line.checked_sub(1)?)?;
    let code: String = text.chars().skip(column.checked_sub(1)?).collect();
    let is_assert = code.starts_with("assert") || code.starts_with("debug_assert");
    is_assert.then(|| lines.next().unwrap_or_default().to_string())
}

/// Where one `dst` run finds its binary.
struct Bench<'a> {
    root: &'a Path,
    binary: &'a Path,
    cwd: &'a Path,
}

/// The seeds one `dst` run tries.
struct SeedRun {
    first: u64,
    count: u64,
    reds: Vec<(String, u64)>,
    twice: bool,
    /// End at the first seed that fails, for a run that only needs to know one does.
    stop_at_red: bool,
}

fn run_once(bench: &Bench, scenario: &str, seed: u64) -> Run {
    let out = scenario_command(bench.binary, bench.cwd)
        .args(["--run", scenario, "--seed", &seed.to_string()])
        .output();
    match out {
        Ok(out) => {
            let stdout = String::from_utf8_lossy(&out.stdout).to_string();
            let hash = stdout.lines().find_map(|l| l.strip_prefix("trace "));
            Run {
                code: out.status.code(),
                hash: hash.map(|h| h.trim().to_string()),
                outcome: classify(bench.root, scenario, seed, &out),
                stdout,
            }
        }
        Err(e) => Run {
            code: None,
            stdout: String::new(),
            hash: None,
            outcome: Outcome::Crash(e.to_string()),
        },
    }
}

/// One seed, twice if asked. The two runs must end the same and print the same, whatever else
/// happened: a failing seed must replay exactly too.
fn run_seed(bench: &Bench, scenario: &str, seed: u64, twice: bool) -> Run {
    let first = run_once(bench, scenario, seed);
    if !twice {
        return first;
    }
    let second = run_once(bench, scenario, seed);
    if (first.code, &first.stdout) != (second.code, &second.stdout) {
        let shown = |run: &Run| run.hash.clone().unwrap_or_else(|| format!("exit {:?}", run.code));
        let outcome = Outcome::Mismatch(shown(&first), shown(&second));
        return Run { outcome, ..first };
    }
    first
}

/// Every scenario on every seed, from one list of work.
fn run_scenarios(bench: &Bench, scenarios: &[String], run: &SeedRun, commit: &str, clean_tree: bool) -> Vec<DstLine> {
    let range = run.first..run.first.saturating_add(run.count);
    let also_of = |scenario: &str| -> BTreeSet<u64> {
        let reds = run
            .reds
            .iter()
            .filter(|(name, seed)| name == scenario && !range.contains(seed));
        reds.map(|(_, seed)| *seed).collect()
    };
    let mut work = Vec::new();
    for scenario in scenarios {
        work.extend(
            range
                .clone()
                .chain(also_of(scenario))
                .map(|seed| (scenario.as_str(), seed)),
        );
    }
    let next = AtomicUsize::new(0);
    let stop = AtomicBool::new(false);
    let done = Mutex::new(Vec::new());
    thread::scope(|scope| {
        for _ in 0..workers() {
            scope.spawn(|| {
                while let Some(&(scenario, seed)) = work.get(next.fetch_add(1, Ordering::Relaxed)) {
                    if stop.load(Ordering::Relaxed) {
                        return;
                    }
                    let one = run_seed(bench, scenario, seed, run.twice);
                    stop.fetch_or(
                        run.stop_at_red && !matches!(one.outcome, Outcome::Pass),
                        Ordering::Relaxed,
                    );
                    if let Ok(mut done) = done.lock() {
                        done.push((scenario, seed, one));
                    }
                }
            });
        }
    });
    let mut done = done.into_inner().unwrap_or_default();
    done.sort_by_key(|(_, seed, _)| *seed);
    let mut lines = Vec::new();
    for scenario in scenarios {
        let mut line = DstLine {
            scenario: scenario.to_string(),
            first: run.first,
            seeds: run.count,
            also: also_of(scenario).into_iter().collect(),
            twice: run.twice,
            assertion: Vec::new(),
            crash: Vec::new(),
            mismatch: Vec::new(),
        };
        for (_, seed, run) in done.iter().filter(|(of, ..)| *of == scenario.as_str()) {
            let hash = run.hash.as_deref().unwrap_or("-");
            match &run.outcome {
                Outcome::Pass => println!("{scenario} seed {seed} trace {hash}"),
                Outcome::Assertion(text) => {
                    println!("{scenario} seed {seed} trace {hash} FAILED: {text}");
                    line.assertion.push(*seed);
                    if clean_tree {
                        println!("  RED.md line: scenario={scenario} seed={seed} commit={commit} assertion={text}");
                    }
                }
                Outcome::Crash(text) => {
                    println!("{scenario} seed {seed} CRASHED, which is not red: {text}");
                    line.crash.push(*seed);
                }
                Outcome::Mismatch(a, b) => {
                    println!("{scenario} seed {seed} NOT DETERMINISTIC: trace {a} then trace {b}");
                    line.mismatch.push(*seed);
                }
            }
        }
        lines.push(line);
    }
    lines
}

fn record(state: &Path, commit: &str, line: &DstLine) -> Result<()> {
    let dir = state.join("dst");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join(commit))
        .map_err(|e| e.to_string())?;
    file.write_all(line.write(now()).as_bytes()).map_err(|e| e.to_string())
}
