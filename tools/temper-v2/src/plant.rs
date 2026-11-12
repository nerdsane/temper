//! `temper-v2 plant <ID|all>`: would the checks notice?
//!
//! `plants/<ID>/<name>.patch` is a bug, with a header line `check: <name>` above the diff naming the
//! check that must catch it: a script in `checks/`, or else a dst scenario. Each patch goes into a
//! worktree kept for plants, reset first. A plant is caught only when the check passes on the clean
//! tree, and with the patch in the whole workspace compiles and the check exits 1, which means an
//! assertion failed. A patch that does not compile, that no compiler reads, or that edits the harness,
//! the check itself or how the tree is built, catches nothing.
//!
//! Plants run side by side in slots, each with a worktree and a build directory of its own, kept
//! between runs at one path so that a plant rebuilds only what it and the last one touched.

use std::collections::{BTreeSet, HashMap};
use std::env;
use std::ffi::OsStr;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::Instant;

use crate::dst::{DstLine, seeds_in, twice_first_in};
use crate::ledger::Tree;
use crate::source::is_plain_name;
use crate::{
    IN_BOX, IN_PLANT, Result, STOP_AT_RED, clean_env, git, git_paths, is_build_setting, now, passed_at, repo_root,
    run_in_box, state_dir, structure, toml, tree_hash,
};

/// A plant is a bug in the code, never a change to what judges it.
const NOT_A_PLANT: [&str; 6] = ["checks/", "tools/", "plants/", "promises/", ".claude/", "AGENTS.md"];
/// A scenario can't be planted either: that would change the check, not the code it runs.
const SCENARIO_ITSELF: [&str; 2] = ["scenarios/", "crates/temper-scenarios/"];

/// How many plants run at once: a build here takes about two cores and a scenario's first seeds four.
pub fn slots() -> usize {
    thread::available_parallelism().map_or(1, |n| (n.get() / 4).max(1))
}

pub struct Plant {
    pub id: String,
    pub name: String,
    pub file: String,
    pub check: String,
    /// The suite invariant that must catch it, from a header line `invariant: <name>`: it is caught only when that
    /// invariant is the one that broke.
    pub invariant: Option<String>,
    /// Who wrote it, from a header line `by: <stream>`, which a plant against a suite invariant must have: the
    /// ledger refuses one whose author is that invariant's owner.
    pub by: Option<String>,
}

/// `plants/<ID>/<name>.patch` as its ID and name, for any other file under `plants/`, nothing.
fn plant_path(file: &str) -> Option<(&str, &str)> {
    let parts: Vec<&str> = file.split('/').collect();
    let ["plants", id, patch] = parts[..] else { return None };
    let name = patch.strip_suffix(".patch")?;
    (is_plain_name(id) && is_plain_name(name)).then_some((id, name))
}

/// What sits under `plants/` and would never run. C-07: a check that is skipped counts as failed.
pub fn strays(root: &Path, tree: &Tree) -> Vec<String> {
    let files = tree.files(root, "plants").into_iter();
    files.filter(|file| plant_path(file).is_none()).collect()
}

/// The plants in a tree. A patch with no header has an empty check, which the ledger refuses.
pub fn load(root: &Path, tree: &Tree) -> Vec<Plant> {
    let mut plants = Vec::new();
    for file in tree.files(root, "plants") {
        let Some((id, name)) = plant_path(&file) else { continue };
        let text = tree.read(root, &file).unwrap_or_default();
        let header = text.lines().take_while(|l| !l.starts_with("diff --git"));
        let header: Vec<&str> = header.collect();
        let check = header.iter().find_map(|l| l.strip_prefix("check:"));
        let invariant = header.iter().find_map(|l| l.strip_prefix("invariant:"));
        let by = header.iter().find_map(|l| l.strip_prefix("by:"));
        plants.push(Plant {
            id: id.to_string(),
            name: name.to_string(),
            check: check.unwrap_or_default().trim().to_string(),
            invariant: invariant.map(|i| i.trim().to_string()),
            by: by.map(str::trim).filter(|b| !b.is_empty()).map(str::to_string),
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

/// A worktree and the build directory its plants share.
struct Bench {
    worktree: PathBuf,
    target: PathBuf,
    seeds: String,
    /// How many seeds a run must have repeated to answer for a scenario here: the sample `checks/60-dst` asks
    /// for at this commit, or the seeds it runs twice.
    twice_first: Option<u64>,
}

impl Bench {
    /// The slot's worktree at this commit, in this tree's own git directory, so it goes when the tree
    /// does. It stays at one path between runs, since a crate's build is keyed by where it lies, and
    /// a new path would rebuild every crate of ours.
    fn new(root: &Path, slot: usize, head: &str) -> Result<Bench> {
        // Beside the tree's own build output, never in it: cargo would take a plant's build as fresh.
        // One directory per tree, or every agent's plants wait on every other's.
        let (_, build_output) = structure::members(root)?;
        let git_dir = git(root, &["rev-parse", "--absolute-git-dir"])?;
        let worktree = Path::new(&git_dir).join(format!("plant-worktree-{slot}"));
        let path = worktree.to_string_lossy().to_string();
        let kept = worktree.join(".git").exists()
            && git(&worktree, &["checkout", "--quiet", "--force", "--detach", head]).is_ok();
        if !kept {
            git(root, &["worktree", "prune"])?;
            fs::remove_dir_all(&worktree).ok();
            git(root, &["worktree", "add", "--quiet", "--detach", &path, head])?;
        }
        let seeds = fs::read_to_string(worktree.join("checks/dst-seeds")).unwrap_or_default();
        let script = fs::read_to_string(worktree.join("checks/60-dst")).unwrap_or_default();
        Ok(Bench {
            worktree,
            target: build_output.join("plants").join(slot.to_string()),
            seeds: seeds.trim().to_string(),
            // What a commit's 60-dst repeats, its sample or its seed count (decision 115). The continuous machine's
            // run of every seed at this commit repeats as many, and is what answers for a scenario here.
            twice_first: twice_first_in(&script).or_else(|| seeds_in(&script)),
        })
    }

    /// A program in the worktree, with a clean environment, building into the plants' directory.
    fn command(&self, program: impl AsRef<OsStr>) -> Command {
        let mut command = Command::new(program);
        clean_env(&mut command)
            .current_dir(&self.worktree)
            .env("CARGO_TARGET_DIR", &self.target)
            .env(IN_PLANT, "1")
            .env(IN_BOX, "1")
            .stdin(Stdio::null());
        command
    }

    fn is_script(&self, check: &str) -> bool {
        self.worktree.join("checks").join(check).is_file()
    }

    /// Runs a check in the worktree as it stands, and returns its exit code and output.
    fn run_check(&self, check: &str, stop_at_red: bool) -> Result<(i32, String)> {
        let mut command = if self.is_script(check) {
            self.command(self.worktree.join("checks").join(check))
        } else {
            let mut dst = self.command("cargo");
            dst.args(["run", "-q", "--locked", "-p", "temper-v2", "--", "dst", check])
                .args(["--seeds", &self.seeds, "--twice"]);
            dst
        };
        // A plant is caught by the first seed that fails, and the rest would say nothing more. Those few
        // seeds take two or three times as long at opt-level 0, and with a plant in, the scenarios build in
        // a tenth of the CPU, since so little there depends on what changed. Dependencies stay at their own
        // level, and debug assertions and overflow checks stay on.
        if stop_at_red {
            command.env(STOP_AT_RED, "1");
            if !self.is_script(check) {
                command.env("CARGO_PROFILE_DEV_OPT_LEVEL", "0");
            }
        }
        let out = command.output().map_err(|e| format!("{check}: {e}"))?;
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        Ok((out.status.code().unwrap_or(-1), text))
    }

    fn reset(&self) -> Result<()> {
        git(&self.worktree, &["reset", "--quiet", "--hard", "HEAD"])?;
        git(&self.worktree, &["clean", "--quiet", "-fd"])?;
        Ok(())
    }

    /// The check must pass without the plant, or failing with it proves nothing. What `dst` found at
    /// this commit, on all its seeds, each repeated or as many as `checks/60-dst` asks, answers for a
    /// scenario, so no scenario need run clean twice.
    fn passes_clean(&self, check: &str, results: &[DstLine]) -> Result<bool> {
        let seeds_needed = self.seeds.parse().unwrap_or(u64::MAX);
        let repeated = |l: &DstLine| l.repeated_enough(self.twice_first);
        let is_it = |l: &&DstLine| l.scenario == check && repeated(l) && l.seeds >= seeds_needed;
        let found: Vec<&DstLine> = results.iter().filter(is_it).collect();
        if !found.is_empty() {
            return Ok(found.iter().all(|l| l.clean()));
        }
        self.reset()?;
        let (code, _) = self.run_check(check, false)?;
        Ok(code == 0)
    }

    /// What the patch as applied really changed.
    fn changed(&self) -> Result<Vec<String>> {
        git(&self.worktree, &["add", "--all"])?;
        git_paths(
            &self.worktree,
            &["diff", "--cached", "--name-only", "--no-renames", "HEAD"],
        )
    }

    /// Why the patch as applied can't be a plant, judged by what it really changed.
    fn refused(&self, check: &str, changed: &[String]) -> Result<Option<String>> {
        if changed.is_empty() {
            return Ok(Some("the patch changes nothing".to_string()));
        }
        let scenario = !self.is_script(check);
        for path in changed {
            let in_list = |list: &[&str]| list.iter().any(|p| path.starts_with(p));
            if in_list(&NOT_A_PLANT) || (scenario && in_list(&SCENARIO_ITSELF)) {
                return Ok(Some(format!(
                    "it edits {path}, which judges the code and is not the code"
                )));
            }
            if is_build_setting(path) {
                return Ok(Some(format!("it edits {path}, which changes how the tree is built")));
            }
            if path == "Cargo.toml"
                && let Some(why) = self.root_manifest_refused()?
            {
                return Ok(Some(why));
            }
        }
        Ok(None)
    }

    /// In the root manifest a plant may lower a lint, and that is all: anything else there can swap
    /// the program that judges it, or drop a crate from what is checked.
    fn root_manifest_refused(&self) -> Result<Option<String>> {
        let entries = |text: &str| -> Result<Vec<(String, String)>> {
            let found = toml::entries(text).map_err(|e| format!("Cargo.toml: {e}"))?;
            let is_lint = |entry: &(String, String)| entry.0.starts_with("workspace.lints.");
            Ok(found.into_iter().filter(|entry| !is_lint(entry)).collect())
        };
        let path = self.worktree.join("Cargo.toml");
        let Ok(now) = fs::read_to_string(&path) else {
            return Ok(Some("it removes the root manifest".to_string()));
        };
        let clean = git(&self.worktree, &["show", "HEAD:Cargo.toml"])?;
        if entries(&clean)? != entries(&now).unwrap_or_default() {
            return Ok(Some("it edits the root manifest beyond its lints".to_string()));
        }
        Ok(None)
    }

    /// With the lock settled, the whole workspace must compile. A bug nothing compiles is no bug, so
    /// every file the patch changes under `crates/`, its manifests aside, must be one the compiler read.
    fn compiles(&self, changed: &[String]) -> Result<Option<String>> {
        let tree = self.worktree.canonicalize().map_err(|e| e.to_string())?;
        let reads = match structure::compiler_reads(self.command("cargo"), &tree) {
            Ok(reads) => reads,
            Err(error) => return Ok(Some(format!("it catches nothing: {error}"))),
        };
        let in_crates = |path: &&String| {
            let is_manifest = path.ends_with("Cargo.toml") || path.ends_with("Cargo.lock");
            path.starts_with("crates/") && !is_manifest && tree.join(path).exists()
        };
        let read = |path: &PathBuf| reads.values().any(|r| r.files.contains(path));
        let unread = changed.iter().filter(in_crates).find(|path| !read(&tree.join(path)));
        Ok(unread.map(|path| format!("no compiler reads {path}, so it catches nothing")))
    }

    /// A patch names no versions, since every push that changes the lock would break it: cargo
    /// settles the lock here, from what is already fetched.
    fn settles(&self) -> Result<Option<String>> {
        let settled = self
            .command("cargo")
            .args(["metadata", "--offline", "--format-version", "1"])
            .output()
            .map_err(|e| format!("cargo metadata: {e}"))?;
        if !settled.status.success() {
            return Ok(Some(failure("its dependencies do not resolve", &settled.stderr)));
        }
        Ok(None)
    }

    /// Returns the verdict word and a line saying why. `clean` says which checks pass without a plant.
    fn try_plant(&self, plant: &Plant, clean: &HashMap<String, bool>) -> Result<(&'static str, String)> {
        if !is_plain_name(&plant.check) {
            return Ok((
                "error",
                format!("its header names no check it can run: {:?}", plant.check),
            ));
        }
        if !clean.get(&plant.check).copied().unwrap_or(false) {
            let why = format!("{} does not pass without the plant", plant.check);
            return Ok(("error", why));
        }
        self.reset()?;
        let applied = git(&self.worktree, &["apply", "--whitespace=nowarn", &plant.file]);
        if let Err(error) = applied {
            return Ok(("error", format!("the patch does not apply: {error}")));
        }
        let changed = self.changed()?;
        if let Some(why) = self.refused(&plant.check, &changed)? {
            return Ok(("error", why));
        }
        if let Some(why) = self.settles()? {
            return Ok(("error", why));
        }
        let code_at_build = structure::build_time_code(&self.worktree)?;
        if let Some(what) = code_at_build.first() {
            return Ok((
                "error",
                format!("{what}, so it could write anything into its own result"),
            ));
        }
        let tree = tree_hash(&self.worktree)?;
        if let Some(why) = self.compiles(&changed)? {
            return Ok(("error", why));
        }
        let (code, text) = self.run_check(&plant.check, true)?;
        if tree_hash(&self.worktree)? != tree {
            return Ok(("error", "the tree changed while the plant built or ran".to_string()));
        }
        Ok(judged(&plant.check, plant.invariant.as_deref(), code, &text))
    }
}

/// The verdict of a run with a plant in: caught when an assertion failed (exit 1), and, for a plant filed against a
/// suite invariant, only when that invariant is the one that broke, as the storm names a failure:
/// `<invariant> (<covers>) broke: <what>`. Another invariant's break, or a judge of the simulator's own, is a miss of
/// the one the plant names.
pub fn judged(check: &str, invariant: Option<&str>, code: i32, text: &str) -> (&'static str, String) {
    let lines: Vec<&str> = text.lines().filter(|l| !l.ends_with(": ok")).collect();
    let detail = lines.join(" | ");
    match (code, invariant) {
        (1, None) => ("caught", detail),
        (1, Some(invariant)) if lines.iter().any(|l| broke(l, check, invariant)) => ("caught", detail),
        (1, Some(invariant)) => (
            "missed",
            format!("it failed, but {invariant} is not what broke: {detail}"),
        ),
        (0, _) => ("missed", "the check passes with the bug in".to_string()),
        _ => ("error", format!("exit {code}, not an assertion: {detail}")),
    }
}

/// This line is the check's own failed seed, as `temper-v2 dst` prints it (`<check> seed <n> trace <hash> FAILED:
/// <what failed>`), and what failed begins with this invariant's break, after the storm's `transition <n>: ` if it has
/// one: its name, ` (`, its covers, and `) broke: `. A break named later on the line, in another's words, or on a seed
/// that crashed, is not one.
fn broke(line: &str, check: &str, invariant: &str) -> bool {
    let Some(rest) = line.strip_prefix(&format!("{check} seed ")) else {
        return false;
    };
    let Some((seed, rest)) = rest.split_once(" trace ") else {
        return false;
    };
    let Some((hash, said)) = rest.split_once(" FAILED: ") else {
        return false;
    };
    let digits = !seed.is_empty() && seed.bytes().all(|b| b.is_ascii_digit());
    if !digits || hash.is_empty() || hash.contains(' ') {
        return false;
    }
    let after_transition = said.strip_prefix("transition ").and_then(|t| {
        let (number, tail) = t.split_once(": ")?;
        (!number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())).then_some(tail)
    });
    let said = after_transition.unwrap_or(said);
    let Some(covers) = said.strip_prefix(&format!("{invariant} (")) else {
        return false;
    };
    covers.find(") broke: ").is_some_and(|end| !covers[..end].contains('('))
}

/// One case of the plant runner's rules: what it is, the plant's check and invariant, the run's exit code and output, and
/// the verdict it must get.
type Case<'a> = (&'a str, &'a str, Option<&'a str>, i32, &'a str, &'a str);

/// The plant runner's own rules, on lines a run could print: what `plant all` counts as caught and what it refuses.
pub fn judged_cases() -> (usize, Vec<String>) {
    let failed = "a_storm_holds_every_invariant seed 3 trace h FAILED: transition 41: one_holder_at_a_position (S-LOG-01) broke: two";
    let storm = "a_storm_holds_every_invariant";
    let hyphened =
        "a_storm_holds_every_invariant seed 1 trace h FAILED: transition 3: one-holder (S-LOG-01) broke: two";
    let inside = "a_storm_holds_every_invariant seed 1 trace h FAILED: transition 3: a_log_has_no_gap () broke: \
                  its text says one_holder_at_a_position (S-LOG-01) broke: two";
    let elsewhere =
        "another_scenario seed 1 trace h FAILED: transition 3: one_holder_at_a_position (S-LOG-01) broke: two";
    let crashed = "a_storm_holds_every_invariant seed 2 CRASHED, which is not red: exit 1 with no failed assertion: \
                   x trace h FAILED: transition 3: one_holder_at_a_position (S-LOG-01) broke: two";
    let cases: [Case<'_>; 12] = [
        (
            "an assertion, for a plant that names no invariant",
            storm,
            None,
            1,
            failed,
            "caught",
        ),
        (
            "its invariant broke",
            storm,
            Some("one_holder_at_a_position"),
            1,
            failed,
            "caught",
        ),
        (
            "another invariant broke",
            storm,
            Some("a_log_has_no_gap"),
            1,
            failed,
            "missed",
        ),
        (
            "a name that ends another's",
            storm,
            Some("at_a_position"),
            1,
            failed,
            "missed",
        ),
        (
            "a name that ends another's after a hyphen",
            storm,
            Some("holder"),
            1,
            hyphened,
            "missed",
        ),
        (
            "the simulator's own judge failed it",
            storm,
            Some("one_holder_at_a_position"),
            1,
            "a_storm_holds_every_invariant seed 1 trace h FAILED: trace check: G-ACK is broken",
            "missed",
        ),
        (
            "its name, but not as a break",
            storm,
            Some("one_holder_at_a_position"),
            1,
            "a_storm_holds_every_invariant seed 1 trace h FAILED: one_holder_at_a_position (S-LOG-01) held",
            "missed",
        ),
        (
            "the check passes",
            storm,
            Some("one_holder_at_a_position"),
            0,
            "",
            "missed",
        ),
        ("a crash", storm, Some("one_holder_at_a_position"), 2, failed, "error"),
        (
            "a break named inside another invariant's words",
            storm,
            Some("one_holder_at_a_position"),
            1,
            inside,
            "missed",
        ),
        (
            "its break on another scenario's line",
            storm,
            Some("one_holder_at_a_position"),
            1,
            elsewhere,
            "missed",
        ),
        (
            "a crashed seed whose text holds a break",
            storm,
            Some("one_holder_at_a_position"),
            1,
            crashed,
            "missed",
        ),
    ];
    let mut broken = vec![];
    for (what, check, invariant, code, text, want) in cases {
        let (got, _) = judged(check, invariant, code, text);
        if got != want {
            broken.push(format!(
                "the plant runner's rules: when {what}, a plant must be {want}, and was {got}"
            ));
        }
    }
    (cases.len(), broken)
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
    let tree = Tree::At(head.clone());
    let plants = load(&root, &tree);
    let is_it = |p: &&Plant| target == "all" || p.id == target || format!("{}/{}", p.id, p.name) == target;
    let chosen: Vec<&Plant> = plants.iter().filter(is_it).collect();
    let strays = if target == "all" {
        strays(&root, &tree)
    } else {
        Vec::new()
    };
    for stray in &strays {
        println!("plant: {stray} would never run: a plant is plants/<ID>/<name>.patch, in plain words");
    }
    if chosen.is_empty() {
        println!("plant: none to run for {target}");
        return Ok(target == "all" && strays.is_empty());
    }

    // One run of plants at a time in a tree: its slots are kept at fixed paths.
    let (_, build_output) = structure::members(&root)?;
    fs::create_dir_all(build_output.join("plants")).map_err(|e| e.to_string())?;
    let lock = fs::File::create(build_output.join("plants").join("lock")).map_err(|e| e.to_string())?;
    lock.lock().map_err(|e| e.to_string())?;

    let slots = slots().min(chosen.len());
    let benches: Vec<Bench> = (0..slots)
        .map(|slot| Bench::new(&root, slot, &head))
        .collect::<Result<_>>()?;
    let results: Vec<DstLine> = fs::read_to_string(state.join("dst").join(&head))
        .unwrap_or_default()
        .lines()
        .filter_map(DstLine::parse)
        .collect();
    // Each check once, before any patch goes in, and every plant with that check reads the one answer.
    // What already passed at this commit, in this very gate, needs no second run.
    let passed = passed_at(&state, &head);
    let mut clean = HashMap::new();
    let checks: BTreeSet<&str> = chosen
        .iter()
        .map(|plant| plant.check.as_str())
        .filter(|check| is_plain_name(check))
        .collect();
    let to_run: Vec<&str> = checks
        .into_iter()
        .filter(|check| {
            let known = passed.iter().any(|name| name == check);
            if known {
                clean.insert(check.to_string(), true);
            }
            !known
        })
        .collect();
    let next_check = AtomicUsize::new(0);
    let answers = Mutex::new(Vec::new());
    thread::scope(|scope| {
        for bench in &benches {
            let (to_run, next_check, answers, results) = (&to_run, &next_check, &answers, &results);
            scope.spawn(move || {
                while let Some(check) = to_run.get(next_check.fetch_add(1, Ordering::Relaxed)) {
                    let answer = bench.passes_clean(check, results);
                    if let Ok(mut answers) = answers.lock() {
                        answers.push((check.to_string(), answer));
                    }
                }
            });
        }
    });
    for (check, answer) in answers.into_inner().unwrap_or_default() {
        clean.insert(check, answer?);
    }

    let next = AtomicUsize::new(0);
    let done = Mutex::new(Vec::new());
    thread::scope(|scope| {
        for bench in &benches {
            let (chosen, next, done, clean) = (&chosen, &next, &done, &clean);
            scope.spawn(move || {
                while let Some(plant) = chosen.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let started = Instant::now();
                    let tried = bench.try_plant(plant, clean);
                    if let Ok((verdict, why)) = &tried {
                        println!("{}/{}: {verdict} by {}: {why}", plant.id, plant.name, plant.check);
                    }
                    if let Ok(mut done) = done.lock() {
                        done.push((plant.file.clone(), tried, started.elapsed().as_secs()));
                    }
                }
            });
        }
    });
    let mut verdicts: HashMap<String, (&str, u64)> = HashMap::new();
    for (file, tried, secs) in done.into_inner().unwrap_or_default() {
        verdicts.insert(file, (tried?.0, secs));
    }

    let mut ok = strays.is_empty();
    let mut lines = String::new();
    for plant in chosen {
        let Some((verdict, secs)) = verdicts.get(&plant.file) else {
            return Err(format!("{}/{} has no verdict", plant.id, plant.name));
        };
        lines.push_str(&format!(
            "{}/{} {} {verdict} {} {secs}\n",
            plant.id,
            plant.name,
            if plant.check.is_empty() { "-" } else { &plant.check },
            now()
        ));
        ok &= *verdict == "caught";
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
