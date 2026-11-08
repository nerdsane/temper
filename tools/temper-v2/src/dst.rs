//! `temper-v2 dst`: runs the scenarios binary, prints each trace hash, and with `--twice` checks
//! that one seed gives one trace.
//!
//! The binary comes from the crate `temper-scenarios`:
//! - `--list` prints one scenario name per line;
//! - `--run <name> --seed <n>` prints a line `trace <hash>` and exits 0 when the scenario holds;
//! - a failed assertion exits 1 with its `trace` line, having run to its end, or fails an `assert!`,
//!   whose panic prints a line starting `assertion`. Any other failure is a crash, which is not red
//!   and catches no plant.

use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use crate::ledger::{Tree, decls};
use crate::{Result, git, now, repo_root, run_in_box, state_dir, structure};

const BINARY: &str = "temper-scenarios";
const WORKERS: usize = 4;

/// One scenario's finished run at one commit. A stopped run writes nothing, so it is no result.
pub struct DstLine {
    pub scenario: String,
    pub seeds: u64,
    pub twice: bool,
    pub assertion: Vec<u64>,
    pub crash: Vec<u64>,
    pub mismatch: Vec<u64>,
}

impl DstLine {
    pub fn clean(&self) -> bool {
        self.assertion.is_empty() && self.crash.is_empty() && self.mismatch.is_empty()
    }

    pub fn parse(line: &str) -> Option<DstLine> {
        let field = |key: &str| line.split(' ').find_map(|w| w.strip_prefix(key)?.strip_prefix('='));
        let seeds = |key: &str| -> Vec<u64> {
            let list = field(key).unwrap_or_default().split(',');
            list.filter_map(|s| s.parse().ok()).collect()
        };
        Some(DstLine {
            scenario: field("scenario")?.to_string(),
            seeds: field("seeds")?.parse().ok()?,
            twice: field("twice")? == "true",
            assertion: seeds("assertion"),
            crash: seeds("crash"),
            mismatch: seeds("mismatch"),
        })
    }

    fn write(&self, time: u64) -> String {
        let csv = |seeds: &[u64]| seeds.iter().map(u64::to_string).collect::<Vec<_>>().join(",");
        format!(
            "scenario={} seeds={} twice={} assertion={} crash={} mismatch={} time={time}\n",
            self.scenario,
            self.seeds,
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
    hash: Option<String>,
    outcome: Outcome,
}

pub fn dst_cmd(args: &[String]) -> Result<bool> {
    let mut target = None;
    let mut count = None;
    let mut first = 0;
    let mut twice = false;
    let mut flags = args.iter();
    while let Some(arg) = flags.next() {
        let mut number = |name: &str| -> Result<u64> {
            let value = flags.next().ok_or(format!("{name} needs a number"))?;
            value.parse().map_err(|_| format!("{name}: {value} is not a number"))
        };
        match arg.as_str() {
            "--seeds" => count = Some(number("--seeds")?),
            "--seed" => first = number("--seed")?,
            "--twice" => twice = true,
            other if !other.starts_with("--") => target = Some(other.to_string()),
            other => return Err(format!("dst: unknown flag {other}")),
        }
    }
    let target = target.ok_or("dst needs a scenario name or all")?;
    run_in_box()?;

    let root = repo_root()?;
    let declared: Vec<String> = decls(&root, &Tree::Work)
        .into_iter()
        .filter(|decl| decl.route == "dst")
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
    let binary = target_dir.join("debug").join(BINARY);
    build(&root)?;
    let listed = list(&binary)?;

    let mut ok = true;
    for name in &declared {
        if !listed.contains(name) {
            println!("dst: {name} declares a covers line, but {BINARY} does not list it, so it never runs");
            ok = false;
        }
    }
    let scenarios = if target == "all" {
        listed
    } else if listed.contains(&target) {
        vec![target]
    } else {
        return Err(format!("{BINARY} does not list the scenario {target}"));
    };

    let state = state_dir(&root)?;
    let commit = git(&root, &["rev-parse", "HEAD"])?;
    let clean_tree = git(&root, &["status", "--porcelain"])?.is_empty();
    let seeds: Vec<u64> = (first..first + count.unwrap_or(1)).collect();
    let mut crashed = false;
    for scenario in &scenarios {
        let line = run_scenario(&binary, scenario, &seeds, twice, &commit, clean_tree);
        crashed |= !line.crash.is_empty();
        ok &= line.clean();
        if clean_tree {
            record(&state, &commit, &line)?;
        }
    }
    println!("dst: {} scenario(s), {} seed(s) each", scenarios.len(), seeds.len());
    if crashed {
        return Err("a scenario crashed instead of finishing or failing an assertion".to_string());
    }
    Ok(ok)
}

fn build(root: &Path) -> Result<()> {
    let out = Command::new("cargo")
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

fn list(binary: &Path) -> Result<Vec<String>> {
    let out = Command::new(binary)
        .arg("--list")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("{}: {e}", binary.display()))?;
    if !out.status.success() {
        return Err(format!("{BINARY} --list failed"));
    }
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    Ok(text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect())
}

fn run_once(binary: &Path, scenario: &str, seed: u64) -> Run {
    let out = Command::new(binary)
        .args(["--run", scenario, "--seed", &seed.to_string()])
        .stdin(Stdio::null())
        .output();
    let out = match out {
        Ok(out) => out,
        Err(e) => {
            return Run {
                hash: None,
                outcome: Outcome::Crash(e.to_string()),
            };
        }
    };
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let hash = text
        .lines()
        .find_map(|l| l.strip_prefix("trace "))
        .map(|h| h.trim().to_string());
    let ran_to_its_end = out.status.code() == Some(1) && hash.is_some();
    let said = text
        .lines()
        .rfind(|l| !l.trim().is_empty() && !l.starts_with("trace ") && !l.starts_with("note:"));
    let assertion = text
        .lines()
        .find(|l| l.starts_with("assertion"))
        .or(said.filter(|_| ran_to_its_end));
    let outcome = match (out.status.success(), assertion, &hash) {
        (true, _, Some(_)) => Outcome::Pass,
        (true, _, None) => Outcome::Crash("exited 0 with no trace line".to_string()),
        (false, Some(line), _) => Outcome::Assertion(line.to_string()),
        (false, None, _) if ran_to_its_end => Outcome::Assertion("the scenario failed".to_string()),
        (false, None, _) => Outcome::Crash(said.unwrap_or_default().to_string()),
    };
    Run { hash, outcome }
}

/// One seed, twice if asked. A failing seed must replay exactly too, so a differing hash is a
/// mismatch whatever else happened.
fn run_seed(binary: &Path, scenario: &str, seed: u64, twice: bool) -> Run {
    let first = run_once(binary, scenario, seed);
    if !twice {
        return first;
    }
    let second = run_once(binary, scenario, seed);
    if let (Some(a), Some(b)) = (&first.hash, &second.hash)
        && a != b
    {
        let outcome = Outcome::Mismatch(a.clone(), b.clone());
        return Run {
            hash: first.hash,
            outcome,
        };
    }
    match first.outcome {
        Outcome::Pass => second,
        _ => first,
    }
}

fn run_scenario(binary: &Path, scenario: &str, seeds: &[u64], twice: bool, commit: &str, clean_tree: bool) -> DstLine {
    let next = AtomicUsize::new(0);
    let mut runs: Vec<(u64, Run)> = thread::scope(|scope| {
        let workers: Vec<_> = (0..WORKERS)
            .map(|_| {
                scope.spawn(|| {
                    let mut done = Vec::new();
                    while let Some(&seed) = seeds.get(next.fetch_add(1, Ordering::Relaxed)) {
                        done.push((seed, run_seed(binary, scenario, seed, twice)));
                    }
                    done
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| worker.join().unwrap_or_default())
            .collect()
    });
    runs.sort_by_key(|(seed, _)| *seed);

    let mut line = DstLine {
        scenario: scenario.to_string(),
        seeds: seeds.len() as u64,
        twice,
        assertion: Vec::new(),
        crash: Vec::new(),
        mismatch: Vec::new(),
    };
    for (seed, run) in &runs {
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
    line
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
