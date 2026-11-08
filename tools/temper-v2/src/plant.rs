//! `temper-v2 plant <ID|all|touched>`: would the checks notice?
//!
//! `plants/<ID>/<name>.patch` is a bug, with a header line `check: <name>` above the diff naming
//! the check that must catch it: a script in `checks/`, or else a dst scenario. Each patch goes
//! into one throwaway worktree. A plant is caught only when the check passes on the clean tree and
//! exits 1 with the patch in, which means an assertion failed. A build error is exit 2 or 101 and
//! catches nothing.

use std::collections::{BTreeSet, HashMap};
use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::ledger::{Tree, decls};
use crate::{IN_BOX, Result, Worktree, git, git_opt, now, repo_root, run_in_box, state_dir};

/// Set while a plant's check runs, so a check can't start plants of its own.
const IN_PLANT: &str = "TEMPER_V2_IN_PLANT";

pub struct Plant {
    pub id: String,
    pub name: String,
    pub file: String,
    pub check: String,
    targets: Vec<String>,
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
        let targets = text.lines().filter_map(|l| l.strip_prefix("+++ b/"));
        plants.push(Plant {
            id: id.to_string(),
            name: name.to_string(),
            check: check.unwrap_or_default().trim().to_string(),
            targets: targets.map(str::to_string).collect(),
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

/// The worktree, the tool built from the clean tree, and the shared build directory.
struct Bench<'a> {
    worktree: Worktree<'a>,
    tool: PathBuf,
    target: PathBuf,
    seeds: String,
    clean_runs: HashMap<String, bool>,
}

impl Drop for Bench<'_> {
    fn drop(&mut self) {
        fs::remove_file(&self.tool).ok();
    }
}

impl<'a> Bench<'a> {
    fn new(root: &'a Path, state: &Path, head: &str) -> Result<Bench<'a>> {
        let id = std::process::id();
        let worktree = Worktree {
            root,
            path: state.join(format!("plant-worktree-{id}")),
        };
        let path = worktree.path.to_string_lossy().to_string();
        git(root, &["worktree", "add", "--quiet", "--detach", &path, head])?;

        // The tool is built once here. A plant that breaks the manifests can then still be judged
        // by its check, instead of stopping cargo from starting the tool at all.
        let target = state.join("plant-target");
        let built = Command::new("cargo")
            .args(["build", "-q", "--locked", "-p", "temper-v2"])
            .current_dir(&worktree.path)
            .env("CARGO_TARGET_DIR", &target)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("cargo build: {e}"))?;
        if !built.status.success() {
            let stderr = String::from_utf8_lossy(&built.stderr);
            return Err(format!("temper-v2 did not build:\n{stderr}"));
        }
        let tool = state.join(format!("plant-tool-{id}"));
        fs::copy(target.join("debug/temper-v2"), &tool).map_err(|e| e.to_string())?;
        let seeds = fs::read_to_string(worktree.path.join("checks/dst-seeds")).unwrap_or_default();
        Ok(Bench {
            worktree,
            tool,
            target,
            seeds: seeds.trim().to_string(),
            clean_runs: HashMap::new(),
        })
    }

    /// Runs a check in the worktree as it stands, and returns its exit code and output.
    fn run_check(&self, check: &str) -> Result<(i32, String)> {
        let script = self.worktree.path.join("checks").join(check);
        let mut command = if script.is_file() {
            Command::new(script)
        } else {
            let mut dst = Command::new(&self.tool);
            dst.args(["dst", check, "--seeds", &self.seeds, "--twice"]);
            dst
        };
        let out = command
            .current_dir(&self.worktree.path)
            .env("TEMPER_V2", &self.tool)
            .env("CARGO_TARGET_DIR", &self.target)
            .env(IN_PLANT, "1")
            .env(IN_BOX, "1")
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("{check}: {e}"))?;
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

    /// Returns the verdict word and a line saying why.
    fn try_plant(&mut self, plant: &Plant) -> Result<(&'static str, String)> {
        if plant.check.is_empty() {
            return Ok(("error", "its header names no check".to_string()));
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
        let (code, text) = self.run_check(&plant.check)?;
        let lines: Vec<&str> = text.lines().collect();
        let detail = lines.iter().find(|l| !l.ends_with(": ok")).copied().unwrap_or_default();
        Ok(match code {
            1 => ("caught", detail.to_string()),
            0 => ("missed", "the check passes with the bug in".to_string()),
            _ => ("error", format!("exit {code}, not an assertion: {detail}")),
        })
    }
}

pub fn plant_cmd(args: &[String]) -> Result<bool> {
    let target = args.first().ok_or("plant needs an ID, all or touched")?.clone();
    if env::var_os(IN_PLANT).is_some() {
        return Err("a plant's check can't run plants".to_string());
    }
    run_in_box()?;
    let root = repo_root()?;
    let state = state_dir(&root)?;
    let head = git(&root, &["rev-parse", "HEAD"])?;
    let tree = Tree::At(head.clone());
    let plants = load(&root, &tree);
    let chosen: Vec<&Plant> = match target.as_str() {
        "all" => plants.iter().collect(),
        "touched" => {
            let touched = touched_ids(&root, &tree, &plants, &head)?;
            plants.iter().filter(|p| touched.contains(&p.id)).collect()
        }
        id => plants.iter().filter(|p| p.id == id).collect(),
    };
    if chosen.is_empty() {
        println!("plant: none to run for {target}");
        return Ok(matches!(target.as_str(), "all" | "touched"));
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

/// The IDs a branch touches, measured from where it left main. A changed tool touches every plant,
/// since it is what judges them. Otherwise: a changed plant, a changed file a plant patches, a
/// changed check that a plant names, and every ID in the covers lines of a changed file.
fn touched_ids(root: &Path, tree: &Tree, plants: &[Plant], head: &str) -> Result<BTreeSet<String>> {
    let Some(base) = git_opt(root, &["merge-base", "refs/heads/main", head]) else {
        return Ok(plants.iter().map(|p| p.id.clone()).collect());
    };
    let changed = git(root, &["diff", "--name-only", &base, head])?;
    let changed: BTreeSet<&str> = changed.lines().collect();
    if changed.iter().any(|path| path.starts_with("tools/")) {
        return Ok(plants.iter().map(|p| p.id.clone()).collect());
    }
    let mut ids = BTreeSet::new();
    for plant in plants {
        let names_changed_check = changed.contains(format!("checks/{}", plant.check).as_str());
        let patches_changed_file = plant.targets.iter().any(|t| changed.contains(t.as_str()));
        if changed.contains(plant.file.as_str()) || names_changed_check || patches_changed_file {
            ids.insert(plant.id.clone());
        }
    }
    for decl in decls(root, tree) {
        if changed.contains(decl.file.as_str()) {
            ids.extend(decl.ids);
        }
    }
    Ok(ids)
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
