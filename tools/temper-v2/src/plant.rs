//! `temper-v2 plant <ID|all>`: would the checks notice?
//!
//! `plants/<ID>/<name>.patch` is a bug, with a header line `check: <name>` above the diff naming the
//! check that must catch it: a script in `checks/`, or else a dst scenario. Each patch goes into one
//! throwaway worktree. A plant is caught only when the check passes on the clean tree, and with the
//! patch in the whole workspace builds and the check exits 1, which means an assertion failed. A
//! patch that does not build, or that edits the harness or the check itself, catches nothing.

use std::collections::HashMap;
use std::env;
use std::ffi::OsStr;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::ledger::Tree;
use crate::source::is_plain_name;
use crate::{IN_BOX, IN_PLANT, Result, Worktree, clean_env, git, now, repo_root, run_in_box, state_dir};

/// A plant is a bug in the code, never a change to what judges it.
const NOT_A_PLANT: [&str; 6] = ["checks/", "tools/", "plants/", "promises/", ".claude/", "AGENTS.md"];
/// A scenario can't be planted either: that would change the check, not the code it runs.
const SCENARIO_ITSELF: [&str; 2] = ["scenarios/", "crates/temper-scenarios/"];

pub struct Plant {
    pub id: String,
    pub name: String,
    pub file: String,
    pub check: String,
}

/// The plants in a tree. A patch with no header has an empty check, which the ledger refuses.
pub fn load(root: &Path, tree: &Tree) -> Vec<Plant> {
    let mut plants = Vec::new();
    for file in tree.files(root, "plants") {
        let parts: Vec<&str> = file.split('/').collect();
        let ["plants", id, patch] = parts[..] else { continue };
        let Some(name) = patch.strip_suffix(".patch") else {
            continue;
        };
        let text = tree.read(root, &file).unwrap_or_default();
        let header = text.lines().take_while(|l| !l.starts_with("diff --git"));
        let check = header.into_iter().find_map(|l| l.strip_prefix("check:"));
        plants.push(Plant {
            id: id.to_string(),
            name: name.to_string(),
            check: check.unwrap_or_default().trim().to_string(),
            file,
        });
    }
    plants
}

/// The last verdict of one plant at one commit.
pub struct PlantLine {
    pub key: String,
    pub check: String,
    pub verdict: String,
}

impl PlantLine {
    pub fn parse(line: &str) -> Option<PlantLine> {
        let mut words = line.split(' ');
        Some(PlantLine {
            key: words.next()?.to_string(),
            check: words.next()?.to_string(),
            verdict: words.next()?.to_string(),
        })
    }
}

/// The worktree and the shared build directory.
struct Bench<'a> {
    worktree: Worktree<'a>,
    target: PathBuf,
    seeds: String,
    clean_runs: HashMap<String, bool>,
}

impl<'a> Bench<'a> {
    fn new(root: &'a Path, state: &Path, head: &str) -> Result<Bench<'a>> {
        let worktree = Worktree {
            root,
            path: state.join(format!("plant-worktree-{}", std::process::id())),
        };
        let path = worktree.path.to_string_lossy().to_string();
        git(root, &["worktree", "add", "--quiet", "--detach", &path, head])?;
        let seeds = fs::read_to_string(worktree.path.join("checks/dst-seeds")).unwrap_or_default();
        Ok(Bench {
            worktree,
            // One per worktree: checks running at once in two worktrees must not share build output.
            target: state.join(format!(
                "plant-target-{}",
                root.file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default()
            )),
            seeds: seeds.trim().to_string(),
            clean_runs: HashMap::new(),
        })
    }

    /// A program in the worktree, with a clean environment, building into the shared directory.
    fn command(&self, program: impl AsRef<OsStr>) -> Command {
        let mut command = Command::new(program);
        clean_env(&mut command)
            .current_dir(&self.worktree.path)
            .env("CARGO_TARGET_DIR", &self.target)
            .env(IN_PLANT, "1")
            .env(IN_BOX, "1")
            .stdin(Stdio::null());
        command
    }

    fn is_script(&self, check: &str) -> bool {
        self.worktree.path.join("checks").join(check).is_file()
    }

    /// Runs a check in the worktree as it stands, and returns its exit code and output.
    fn run_check(&self, check: &str) -> Result<(i32, String)> {
        let mut command = if self.is_script(check) {
            self.command(self.worktree.path.join("checks").join(check))
        } else {
            let mut dst = self.command("cargo");
            dst.args(["run", "-q", "--locked", "-p", "temper-v2", "--", "dst", check])
                .args(["--seeds", &self.seeds, "--twice"]);
            dst
        };
        let out = command.output().map_err(|e| format!("{check}: {e}"))?;
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        Ok((out.status.code().unwrap_or(-1), text))
    }

    fn reset(&self) -> Result<()> {
        git(&self.worktree.path, &["reset", "--quiet", "--hard", "HEAD"])?;
        git(&self.worktree.path, &["clean", "--quiet", "-fd"])?;
        Ok(())
    }

    /// The check must pass without the plant, or failing with it proves nothing.
    fn passes_clean(&mut self, check: &str) -> Result<bool> {
        if let Some(&passed) = self.clean_runs.get(check) {
            return Ok(passed);
        }
        self.reset()?;
        let (code, _) = self.run_check(check)?;
        self.clean_runs.insert(check.to_string(), code == 0);
        Ok(code == 0)
    }

    /// Why the patch as applied can't be a plant, judged by what it really changed.
    fn refused(&self, check: &str) -> Result<Option<String>> {
        git(&self.worktree.path, &["add", "--all"])?;
        let args = ["diff", "--cached", "--name-only", "--no-renames", "HEAD"];
        let changed = git(&self.worktree.path, &args)?;
        if changed.is_empty() {
            return Ok(Some("the patch changes nothing".to_string()));
        }
        let scenario = !self.is_script(check);
        for path in changed.lines() {
            let in_list = |list: &[&str]| list.iter().any(|p| path.starts_with(p));
            if in_list(&NOT_A_PLANT) || (scenario && in_list(&SCENARIO_ITSELF)) {
                return Ok(Some(format!(
                    "it edits {path}, which judges the code and is not the code"
                )));
            }
        }
        Ok(None)
    }

    /// A patch names no versions, since every landing that changes the lock would break it: cargo
    /// settles the lock here, from what is already fetched, and the whole workspace must then build.
    fn builds(&self) -> Result<Option<String>> {
        let settled = self
            .command("cargo")
            .args(["metadata", "--offline", "--format-version", "1"])
            .output()
            .map_err(|e| format!("cargo metadata: {e}"))?;
        if !settled.status.success() {
            return Ok(Some(failure("its dependencies do not resolve", &settled.stderr)));
        }
        let built = self
            .command("cargo")
            .args(["build", "-q", "--workspace", "--all-targets", "--locked"])
            .output()
            .map_err(|e| format!("cargo build: {e}"))?;
        if !built.status.success() {
            return Ok(Some(failure("it does not build", &built.stderr)));
        }
        Ok(None)
    }

    /// Returns the verdict word and a line saying why.
    fn try_plant(&mut self, plant: &Plant) -> Result<(&'static str, String)> {
        if !is_plain_name(&plant.check) {
            return Ok((
                "error",
                format!("its header names no check it can run: {:?}", plant.check),
            ));
        }
        if !self.passes_clean(&plant.check)? {
            let why = format!("{} does not pass without the plant", plant.check);
            return Ok(("error", why));
        }
        self.reset()?;
        let applied = git(&self.worktree.path, &["apply", "--whitespace=nowarn", &plant.file]);
        if let Err(error) = applied {
            return Ok(("error", format!("the patch does not apply: {error}")));
        }
        if let Some(why) = self.refused(&plant.check)? {
            return Ok(("error", why));
        }
        if let Some(why) = self.builds()? {
            return Ok(("error", why));
        }
        let (code, text) = self.run_check(&plant.check)?;
        let lines: Vec<&str> = text.lines().filter(|l| !l.ends_with(": ok")).collect();
        let detail = lines.join(" | ");
        Ok(match code {
            1 => ("caught", detail),
            0 => ("missed", "the check passes with the bug in".to_string()),
            _ => ("error", format!("exit {code}, not an assertion: {detail}")),
        })
    }
}

fn failure(what: &str, stderr: &[u8]) -> String {
    let stderr = String::from_utf8_lossy(stderr);
    let first = stderr.lines().find(|l| l.starts_with("error")).unwrap_or_default();
    format!("{what}, which catches nothing: {first}")
}

pub fn plant_cmd(args: &[String]) -> Result<bool> {
    let target = args.first().ok_or("plant needs an ID or all")?.clone();
    if env::var_os(IN_PLANT).is_some() {
        return Err("a plant's check can't run plants".to_string());
    }
    run_in_box()?;
    let root = repo_root()?;
    let state = state_dir(&root)?;
    let head = git(&root, &["rev-parse", "HEAD"])?;
    let plants = load(&root, &Tree::At(head.clone()));
    let chosen: Vec<&Plant> = plants.iter().filter(|p| target == "all" || p.id == target).collect();
    if chosen.is_empty() {
        println!("plant: none to run for {target}");
        return Ok(target == "all");
    }

    let mut bench = Bench::new(&root, &state, &head)?;
    let mut ok = true;
    let mut lines = String::new();
    for plant in chosen {
        let (verdict, why) = bench.try_plant(plant)?;
        println!("{}/{}: {verdict} by {}: {why}", plant.id, plant.name, plant.check);
        lines.push_str(&format!(
            "{}/{} {} {verdict} {}\n",
            plant.id,
            plant.name,
            if plant.check.is_empty() { "-" } else { &plant.check },
            now()
        ));
        ok &= verdict == "caught";
    }
    record(&state, &head, &lines)?;
    Ok(ok)
}

fn record(state: &Path, commit: &str, lines: &str) -> Result<()> {
    let dir = state.join("plants");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join(commit))
        .map_err(|e| e.to_string())?;
    file.write_all(lines.as_bytes()).map_err(|e| e.to_string())
}
