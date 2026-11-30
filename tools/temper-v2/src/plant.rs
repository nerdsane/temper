use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::env;
use std::ffi::OsStr;
use std::fs;
use std::io::Write;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex, OnceLock, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use crate::dst::{BINARY, DstLine, RAISED_TARGET, seeds_in, twice_first_in};
use crate::ledger::{Tree, suite_scenarios};
use crate::source::is_plain_name;
use crate::{
    IN_BOX, IN_PLANT, Result, SHARED_BUILD, STOP_AT_RED, clean_env, git, git_paths, is_build_setting, now, passed_at,
    repo_root, run_in_box, state_dir, structure, toml, tree_hash, tree_is_commit,
};

const NOT_A_PLANT: [&str; 6] = ["checks/", "tools/", "plants/", "promises/", ".claude/", "AGENTS.md"];
const SCENARIO_ITSELF: [&str; 2] = ["scenarios/", "crates/temper-scenarios/"];
const HEADER_KEYS: [&str; 6] = ["check:", "why:", "invariant:", "by:", "line:", "seeds:"];
/// The verdict of a plant that names no line and no invariant when its check exits 1: red, but nothing shows the plant's
/// bug is what failed it, so it is never caught and no row counts it.
pub const UNCONFIRMED: &str = "red-reason-unconfirmed";
/// How many seeds a plant against one of the suite's storm scenarios runs on: the first this many of `checks/dst-seeds`'
/// seeds that its scenario passes on the clean tree at this commit. The lead's queue (run/board.md, 7:29 pm, 13
/// November) asked that a storm plant be judged on the seeds where the clean tree passes at that commit, since the storm
/// fails without any plant on many seeds (scenarios/suite/RED.md) and the plant tool needed it green on all 200 first,
/// which it never was. The count is this change's own: 4, one seed per core of a 4-core slot, so the plant's runs on
/// them take about one storm seed's time (at 4de3ee4bd on such a slot, seeds 0 to 11 took 20 to 179 s each, at the
/// opt-level a plant's run builds, and 2 of the 12 passed). It is pinned in this file beside `checks/dst-seeds`, as
/// that count is, since checks/dst-guards/numbers.txt pins only what its guard reads: the simulator's and the
/// scenarios' sources, not tools/. A change to it is a change under checks/.
const CLEAN_SEEDS: &str = "checks/plant-clean-seeds";
/// How long one storm seed of a plant's runs may take, in minutes, clean or planted, before it is stopped and counted
/// as no pass and no catch: a seed with no ending would hold the clean seeds below it, or a plant's verdict, forever
/// (scenarios/suite/RED.md has one with no ending in two hours). 30 is this change's own number, ten times the longest
/// seed of the 12 above, pinned beside `checks/dst-seeds` as `CLEAN_SEEDS` is.
const SEED_MINUTES: &str = "checks/plant-seed-minutes";
/// What a storm seed stopped at `SEED_MINUTES` exits with, as `timeout` would: not 0, so no pass, and not 1, so no
/// catch.
const NO_ENDING: i32 = 124;
/// The verdict of a storm plant whose scenario passed on none of the seeds tried on the clean tree: nothing could judge
/// the plant, so it is never caught and no row counts it.
pub const NO_CLEAN_SEED: &str = "no-clean-seed";
/// The verdict of a plant whose check script ended with no answer, an exit other than 0 and 1, both on the clean tree
/// and with the plant in: nothing judged it, so it is never caught and no row counts it.
pub const NO_ANSWER: &str = "no-answer";
/// The free disk, in GB, a bench keeps under its builds before it takes its next run (`Bench::room`). Each bench keeps
/// a build directory of its own, which grows through a run with each crate built again, most of it rustc's incremental
/// state: on the background checks' ws-6, four held 74 GB on 14 November with that state removed, and the machine's
/// guard, which stops the plants stage at 8 GB free, stopped it on 13 and 14 November before it wrote a verdict. 32 is
/// that guard's 8 GB and 24 more, six times the largest directory a slot there keeps for one check (47-determinism's,
/// 4.0 GB). It sets only how many benches run at once, never what one finds.
const DISK_RESERVE_GB: u64 = 32;

pub fn slots() -> usize {
    thread::available_parallelism().map_or(1, |n| (n.get() / 4).max(1))
}

/// How many storm seeds one bench runs at once: its share of the cores, as `dst` gives a plant's run.
fn seeds_at_once() -> usize {
    thread::available_parallelism().map_or(4, |n| n.get() / slots()).max(1)
}

/// A check's answer on the clean tree, which a plant is judged against.
enum Base {
    /// Its whole run: its exit code and what it said.
    Whole(i32, String),
    /// A check script that ended with no answer on the clean tree, an exit other than 0 and 1, run there once more for a
    /// plant that names a line: each run's exit and what it said.
    NoAnswer { first: (i32, String), again: (i32, String) },
    /// One of the suite's storm scenarios, or a scenario red on the clean tree: the seeds it passes on.
    Seeds(Clean),
}

/// A storm scenario's seeds on the clean tree at this commit: the first `CLEAN_SEEDS` of `checks/dst-seeds`' seeds it
/// passes on, in order, and the ones it failed on below them.
struct Clean {
    passed: Vec<u64>,
    failed: Vec<u64>,
    /// Those of them a plant run before this one answered, at this commit with this scenarios binary (`Answers`), so
    /// they did not run again.
    known: usize,
    /// The seeds that ran here, below the passes and past them.
    ran: Vec<u64>,
    /// How many seeds `checks/dst-seeds` names.
    of: u64,
    /// What the scenario said on each seed it failed on below the ones it passed. Only a failed seed's line can hold a
    /// storm plant's line, and these seeds and what each said are the same whatever ran before and however fast each
    /// ran, so the same plant at the same commit reads the same.
    said: String,
    /// The answers' keeping, by this scenarios binary, for the seed that catches a plant to run on the clean tree again.
    answers: Answers,
    secs: u64,
    /// The seeds the scenario's whole run failed on at this commit, when that is why it is judged on its seeds (empty if
    /// its run named none): none for a storm.
    whole_red: Option<Vec<u64>>,
}

impl Clean {
    fn shown(&self, check: &str, head: &str) -> String {
        let tried = self.passed.len() + self.failed.len();
        let passed = match self.passed.len() {
            0 => "on none".to_string(),
            n => format!("on seeds {}, {n}", listed(&self.passed)),
        };
        let failed = if self.failed.is_empty() {
            String::new()
        } else {
            format!("; it failed on {}", listed(&self.failed))
        };
        let known = match self.known {
            0 => String::new(),
            n => format!("; {n} of them answered by an earlier plant run at this commit and scenarios binary"),
        };
        let ran = match self.ran.len() {
            0 => "; it ran no seed here".to_string(),
            _ => format!("; it ran seeds {} here", listed(&self.ran)),
        };
        let ran = if self.answers.on {
            ran
        } else {
            format!("{ran}, and keeps no answer, since the tree it runs from is not its commit")
        };
        format!(
            "plant: {check} passes on the clean tree at {} {passed} of the {tried} seeds tried, of the {} in \
             checks/dst-seeds{failed}{known}{ran}; {} s",
            &head[..head.len().min(12)],
            self.of,
            self.secs
        )
    }
}

/// One seed's run, as `dst <scenario> --seed <n>` ended it: its exit code and everything it printed.
struct Seed {
    seed: u64,
    code: i32,
    text: String,
}

/// The clean tree's answers on a storm scenario's seeds, as the plant tool's runs left them, kept in the state directory
/// under the commit, the scenarios binary's hash and the scenario: one file a seed, its exit code on the first line and
/// what it said below, a seed stopped at `SEED_MINUTES` too, and `<seed>.again` for the run once more after a catch. An
/// answer counts only at the commit and with the binary byte for byte that gave it, so nothing stale is taken, and only
/// while the tree the plant tool runs from is its commit (`on`), so the tool that keeps and reads them is that
/// commit's, as `dst` keeps its records. Only a seed's own answers are kept: a pass (0), a failed assertion (1) and a
/// stop at the bound (`NO_ENDING`), never a crash or `dst`'s own failure (2) nor a run ended by a signal (-1).
struct Answers {
    dir: PathBuf,
    binary: String,
    on: bool,
}

/// Each kept answer's part file is named by the process and this count, so no two writers share one.
static PARTS: AtomicUsize = AtomicUsize::new(0);

fn is_an_answer(code: i32) -> bool {
    code == 0 || code == 1 || code == NO_ENDING
}

impl Answers {
    fn read(&self, name: &str) -> Option<(i32, String)> {
        if !self.on {
            return None;
        }
        let text = fs::read_to_string(self.dir.join(name)).ok()?;
        let (code, said) = text.split_once('\n')?;
        let code = code.trim().parse().ok().filter(|code| is_an_answer(*code))?;
        Some((code, said.to_string()))
    }

    /// Every seed answered, by its number.
    fn seeds(&self) -> BTreeMap<u64, Seed> {
        let mut found = BTreeMap::new();
        for entry in fs::read_dir(&self.dir).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let Ok(seed) = name.parse::<u64>() else { continue };
            if let Some((code, text)) = self.read(&name) {
                found.insert(seed, Seed { seed, code, text });
            }
        }
        found
    }

    /// Keeps a run's answer, written whole to disk before it takes its name, so a crash never leaves part of one.
    fn keep(&self, name: &str, run: &Seed) -> Result<()> {
        if !self.on || !is_an_answer(run.code) {
            return Ok(());
        }
        fs::create_dir_all(&self.dir).map_err(|e| format!("{}: {e}", self.dir.display()))?;
        let count = PARTS.fetch_add(1, Ordering::Relaxed);
        let part = self.dir.join(format!("{name}.part-{}-{count}", std::process::id()));
        let wrote = fs::File::create(&part).and_then(|mut file| {
            file.write_all(format!("{}\n{}", run.code, run.text).as_bytes())?;
            file.sync_all()
        });
        wrote.map_err(|e| format!("{}: {e}", part.display()))?;
        fs::rename(&part, self.dir.join(name)).map_err(|e| e.to_string())
    }
}

/// The free space, in GB, of the file system that holds `dir` (or the nearest directory above it that exists), as `df`
/// says it: `None` when `df` gives no answer, which holds no bench back.
fn free_gb(dir: &Path) -> Option<u64> {
    let at = dir.ancestors().find(|dir| dir.is_dir())?;
    let out = Command::new("df")
        .arg("-Pk")
        .arg(at)
        .stdin(Stdio::null())
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let kb: u64 = text.lines().nth(1)?.split_whitespace().nth(3)?.parse().ok()?;
    Some(kb / (1024 * 1024))
}

/// Removes each `incremental` directory in a build directory, down to five levels (a check's own builds keep theirs at
/// `checks/<check>/debug/incremental`), never inside what cargo keeps of its outputs (`deps`, `build`, `.fingerprint`).
/// rustc keeps only how to compile again faster there: a build without it builds the same.
fn forget_incremental(dir: &Path, depth: usize) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let Ok(kind) = entry.file_type() else { continue };
        if !kind.is_dir() {
            continue;
        }
        if name == "incremental" {
            fs::remove_dir_all(entry.path()).ok();
        } else if depth < 4 && !matches!(name.to_str(), Some("deps" | "build" | ".fingerprint")) {
            forget_incremental(&entry.path(), depth + 1);
        }
    }
}

fn listed(seeds: &[u64]) -> String {
    let words: Vec<String> = seeds.iter().map(u64::to_string).collect();
    match words.split_last() {
        None => String::new(),
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
    }
}

/// The first `want` seeds below `of` that passed, in order, and the ones that failed below them: each seed as an
/// earlier run at this commit answered it (`known`) or as it ran here. It stops at the first seed with no answer yet, so
/// a seed that ends sooner never stands in for a lower one still running, and the seeds are the same however fast each
/// ran.
fn first_passes(of: u64, want: usize, known: &BTreeMap<u64, bool>, ran: &[Seed]) -> (Vec<u64>, Vec<u64>) {
    let (mut passed, mut failed) = (Vec::new(), Vec::new());
    for seed in 0..of {
        if passed.len() >= want {
            break;
        }
        let here = ran.iter().find(|run| run.seed == seed).map(|run| run.code == 0);
        match known.get(&seed).copied().or(here) {
            Some(true) => passed.push(seed),
            Some(false) => failed.push(seed),
            None => break,
        }
    }
    (passed, failed)
}

/// Whether a seed, and every one above it, need not run: `want` seeds below it have passed already, here or in an
/// earlier plant run (`known`). Seeds start in order, so each seed below it has started, and once those still going
/// end, `first_passes` has its seeds below this one whatever they say. A pass answered above a seed with no answer yet
/// stops nothing.
fn start_no_more(seed: u64, want: usize, known: &BTreeMap<u64, bool>, ran: &[Seed]) -> bool {
    let known_passes = known.iter().filter(|(at, passed)| **at < seed && **passed);
    let passes_here = ran
        .iter()
        .filter(|run| run.seed < seed && run.code == 0 && !known.contains_key(&run.seed));
    known_passes.count().saturating_add(passes_here.count()) >= want
}

pub struct Plant {
    pub id: String,
    pub name: String,
    pub file: String,
    pub check: String,
    pub invariant: Option<String>,
    pub line: Option<String>,
    pub by: Option<String>,
    /// A storm plant's seeds that reach its case, as its header line `seeds:` names them: each is judged beside the
    /// clean seeds, whatever they are at that commit, so a plant reached only past them is never missed for that.
    pub seeds: Option<String>,
}

fn plant_path(file: &str) -> Option<(&str, &str)> {
    let parts: Vec<&str> = file.split('/').collect();
    let ["plants", id, patch] = parts[..] else { return None };
    let name = patch.strip_suffix(".patch")?;
    (is_plain_name(id) && is_plain_name(name)).then_some((id, name))
}

pub fn strays(root: &Path, tree: &Tree) -> Vec<String> {
    let files = tree.files(root, "plants").into_iter();
    files.filter(|file| plant_path(file).is_none()).collect()
}

pub fn load(root: &Path, tree: &Tree) -> Vec<Plant> {
    let mut plants = Vec::new();
    for file in tree.files(root, "plants") {
        let Some((id, name)) = plant_path(&file) else { continue };
        let text = tree.read(root, &file).unwrap_or_default();
        let header = text.lines().take_while(|l| !l.starts_with("diff --git"));
        let header: Vec<&str> = header.collect();
        let check = header.iter().find_map(|l| l.strip_prefix("check:"));
        let invariant = header.iter().find_map(|l| l.strip_prefix("invariant:"));
        let line = header.iter().find_map(|l| l.strip_prefix("line:"));
        let by = header.iter().find_map(|l| l.strip_prefix("by:"));
        let seeds = header.iter().find_map(|l| l.strip_prefix("seeds:"));
        plants.push(Plant {
            id: id.to_string(),
            name: name.to_string(),
            check: check.unwrap_or_default().trim().to_string(),
            invariant: invariant.map(|i| i.trim().to_string()),
            line: line.map(|l| l.trim().to_string()),
            by: by.map(str::trim).filter(|b| !b.is_empty()).map(str::to_string),
            seeds: seeds.map(|s| s.trim().to_string()),
            file,
        });
    }
    plants
}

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

struct Bench {
    worktree: PathBuf,
    target: PathBuf,
    seeds: String,
    twice_first: Option<u64>,
    state: PathBuf,
    head: String,
    /// Whether the tree the plant tool runs from is its commit, so that it keeps and reads clean answers (`Answers`).
    answers_on: bool,
}

impl Bench {
    fn new(root: &Path, slot: usize, head: &str, answers_on: bool) -> Result<Bench> {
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
            twice_first: twice_first_in(&script).or_else(|| seeds_in(&script)),
            state: state_dir(root)?,
            head: head.to_string(),
            answers_on,
        })
    }

    fn command(&self, program: impl AsRef<OsStr>) -> Command {
        let mut command = Command::new(program);
        clean_env(&mut command)
            .current_dir(&self.worktree)
            .env("CARGO_TARGET_DIR", &self.target)
            .env(IN_PLANT, "1")
            .env(IN_BOX, "1")
            .stdin(Stdio::null());
        // The bench's target is where its checks share their builds, as `check` names a tree's target to the tree's
        // checks (`run_boxed`): a crate the bench's checks build with one set of features compiles once on the bench,
        // where a check that builds in a directory of its own (`$libs`) compiled it there again, and a check that built
        // in the bench's target keeps its final outputs in `checks/<name>` under it, as under `check`.
        command.env(SHARED_BUILD, &self.target);
        command
    }

    /// Whether this bench takes its next run: yes while the disk under its builds has `DISK_RESERVE_GB` free. Below
    /// that, it first empties its own builds' incremental state, which only how fast a later build goes reads; still
    /// below, it takes no more work, unless it is the last of the benches still working (`working`), so a run always
    /// ends. Which plant runs on which bench changes no verdict.
    fn room(&self, slot: usize, working: &AtomicUsize) -> bool {
        let enough = |free: Option<u64>| free.is_none_or(|free| free >= DISK_RESERVE_GB);
        if enough(free_gb(&self.target)) {
            return true;
        }
        forget_incremental(&self.target, 0);
        let free = free_gb(&self.target);
        if enough(free) {
            println!("plant: bench {slot} emptied its builds' incremental state, under {DISK_RESERVE_GB} GB free");
            return true;
        }
        let last = working
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |n| (n > 1).then(|| n - 1))
            .is_err();
        if !last {
            println!(
                "plant: bench {slot} takes no more work: {} GB free with its incremental state gone, under {DISK_RESERVE_GB}",
                free.unwrap_or_default()
            );
        }
        last
    }

    fn is_script(&self, check: &str) -> bool {
        self.worktree.join("checks").join(check).is_file()
    }

    fn run_check(&self, check: &str, stop_at_red: bool) -> Result<(i32, String)> {
        let mut command = if self.is_script(check) {
            self.command(self.worktree.join("checks").join(check))
        } else {
            let mut dst = self.command("cargo");
            dst.args(["run", "-q", "--locked", "-p", "temper-v2", "--", "dst", check])
                .args(["--seeds", &self.seeds, "--twice"]);
            dst
        };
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

    /// A check's answer on the clean tree, which its plants are judged against: a storm's seeds, or the check's whole
    /// run. A scenario red on the clean tree is judged as a storm is, on the seeds it passes on there, so one red seed
    /// (a known red in RED.md, or one no gate has run yet) never leaves every plant of it unjudged. A script with no
    /// answer on the clean tree runs there once more for a line plant, so that a timeout or a stop under load is never
    /// what the plant is held to.
    fn clean_answer(&self, check: &str, results: &[DstLine], storm: bool, by_line: bool) -> Result<Base> {
        if storm {
            return self.clean_seeds(check).map(Base::Seeds);
        }
        let (code, said, whole_red) = self.base(check, results)?;
        let first = (code, said);
        if first.0 == 1 && !self.is_script(check) {
            let seeded = self.clean_seeds(check)?;
            let whole_red = Some(whole_red);
            return Ok(Base::Seeds(Clean { whole_red, ..seeded }));
        }
        if first.0 == 0 || first.0 == 1 || !by_line || !self.is_script(check) {
            return Ok(Base::Whole(first.0, first.1));
        }
        self.reset()?;
        let again = self.run_check(check, false)?;
        Ok(Base::NoAnswer { first, again })
    }

    /// The check's whole run on the clean tree: its exit, what it said, and the seeds it failed on.
    fn base(&self, check: &str, results: &[DstLine]) -> Result<(i32, String, Vec<u64>)> {
        let seeds_needed = self.seeds.parse().unwrap_or(u64::MAX);
        let repeated = |l: &DstLine| l.repeated_enough(self.twice_first);
        let is_it = |l: &&DstLine| l.scenario == check && repeated(l) && l.seeds >= seeds_needed;
        let found: Vec<&DstLine> = results.iter().filter(is_it).collect();
        if !found.is_empty() {
            let lists = found.iter().flat_map(|l| [&l.assertion, &l.crash, &l.mismatch]);
            let red: BTreeSet<u64> = lists.flatten().copied().collect();
            return Ok((i32::from(!red.is_empty()), String::new(), red.into_iter().collect()));
        }
        self.reset()?;
        let (code, said) = self.run_check(check, false)?;
        let red = red_seeds(check, &said);
        Ok((code, said, red))
    }

    /// A count kept in a file under `checks/` at this commit, as `checks/dst-seeds` keeps the seeds'.
    fn count(&self, file: &str) -> Result<u64> {
        let text = fs::read_to_string(self.worktree.join(file)).map_err(|e| format!("{file}: {e}"))?;
        text.trim()
            .parse()
            .map_err(|_| format!("{file}: {:?} is not a count", text.trim()))
    }

    /// Where a plant's run has `dst` build the scenarios binary.
    fn raised(&self) -> PathBuf {
        self.target.join(RAISED_TARGET)
    }

    /// Builds what a seed's run builds, the plant tool and the scenarios binary, each as `run_seed`'s `cargo run` and
    /// `dst` build them, so that no seed's time bound counts a build.
    fn build_for_seeds(&self) -> Result<()> {
        let built = self
            .command("cargo")
            .args(["build", "-q", "--locked", "-p", "temper-v2"])
            .env("CARGO_PROFILE_DEV_OPT_LEVEL", "0")
            .output()
            .map_err(|e| format!("cargo build: {e}"))?;
        if !built.status.success() {
            return Err(failure("the plant tool did not build", &built.stderr));
        }
        crate::dst::build(&self.worktree, &self.raised(), true)
    }

    /// The hash of the scenarios binary as it is built now.
    fn binary_hash(&self) -> Result<String> {
        let built = self.raised().join("debug").join(BINARY);
        git(
            &self.worktree,
            &["hash-object", "--no-filters", &built.to_string_lossy()],
        )
    }

    fn answers(&self, check: &str, binary: &str) -> Answers {
        Answers {
            dir: self.state.join("plant-seeds").join(&self.head).join(binary).join(check),
            binary: binary.to_string(),
            on: self.answers_on,
        }
    }

    /// A storm scenario on the clean tree: its seeds in order until `CLEAN_SEEDS` have passed. The scenarios binary is
    /// built first, as `dst` builds it for a plant's run, so that no seed's time bound counts the build, and a seed a
    /// plant run before this one answered at this commit with that binary byte for byte (`Answers`) is taken as it
    /// left it, with what it said; every seed that ends here is kept so too.
    fn clean_seeds(&self, check: &str) -> Result<Clean> {
        let started = Instant::now();
        let of = self.count("checks/dst-seeds")?;
        let want = usize::try_from(self.count(CLEAN_SEEDS)?).unwrap_or(usize::MAX);
        self.reset()?;
        self.build_for_seeds()?;
        let answers = self.answers(check, &self.binary_hash()?);
        let earlier = answers.seeds();
        let known: BTreeMap<u64, bool> = earlier.iter().map(|(seed, run)| (*seed, run.code == 0)).collect();
        let to_run: Vec<u64> = (0..of).filter(|seed| !known.contains_key(seed)).collect();
        let skip = |seed: u64, ran: &[Seed]| start_no_more(seed, want, &known, ran);
        let enough = |ran: &[Seed]| first_passes(of, want, &known, ran).0.len() >= want;
        let ran = self.run_seeds(check, &to_run, skip, enough, Some(&answers))?;
        let (passed, failed) = first_passes(of, want, &known, &ran);
        let text_of = |seed: &u64| {
            let here = ran.iter().find(|run| run.seed == *seed);
            here.or_else(|| earlier.get(seed)).map(|run| run.text.as_str())
        };
        let said: Vec<&str> = failed.iter().filter_map(text_of).collect();
        Ok(Clean {
            known: passed
                .iter()
                .chain(&failed)
                .filter(|seed| known.contains_key(*seed))
                .count(),
            ran: ran.iter().map(|run| run.seed).collect(),
            said: said.join("\n"),
            passed,
            failed,
            of,
            answers,
            secs: started.elapsed().as_secs(),
            whole_red: None,
        })
    }

    /// Runs `dst <check> --seed <n>` for each of `seeds`, in order, as many at once as `seeds_at_once`, until `enough`
    /// holds of the runs that have ended: then it starts no more and stops the ones still going, which it leaves out. It
    /// starts no seed for which `skip` holds, nor any after it. With `keep`, each run that ends is kept there as it
    /// ends, once the scenarios binary is still the one those answers are kept under.
    fn run_seeds(
        &self,
        check: &str,
        seeds: &[u64],
        skip: impl Fn(u64, &[Seed]) -> bool + Sync,
        enough: impl Fn(&[Seed]) -> bool + Sync,
        keep: Option<&Answers>,
    ) -> Result<Vec<Seed>> {
        let bound = Duration::from_secs(self.count(SEED_MINUTES)?.saturating_mul(60));
        let next = AtomicUsize::new(0);
        let stop = AtomicBool::new(enough(&[]));
        let ended: Mutex<Vec<Seed>> = Mutex::new(Vec::new());
        let errors: Mutex<Vec<String>> = Mutex::new(Vec::new());
        thread::scope(|scope| {
            for _ in 0..seeds_at_once().min(seeds.len()) {
                let (next, stop, ended, errors, enough, skip) = (&next, &stop, &ended, &errors, &enough, &skip);
                scope.spawn(move || {
                    let failed = |error: String| {
                        if let Ok(mut errors) = errors.lock() {
                            errors.push(error);
                        }
                        stop.store(true, Ordering::Relaxed);
                    };
                    while !stop.load(Ordering::Relaxed) {
                        let Some(&seed) = seeds.get(next.fetch_add(1, Ordering::Relaxed)) else {
                            return;
                        };
                        if ended.lock().is_ok_and(|ended| skip(seed, &ended)) {
                            return;
                        }
                        let run = match self.run_seed(check, seed, stop, bound) {
                            Ok(Some(run)) => run,
                            Ok(None) => return,
                            Err(error) => return failed(error),
                        };
                        if let Some(answers) = keep
                            && let Err(error) = self.keep(answers, &seed.to_string(), &run)
                        {
                            return failed(error);
                        }
                        if let Ok(mut ended) = ended.lock() {
                            ended.push(run);
                            if enough(&ended) {
                                stop.store(true, Ordering::Relaxed);
                            }
                        }
                    }
                });
            }
        });
        if let Some(error) = errors.into_inner().unwrap_or_default().into_iter().next() {
            return Err(error);
        }
        let mut ended = ended.into_inner().unwrap_or_default();
        ended.sort_by_key(|run| run.seed);
        Ok(ended)
    }

    /// Keeps a clean run's answer, under the scenarios binary it is kept for, only while the binary built is still that
    /// one byte for byte.
    fn keep(&self, answers: &Answers, name: &str, run: &Seed) -> Result<()> {
        let now = self.binary_hash()?;
        if now != answers.binary {
            return Err(format!(
                "the scenarios binary changed while the clean seeds ran, from {} to {now}, so their answers are not kept",
                answers.binary
            ));
        }
        answers.keep(name, run)
    }

    /// One seed of a storm scenario, as the plant's own run builds it, in its own process group so that `stop` ends
    /// all of it: `None` when it was stopped. One still going after `bound` is stopped too, and ends `NO_ENDING`.
    fn run_seed(&self, check: &str, seed: u64, stop: &AtomicBool, bound: Duration) -> Result<Option<Seed>> {
        fs::create_dir_all(&self.target).map_err(|e| e.to_string())?;
        let out = self.target.join(format!("seed-{seed}.out"));
        let file = fs::File::create(&out).map_err(|e| format!("{}: {e}", out.display()))?;
        let err = file.try_clone().map_err(|e| e.to_string())?;
        let mut command = self.command("cargo");
        command
            .args([
                "run",
                "-q",
                "--locked",
                "-p",
                "temper-v2",
                "--",
                "dst",
                check,
                "--seed",
                &seed.to_string(),
            ])
            .env("CARGO_PROFILE_DEV_OPT_LEVEL", "0")
            .stdout(file)
            .stderr(err)
            .process_group(0);
        let started = Instant::now();
        let mut child = command.spawn().map_err(|e| format!("{check} seed {seed}: {e}"))?;
        let end = |child: &mut std::process::Child| {
            let group = format!("-{}", child.id());
            Command::new("kill").args(["-KILL", "--", &group]).status().ok();
            child.wait().ok();
            fs::remove_file(&out).ok();
        };
        let status = loop {
            if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
                break status;
            }
            if stop.load(Ordering::Relaxed) {
                end(&mut child);
                return Ok(None);
            }
            if started.elapsed() > bound {
                end(&mut child);
                let minutes = bound.as_secs() / 60;
                return Ok(Some(Seed {
                    seed,
                    code: NO_ENDING,
                    text: format!(
                        "{check} seed {seed} had no ending within {minutes} minutes ({SEED_MINUTES}), so it was stopped"
                    ),
                }));
            }
            thread::sleep(Duration::from_secs(1));
        };
        let text = fs::read_to_string(&out).unwrap_or_default();
        fs::remove_file(&out).ok();
        Ok(Some(Seed {
            seed,
            code: status.code().unwrap_or(-1),
            text,
        }))
    }

    /// A storm plant's runs: its scenario with the patch in, on each of the clean tree's seeds in order, until the
    /// lowest seed that catches it has caught it with every seed below it ended, so that the seed is the same however
    /// fast each ran. That seed then runs once more, and counts only when it ends the same way at the same trace, as
    /// `--twice` holds a seed; and once more on the clean tree, in `try_plant`. The seed is returned with the verdict.
    fn on_seeds(&self, plant: &Plant, seeds: &[u64]) -> Result<(&'static str, String, Option<u64>)> {
        let (check, invariant, line) = (plant.check.as_str(), plant.invariant.as_deref(), plant.line.as_deref());
        let catches = |run: &Seed| judged(check, true, invariant, line, run.code, &run.text).0 == "caught";
        let first_catch = |ended: &[Seed]| -> Option<u64> {
            for seed in seeds {
                match ended.iter().find(|run| run.seed == *seed) {
                    None => return None,
                    Some(run) if catches(run) => return Some(*seed),
                    Some(_) => {}
                }
            }
            None
        };
        if let Err(error) = self.build_for_seeds() {
            return Ok(("error", format!("with the plant in, {error}"), None));
        }
        let runs = self.run_seeds(check, seeds, |_, _| false, |ended| first_catch(ended).is_some(), None)?;
        let (verdict, why) = judged_on_seeds(check, invariant, line, seeds, &runs);
        let Some(seed) = first_catch(&runs) else {
            return Ok((verdict, why, None));
        };
        let said = |run: &Seed| (run.code, seed_line(&run.text, check, run.seed));
        let first = runs.iter().find(|run| run.seed == seed).map(said);
        let again = self.run_seeds(check, &[seed], |_, _| false, |_| false, None)?;
        let second = again.first().map(said);
        if first == second {
            return Ok((verdict, why, Some(seed)));
        }
        let why = format!("seed {seed} caught it, and ran again another way: {first:?} then {second:?}; {why}");
        Ok(("error", why, None))
    }

    /// The seeds a storm plant names as reaching its case (its header line `seeds:`), each on the clean tree at this
    /// commit: one the clean seeds did not answer runs there now, kept as they are. Each must pass there, since a seed
    /// the clean tree fails can't tell the plant; a seed the clean tree failed, one `checks/dst-seeds` does not name, a
    /// word that is no seed and a line that names none are each an error, which the outer `Result` never is.
    fn reaching(&self, check: &str, text: &str, clean: &Clean) -> Result<std::result::Result<Vec<u64>, String>> {
        let mut named = Vec::new();
        for word in text.split([' ', ',']).filter(|word| !word.is_empty()) {
            match word.parse::<u64>() {
                Ok(seed) if seed < clean.of => named.push(seed),
                Ok(seed) => {
                    return Ok(Err(format!(
                        "it names seed {seed}, and checks/dst-seeds names {} seeds",
                        clean.of
                    )));
                }
                Err(_) => {
                    return Ok(Err(format!(
                        "its header line `seeds:` holds {word:?}, which is no seed"
                    )));
                }
            }
        }
        named.sort_unstable();
        named.dedup();
        if named.is_empty() {
            return Ok(Err("its header line `seeds:` names no seed".to_string()));
        }
        if let Some(seed) = named.iter().find(|seed| clean.failed.contains(seed)) {
            return Ok(Err(format!(
                "it names seed {seed}, which fails on the clean tree, so that seed can't tell the plant"
            )));
        }
        let earlier = clean.answers.seeds();
        let answered = |seed: &u64| clean.passed.contains(seed) || earlier.contains_key(seed);
        let to_run: Vec<u64> = named.iter().copied().filter(|seed| !answered(seed)).collect();
        let mut ran = Vec::new();
        if !to_run.is_empty() {
            self.reset()?;
            self.build_for_seeds()?;
            ran = self.run_seeds(check, &to_run, |_, _| false, |_| false, Some(&clean.answers))?;
        }
        for seed in &named {
            if clean.passed.contains(seed) {
                continue;
            }
            let run = ran.iter().find(|run| run.seed == *seed).or_else(|| earlier.get(seed));
            match run {
                Some(run) if run.code == 0 => {}
                run => {
                    let said = run.map_or_else(|| "no answer".to_string(), |run| seed_line(&run.text, check, *seed));
                    return Ok(Err(format!(
                        "it names seed {seed}, which does not pass on the clean tree, so that seed can't tell the \
                         plant: {said}"
                    )));
                }
            }
        }
        Ok(Ok(named))
    }

    fn changed(&self) -> Result<Vec<String>> {
        git(&self.worktree, &["add", "--all"])?;
        git_paths(
            &self.worktree,
            &["diff", "--cached", "--name-only", "--no-renames", "HEAD"],
        )
    }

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

    fn try_plant(&self, plant: &Plant, base: Option<&Base>) -> Result<(&'static str, String)> {
        if !is_plain_name(&plant.check) {
            return Ok((
                "error",
                format!("its header names no check it can run: {:?}", plant.check),
            ));
        }
        let Some(base) = base else {
            return Ok(("error", format!("{} has no answer without the plant", plant.check)));
        };
        let Ok(patch) = git(&self.worktree, &["show", &format!("HEAD:{}", plant.file)]) else {
            return Ok(("error", format!("{} does not read at this commit", plant.file)));
        };
        let named = match (plant.seeds.as_deref(), base) {
            (None, _) => Vec::new(),
            (Some(text), Base::Seeds(clean)) => match self.reaching(&plant.check, text, clean)? {
                Ok(named) => named,
                Err(why) => return Ok(("error", why)),
            },
            (Some(_), _) => {
                return Ok((
                    "error",
                    format!(
                        "it names seeds, but {} is no storm and passes on the clean tree, and only a plant judged on seeds runs on seeds",
                        plant.check
                    ),
                ));
            }
        };
        self.reset()?;
        let scenario = !self.is_script(&plant.check);
        let unfit = match base {
            Base::Whole(base_code, base_said) => before_the_plant(plant, scenario, *base_code, base_said, &patch),
            Base::NoAnswer { first, again } => unfit_after_no_answer(plant, first, again, &patch),
            Base::Seeds(clean) => unfit_line(plant, &clean.said, &patch),
        };
        if let Some(why) = unfit {
            return Ok(("error", why));
        }
        if let Base::Seeds(clean) = base
            && clean.passed.is_empty()
            && named.is_empty()
        {
            return Ok((
                NO_CLEAN_SEED,
                format!(
                    "{} passes on none of the {} seeds tried on the clean tree, so no seed can judge the plant",
                    plant.check,
                    clean.failed.len()
                ),
            ));
        }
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
        let (invariant, line) = (plant.invariant.as_deref(), plant.line.as_deref());
        let (verdict, caught_on) = match base {
            Base::Whole(base_code, base_said) => {
                let (code, text) = self.run_check(&plant.check, true)?;
                let verdict = match kept_the_base(&plant.check, *base_code, base_said, &text) {
                    Some(why) => ("error", why),
                    None => judged(&plant.check, scenario, invariant, line, code, &text),
                };
                (verdict, None)
            }
            Base::NoAnswer { again, .. } => {
                // Run as the clean runs were, not stopping a scenario inside it at its first red seed, so that what
                // it says before the clean run's stop can be held to theirs.
                let (code, text) = self.run_check(&plant.check, false)?;
                let verdict = match kept_before_the_stop(&plant.check, &again.1, &text) {
                    Some(why) => ("error", format!("{} | {why}", no_answer_said(again))),
                    None => {
                        let verdict = judged(&plant.check, scenario, invariant, line, code, &text);
                        beside_no_answer(again, code, &text, verdict)
                    }
                };
                (verdict, None)
            }
            Base::Seeds(clean) => {
                let seeds: BTreeSet<u64> = clean.passed.iter().chain(&named).copied().collect();
                let seeds: Vec<u64> = seeds.into_iter().collect();
                let (verdict, why, seed) = self.on_seeds(plant, &seeds)?;
                let why = match (verdict, named.is_empty()) {
                    ("missed", false) => format!("its named seeds {} reach it no more: {why}", listed(&named)),
                    _ => why,
                };
                let red = clean.whole_red.as_deref().map(|red| match red {
                    [] => "seeds it did not name".to_string(),
                    red => listed(red),
                });
                let why = match red {
                    None => why,
                    Some(red) => format!("judged on seeds {}; clean tree red on {}: {why}", listed(&seeds), red),
                };
                ((verdict, why), seed)
            }
        };
        if tree_hash(&self.worktree)? != tree {
            return Ok(("error", "the tree changed while the plant built or ran".to_string()));
        }
        let Some(seed) = caught_on else {
            return Ok(verdict);
        };
        // The seed that caught it, on the clean tree once more, so that its pass there rests on two runs: this run, or one
        // a plant run before this one made at this commit with this scenarios binary.
        let Base::Seeds(clean) = base else {
            return Ok(verdict);
        };
        let again = format!("{seed}.again");
        let (clean, how) = match clean.answers.read(&again) {
            Some((code, text)) => (
                vec![Seed { seed, code, text }],
                "as a plant run before this one ran it at this commit and scenarios binary",
            ),
            None => {
                self.reset()?;
                self.build_for_seeds()?;
                let ran = self.run_seeds(&plant.check, &[seed], |_, _| false, |_| false, None)?;
                if let Some(run) = ran.first()
                    && self.binary_hash()? == clean.answers.binary
                {
                    clean.answers.keep(&again, run)?;
                }
                (ran, "run here")
            }
        };
        match clean.first() {
            Some(run) if run.code == 0 => Ok((
                verdict.0,
                format!("{} | seed {seed} passed on the clean tree once more, {how}", verdict.1),
            )),
            run => {
                let said = run.map(|run| seed_line(&run.text, &plant.check, seed));
                Ok((
                    "error",
                    format!(
                        "seed {seed} caught it, and on the clean tree once more it did not pass: {said:?}; {}",
                        verdict.1
                    ),
                ))
            }
        }
    }
}

/// A storm plant's verdict from its runs on the clean tree's seeds (`seeds`; `runs`, the ones that ended): caught when
/// its invariant broke, or its line was said, on one of them, as `judged` reads one seed's run; missed when no seed broke
/// it. A seed where something else failed first is cut short by that, which is no catch. A crash is an error, as it is
/// for a whole run.
fn judged_on_seeds(
    check: &str,
    invariant: Option<&str>,
    line: Option<&str>,
    seeds: &[u64],
    runs: &[Seed],
) -> (&'static str, String) {
    let mut verdicts = Vec::new();
    let mut said = Vec::new();
    for &seed in seeds {
        let Some(run) = runs.iter().find(|run| run.seed == seed) else {
            said.push(format!("seed {seed}: stopped, as another seed caught it"));
            continue;
        };
        let (verdict, _) = judged(check, true, invariant, line, run.code, &run.text);
        let shown = seed_line(&run.text, check, seed);
        said.push(match (verdict, run.code) {
            ("missed", 0) => format!("seed {seed}: passed with the plant in"),
            ("missed", _) => format!("seed {seed}: cut short by {}: {shown}", what_broke(&shown, check)),
            (verdict, _) => format!("seed {seed}: {verdict}: {shown}"),
        });
        verdicts.push(verdict);
    }
    let order = ["caught", UNCONFIRMED, "error"];
    let verdict = order.into_iter().find(|v| verdicts.contains(v)).unwrap_or("missed");
    (
        verdict,
        format!("on the clean tree's seeds {}: {}", listed(seeds), said.join(" | ")),
    )
}

/// The line `dst` printed of this seed, or, with none, the last line it printed.
fn seed_line(text: &str, check: &str, seed: u64) -> String {
    let of_it = format!("{check} seed {seed} ");
    let mut lines = text.lines().filter(|l| !l.trim().is_empty());
    let found = text.lines().find(|l| l.starts_with(&of_it));
    found.or_else(|| lines.next_back()).unwrap_or_default().to_string()
}

/// What failed a seed first, from its failed seed's line: the invariant that broke, by its name, or else what the
/// scenario said.
fn what_broke(line: &str, check: &str) -> String {
    let Some(said) = failed_seed(line, check) else {
        return line.to_string();
    };
    let said = after_transition(said);
    let named = said
        .split_once(" (")
        .filter(|(name, rest)| is_plain_name(name) && BROKE.iter().any(|words| rest.contains(words)));
    named.map_or_else(|| said.to_string(), |(name, _)| name.to_string())
}

pub fn before_the_plant(plant: &Plant, scenario: bool, base_code: i32, base_said: &str, patch: &str) -> Option<String> {
    let check = &plant.check;
    match base_code {
        0 => {}
        1 if scenario => {
            return Some(format!(
                "{check} does not pass without the plant, and a scenario's run stops at its first red seed"
            ));
        }
        1 if plant.line.is_none() => {
            return Some(format!(
                "{check} does not pass without the plant, so only a line it does not say without the plant can judge \
                 it, and this plant names none"
            ));
        }
        1 => {}
        code => {
            return Some(format!(
                "{check} fails without the plant, and not on an assertion: exit {code}"
            ));
        }
    }
    unfit_line(plant, base_said, patch)
}

/// Whether a line plant can be judged on a check script that ended with no answer on the clean tree (`first`), an exit
/// other than 0 and 1, and then once more there (`again`). That exit says only where the clean run stopped, so the two
/// runs must stop the same way, at the same last line, or neither stands as the clean run: a timeout or a stop under
/// load is never what the plant is held to. The plant's line must be one neither run says, as `unfit_line` holds it.
pub fn unfit_after_no_answer(
    plant: &Plant,
    first: &(i32, String),
    again: &(i32, String),
    patch: &str,
) -> Option<String> {
    let check = &plant.check;
    if plant.line.is_none() {
        return Some(format!(
            "{check} fails without the plant, and not on an assertion: exit {}",
            first.0
        ));
    }
    let (one, two) = (last_said(&first.1), last_said(&again.1));
    if first.0 != again.0 || one != two {
        return Some(format!(
            "{check} ended with no answer on the clean tree, and once more there it ended another way: exit {} at \
             {one:?}, then exit {} at {two:?}, so neither run stands as the clean one",
            first.0, again.0
        ));
    }
    unfit_line(plant, &format!("{}\n{}", first.1, again.1), patch)
}

/// The last line a run said that is not empty and not `: ok`.
fn last_said(text: &str) -> &str {
    let mut said = text.lines().filter(|l| !l.trim().is_empty() && !l.ends_with(": ok"));
    said.next_back().unwrap_or_default()
}

/// A line as two runs of a check are compared: a step's `, kept: ...` tail, which says only that its cache answered
/// (checks/49-messages-between-actors' proof, for one), set aside, so that what the cache held decides nothing.
fn compared(line: &str) -> &str {
    line.split_once(", kept: ").map_or(line, |(said, _)| said)
}

/// A check script that ended with no answer on the clean tree is held as one that failed on an assertion is: each line
/// its clean run said before the one it stopped at, but one ending `: ok`, must be said with the plant in too, so the
/// plant's run went through every step the clean run finished. What this leaves: a plant that changes how the step the
/// clean run stopped at itself ends.
pub fn kept_before_the_stop(check: &str, again: &str, text: &str) -> Option<String> {
    let with_it: BTreeSet<&str> = text.lines().map(compared).collect();
    let said: Vec<&str> = again
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.ends_with(": ok"))
        .collect();
    let (_, before) = said.split_last()?;
    let gone = before.iter().find(|l| !with_it.contains(compared(l)))?;
    Some(format!(
        "{check} ended with no answer on the clean tree, and its line {gone:?}, before the one it stopped at, is gone \
         with the plant in, so the plant's run did not go through each step the clean run finished"
    ))
}

/// What a plant's verdict says beside a check script that ended with no answer on the clean tree: so, and why, the
/// clean run's last line.
fn no_answer_said(base: &(i32, String)) -> String {
    format!("clean check has no answer: exit {}: {}", base.0, last_said(&base.1))
}

/// A plant's verdict beside a check script that ended with no answer on the clean tree, once the plant's run went
/// through each step the clean run finished: caught only on exit 1 with its line, as `judged` reads it, and with no
/// answer with the plant in either, `NO_ANSWER`, never caught.
pub fn beside_no_answer(
    base: &(i32, String),
    code: i32,
    text: &str,
    judged: (&'static str, String),
) -> (&'static str, String) {
    let none = no_answer_said(base);
    if code == 0 || code == 1 {
        return (judged.0, format!("{none} | {}", judged.1));
    }
    (
        NO_ANSWER,
        format!(
            "{none} | no answer with the plant either: exit {code}: {}",
            last_said(text)
        ),
    )
}

pub fn kept_the_base(check: &str, base_code: i32, base_said: &str, text: &str) -> Option<String> {
    if base_code == 0 {
        return None;
    }
    let with_it: BTreeSet<&str> = text.lines().collect();
    let said = |l: &&str| !l.trim().is_empty() && !l.ends_with(": ok");
    let gone = base_said.lines().filter(said).find(|l| !with_it.contains(l))?;
    Some(format!(
        "{check} fails without the plant, and its line {gone:?} is gone with the plant in, so the plant's line could \
         only re-word it"
    ))
}

pub fn unfit_line(plant: &Plant, said_clean: &str, patch: &str) -> Option<String> {
    let line = plant.line.as_deref()?;
    if line.is_empty() {
        return Some("its header line `line:` names no text".to_string());
    }
    if plant.invariant.is_some() {
        return Some("it names both an invariant and a line, and only one judges it".to_string());
    }
    if said_clean.lines().any(|l| l.contains(line)) {
        return Some(format!(
            "{} says {line:?} without the plant too, so that line can't tell the plant",
            plant.check
        ));
    }
    let header = |l: &&str| HEADER_KEYS.iter().any(|key| l.starts_with(key));
    if patch.lines().filter(|l| !header(l)).any(|l| l.contains(line)) {
        return Some(format!(
            "its line {line:?} is text of the patch itself, so a check that echoes the patch or a path it names \
             would count"
        ));
    }
    None
}

pub fn judged(
    check: &str,
    scenario: bool,
    invariant: Option<&str>,
    line: Option<&str>,
    code: i32,
    text: &str,
) -> (&'static str, String) {
    let lines: Vec<&str> = text.lines().filter(|l| !l.ends_with(": ok")).collect();
    let detail = lines.join(" | ");
    let says = |l: &&str, line: &str| {
        if scenario {
            failed_seed(l, check).is_some_and(|said| said.contains(line))
        } else {
            l.contains(line)
        }
    };
    match (code, invariant, line) {
        (1, None, None) => (
            UNCONFIRMED,
            format!("it exits 1, but names no line, so nothing shows its bug is what failed it: {detail}"),
        ),
        (1, Some(invariant), _) if lines.iter().any(|l| broke(l, check, invariant)) => ("caught", detail),
        (1, Some(invariant), _) => (
            "missed",
            format!("it failed, but {invariant} is not what broke: {detail}"),
        ),
        (1, None, Some(line)) if lines.iter().any(|l| says(l, line)) => ("caught", detail),
        (1, None, Some(line)) => ("missed", format!("it failed, but not on its line {line:?}: {detail}")),
        (0, _, _) => ("missed", "the check passes with the bug in".to_string()),
        _ => ("error", format!("exit {code}, not an assertion: {detail}")),
    }
}

/// The seeds a scenario's run says it failed on, in order, each once.
fn red_seeds(check: &str, said: &str) -> Vec<u64> {
    let seed = |line: &str| {
        line.strip_prefix(&format!("{check} seed "))?
            .split_once(' ')?
            .0
            .parse()
            .ok()
    };
    let red = said
        .lines()
        .filter(|line| failed_seed(line, check).is_some())
        .filter_map(seed);
    red.collect::<BTreeSet<u64>>().into_iter().collect()
}

pub(crate) fn failed_seed<'a>(line: &'a str, check: &str) -> Option<&'a str> {
    let rest = line.strip_prefix(&format!("{check} seed "))?;
    let (seed, rest) = rest.split_once(" trace ")?;
    let (hash, said) = rest.split_once(" FAILED: ")?;
    let digits = !seed.is_empty() && seed.bytes().all(|b| b.is_ascii_digit());
    (digits && !hash.is_empty() && !hash.contains(' ')).then_some(said)
}

/// A failed seed's words past the transition it failed at, `transition <n>: `.
fn after_transition(said: &str) -> &str {
    let tail = said.strip_prefix("transition ").and_then(|t| {
        let (number, tail) = t.split_once(": ")?;
        (!number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())).then_some(tail)
    });
    tail.unwrap_or(said)
}

/// What a suite scenario says past an invariant's covers when it broke: at a step, or at the run's end, where the storm
/// judges what it holds once its quiet phase is over (scenarios/suite/storm.rs, "broke at the run's end"; since
/// 7b464801e, 11 November). Each is a break of that invariant.
const BROKE: [&str; 2] = [") broke: ", ") broke at the run's end: "];

/// Whether a failed seed's line says this invariant broke first: its name, then its covers, then `BROKE`'s words.
fn broke(line: &str, check: &str, invariant: &str) -> bool {
    let Some(said) = failed_seed(line, check) else {
        return false;
    };
    let said = after_transition(said);
    let Some(covers) = said.strip_prefix(&format!("{invariant} (")) else {
        return false;
    };
    BROKE
        .iter()
        .filter_map(|words| covers.find(words))
        .min()
        .is_some_and(|end| !covers[..end].contains('('))
}

type Case<'a> = (&'a str, &'a str, Option<&'a str>, i32, &'a str, &'a str);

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
    // A break the storm's end look found (storm.rs `Judge::at_the_end`), in the words it says it in.
    let at_the_end = "a_storm_holds_every_invariant seed 3 trace h FAILED: transition 41: \
                      values_sealed_at_their_version (S-DOOR-03) broke at the run's end: two";
    let inside_at_the_end = "a_storm_holds_every_invariant seed 1 trace h FAILED: transition 3: a_log_has_no_gap () \
                             broke at the run's end: its text says values_sealed_at_their_version (S-DOOR-03) broke at \
                             the run's end: two";
    let crashed_at_the_end = "a_storm_holds_every_invariant seed 2 CRASHED, which is not red: exit 1 with no failed \
                              assertion: x trace h FAILED: transition 3: values_sealed_at_their_version (S-DOOR-03) \
                              broke at the run's end: two";
    let cases: [Case<'_>; 16] = [
        (
            "an assertion, for a plant that names no invariant and no line",
            storm,
            None,
            1,
            failed,
            UNCONFIRMED,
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
        (
            "its invariant broke at the run's end",
            storm,
            Some("values_sealed_at_their_version"),
            1,
            at_the_end,
            "caught",
        ),
        (
            "another invariant broke at the run's end",
            storm,
            Some("a_log_has_no_gap"),
            1,
            at_the_end,
            "missed",
        ),
        (
            "a break at the run's end named inside another invariant's words",
            storm,
            Some("values_sealed_at_their_version"),
            1,
            inside_at_the_end,
            "missed",
        ),
        (
            "a crashed seed whose text holds a break at the run's end",
            storm,
            Some("values_sealed_at_their_version"),
            1,
            crashed_at_the_end,
            "missed",
        ),
    ];
    let mut broken = vec![];
    for (what, check, invariant, code, text, want) in cases {
        let (got, _) = judged(check, true, invariant, None, code, text);
        if got != want {
            broken.push(format!(
                "the plant runner's rules: when {what}, a plant must be {want}, and was {got}"
            ));
        }
    }
    let (line_cases, broken_lines) = line_cases();
    broken.extend(broken_lines);
    let (base_cases, broken_bases) = base_cases();
    broken.extend(broken_bases);
    let (seed_cases, broken_seeds) = seed_cases();
    broken.extend(broken_seeds);
    (cases.len() + line_cases + base_cases + seed_cases, broken)
}

type SeedCase<'a> = (&'a str, &'a [(u64, i32, &'a str)], &'a str);
type FirstCase<'a> = (&'a str, &'a BTreeMap<u64, bool>, Vec<Seed>, Vec<u64>);

/// A storm plant's rules on the clean tree's seeds 1, 4 and 6: which of them it is judged on, and its verdict from
/// their runs.
fn seed_cases() -> (usize, Vec<String>) {
    let storm = "a_storm_holds_every_invariant";
    let its_own = "a_storm_holds_every_invariant seed 4 trace h FAILED: transition 9: one_holder_at_a_position (S-LOG-01) broke: two";
    let another =
        "a_storm_holds_every_invariant seed 1 trace h FAILED: transition 7: a_log_has_no_gap (S-LOG-01) broke: a gap";
    let audit = "a_storm_holds_every_invariant seed 6 trace h FAILED: transition 5: the audit (S-LOG-02): no receipt";
    let crashed = "a_storm_holds_every_invariant seed 6 CRASHED, which is not red: exit 101";
    let no_ending = "a_storm_holds_every_invariant seed 6 had no ending within 30 minutes, so it was stopped";
    let cases: [SeedCase<'_>; 8] = [
        (
            "its invariant broke on one seed",
            &[(1, 0, ""), (4, 1, its_own), (6, 0, "")],
            "caught",
        ),
        (
            "it passed on every seed",
            &[(1, 0, ""), (4, 0, ""), (6, 0, "")],
            "missed",
        ),
        (
            "another invariant cut short one seed, and the rest passed",
            &[(1, 1, another), (4, 0, ""), (6, 0, "")],
            "missed",
        ),
        (
            "the storm's audit cut short one seed, and the rest passed",
            &[(1, 0, ""), (4, 0, ""), (6, 1, audit)],
            "missed",
        ),
        (
            "another invariant cut short one seed, and its own broke on another",
            &[(1, 1, another), (4, 1, its_own), (6, 0, "")],
            "caught",
        ),
        (
            "its own broke, and the seeds after it were stopped",
            &[(1, 0, ""), (4, 1, its_own)],
            "caught",
        ),
        (
            "one seed crashed, and none broke it",
            &[(1, 0, ""), (4, 0, ""), (6, 2, crashed)],
            "error",
        ),
        (
            "one seed had no ending in its bound, and none broke it",
            &[(1, 0, ""), (4, 0, ""), (6, NO_ENDING, no_ending)],
            "error",
        ),
    ];
    let mut broken = vec![];
    for (what, runs, want) in cases {
        let runs: Vec<Seed> = runs
            .iter()
            .map(|&(seed, code, text)| Seed {
                seed,
                code,
                text: text.to_string(),
            })
            .collect();
        let (got, _) = judged_on_seeds(storm, Some("one_holder_at_a_position"), None, &[1, 4, 6], &runs);
        if got != want {
            broken.push(format!(
                "the plant runner's rules: when {what}, a storm plant must be {want}, and was {got}"
            ));
        }
    }
    let ran = |seeds: &[(u64, i32)]| -> Vec<Seed> {
        let to_seed = |&(seed, code): &(u64, i32)| Seed {
            seed,
            code,
            text: String::new(),
        };
        seeds.iter().map(to_seed).collect()
    };
    let known = BTreeMap::from([(0, false), (2, true)]);
    let first_cases: [FirstCase<'_>; 4] = [
        (
            "the first passes in order, past the ones that failed",
            &BTreeMap::new(),
            ran(&[(0, 1), (1, 0), (2, 0), (3, 1), (4, 0), (5, 0), (6, 0), (7, 0)]),
            vec![1, 2, 4, 5],
        ),
        (
            "a higher seed that ended sooner than a lower one still going",
            &BTreeMap::new(),
            ran(&[(0, 0), (2, 0), (3, 0), (4, 0)]),
            vec![0],
        ),
        (
            "an earlier run's answers at this commit, as if they ran here",
            &known,
            ran(&[(1, 1), (3, 0), (4, 0), (5, 0), (6, 0)]),
            vec![2, 3, 4, 5],
        ),
        (
            "no seed passed",
            &BTreeMap::new(),
            ran(&[(0, 1), (1, 1), (2, 1)]),
            vec![],
        ),
    ];
    for (what, known, ran, want) in &first_cases {
        let (got, _) = first_passes(8, 4, known, ran);
        if got != *want {
            broken.push(format!(
                "the plant runner's rules: when {what}, a storm plant's clean seeds must be {want:?}, and were {got:?}"
            ));
        }
    }
    let above = BTreeMap::from([(60, true), (70, true), (80, true), (90, true)]);
    let below = BTreeMap::from([(4, true), (42, true), (50, false)]);
    let start_cases: [StartCase<'_>; 4] = [
        (
            "four passes known above it, and none below",
            16,
            &above,
            ran(&[]),
            false,
        ),
        (
            "four passes below it, two known and two here",
            59,
            &below,
            ran(&[(56, 0), (57, 1), (58, 0)]),
            true,
        ),
        ("three passes below it", 57, &below, ran(&[(56, 0), (58, 0)]), false),
        (
            "a pass known and run here too, counted once",
            43,
            &below,
            ran(&[(4, 0), (42, 0), (40, 0)]),
            false,
        ),
    ];
    for (what, seed, known, ran, want) in &start_cases {
        let got = start_no_more(*seed, 4, known, ran);
        if got != *want {
            let (want, was) = if *want {
                ("start no seed", "started it")
            } else {
                ("start it", "started none")
            };
            broken.push(format!(
                "the plant runner's rules: when {what}, a storm plant's clean seeds must {want} at seed {seed}, and {was}"
            ));
        }
    }
    let (no_answer_cases, broken_no_answer) = no_answer_cases();
    broken.extend(broken_no_answer);
    (
        cases.len() + first_cases.len() + start_cases.len() + no_answer_cases,
        broken,
    )
}

type StartCase<'a> = (&'a str, u64, &'a BTreeMap<u64, bool>, Vec<Seed>, bool);
type BesideCase<'a> = (&'a str, i32, (&'static str, String), &'a str);
type UnfitCase<'a> = (&'a str, Option<&'a str>, (i32, &'a str), bool);
type StopCase<'a> = (&'a str, &'a str, &'a str, bool);

/// The rules for a line plant on a check script that ended with no answer on the clean tree.
fn no_answer_cases() -> (usize, Vec<String>) {
    let line = "intent-chain: the finish stays pending";
    let clean = "the proof: 40 verified\nthe model: holds\nthe program: a seed failed another way, so it is not judged";
    let base = (2, clean.to_string());
    let mut broken = vec![];
    let beside_cases: [BesideCase<'_>; 3] = [
        ("its run exits 1 on its line", 1, ("caught", String::new()), "caught"),
        (
            "its run exits 1 not on its line",
            1,
            ("missed", String::new()),
            "missed",
        ),
        (
            "its run ends with no answer too",
            2,
            ("error", String::new()),
            NO_ANSWER,
        ),
    ];
    let beside_count = beside_cases.len();
    for (what, code, judged, want) in beside_cases {
        let (got, _) = beside_no_answer(&base, code, line, judged);
        if got != want {
            broken.push(format!(
                "the plant runner's rules: when its check ends with no answer without it and {what}, a plant must be \
                 {want}, and was {got}"
            ));
        }
    }
    let patch =
        "diff --git a/x.rs b/x.rs\n--- a/x.rs\n+++ b/x.rs\n@@ -1 +1,2 @@\n fn f() {}\n+static CATALOG: u8 = 0;\n";
    let unfit_cases: [UnfitCase<'_>; 5] = [
        (
            "it names a line, and the clean tree stops at the same line twice",
            Some(line),
            (2, clean),
            false,
        ),
        ("it names no line", None, (2, clean), true),
        (
            "the clean tree stops at another line the second time",
            Some(line),
            (2, "the proof: 40 verified\nthe proof: timed out"),
            true,
        ),
        ("the clean tree passes the second time", Some(line), (0, clean), true),
        (
            "its line is the clean run's own",
            Some("the model: holds"),
            (2, clean),
            true,
        ),
    ];
    for (what, line, (code, again), refused) in unfit_cases {
        let plant = Plant {
            id: "S-WORK-05".to_string(),
            name: "a-plant".to_string(),
            file: "plants/S-WORK-05/a-plant.patch".to_string(),
            check: "49-messages-between-actors".to_string(),
            invariant: None,
            line: line.map(str::to_string),
            by: None,
            seeds: None,
        };
        let got = unfit_after_no_answer(&plant, &base, &(code, again.to_string()), patch).is_some();
        if got != refused {
            let (want, was) = if refused {
                ("refused", "run")
            } else {
                ("run", "refused")
            };
            broken.push(format!(
                "the plant runner's rules: when its check ends with no answer without it and {what}, a plant must be \
                 {want}, and was {was}"
            ));
        }
    }
    let with_ok = "the proof: 40 verified\nlisten.rs: ok\nthe model: holds\nthe program: a seed failed another way";
    let stop_cases: [StopCase<'_>; 5] = [
        (
            "its run says every line the clean run said before the one it stopped at",
            clean,
            "the proof: 40 verified\nthe model: holds\nintent-chain: the finish stays pending",
            false,
        ),
        (
            "a line before the stop is gone with it",
            clean,
            "the proof: 40 verified\nintent-chain: the finish stays pending",
            true,
        ),
        (
            "only the line it stopped at is gone with it",
            clean,
            "the proof: 40 verified\nthe model: holds",
            false,
        ),
        (
            "a step's cache answered on one side only",
            clean,
            "the proof: 40 verified, kept: these files passed unchanged\nthe model: holds",
            false,
        ),
        (
            "a line ending `: ok` is gone with it",
            with_ok,
            "the proof: 40 verified\nthe model: holds",
            false,
        ),
    ];
    for (what, again, text, refused) in stop_cases {
        let got = kept_before_the_stop("49-messages-between-actors", again, text).is_some();
        if got != refused {
            let (want, was) = if refused {
                ("error", "judged")
            } else {
                ("judged", "error")
            };
            broken.push(format!(
                "the plant runner's rules: when its check ends with no answer without it and {what}, a plant must be \
                 {want}, and was {was}"
            ));
        }
    }
    (beside_count + unfit_cases.len() + stop_cases.len(), broken)
}

type BaseCase<'a> = (&'a str, Option<&'a str>, bool, i32, &'a str, bool);

fn base_cases() -> (usize, Vec<String>) {
    let line = "Arc keyed by a bare app name";
    let base_red =
        "scope: crates/temper-io/src/listen.rs: Arc shares a trait object, and nothing can read what one holds";
    let patch =
        "diff --git a/x.rs b/x.rs\n--- a/x.rs\n+++ b/x.rs\n@@ -1 +1,2 @@\n fn f() {}\n+static CATALOG: u8 = 0;\n";
    let cases: [BaseCase<'_>; 11] = [
        (
            "its check passes without it and it names no line",
            None,
            false,
            0,
            "",
            false,
        ),
        (
            "its check passes without it and it names a line",
            Some(line),
            false,
            0,
            "",
            false,
        ),
        (
            "its check fails without it on an assertion, and it names a line the base does not say",
            Some(line),
            false,
            1,
            base_red,
            false,
        ),
        (
            "its check fails without it, and it names no line",
            None,
            false,
            1,
            base_red,
            true,
        ),
        (
            "its check fails without it, and it names a line the base already says",
            Some("Arc shares a trait object"),
            false,
            1,
            base_red,
            true,
        ),
        (
            "its check fails without it, not on an assertion",
            Some(line),
            false,
            2,
            base_red,
            true,
        ),
        (
            "its check ends without it with no answer, and it names no line",
            None,
            false,
            2,
            base_red,
            true,
        ),
        (
            "its check ends without it with no answer, and it names a line the clean run says",
            Some("Arc shares a trait object"),
            false,
            2,
            base_red,
            true,
        ),
        ("its scenario crashes without it", Some(line), true, 2, "", true),
        ("its scenario fails without it", Some(line), true, 1, "", true),
        (
            "its scenario passes without it and it names a line",
            Some(line),
            true,
            0,
            "",
            false,
        ),
    ];
    let mut broken = vec![];
    for (what, line, scenario, base_code, base_said, refused) in cases {
        let plant = Plant {
            id: "S-TENANT-01".to_string(),
            name: "a-plant".to_string(),
            file: "plants/S-TENANT-01/a-plant.patch".to_string(),
            check: "48-scope".to_string(),
            invariant: None,
            line: line.map(str::to_string),
            by: None,
            seeds: None,
        };
        let got = before_the_plant(&plant, scenario, base_code, base_said, patch).is_some();
        if got != refused {
            let (want, was) = if refused {
                ("refused", "run")
            } else {
                ("run", "refused")
            };
            broken.push(format!(
                "the plant runner's rules: when {what}, a plant must be {want}, and was {was}"
            ));
        }
    }
    let red = "scope: crates/temper-io/src/listen.rs: Arc shares a trait object\nscope: 1 of 2 crates read";
    let kept_cases: [KeptCase<'_>; 6] = [
        ("its check passes without it", 0, "", "anything at all", false),
        (
            "each of the base's lines is said with it too",
            1,
            red,
            "scope: crates/temper-io/src/listen.rs: Arc shares a trait object\nscope: 1 of 2 crates read\nscope: its own line",
            false,
        ),
        (
            "it re-words the base's own line",
            1,
            red,
            "scope: crates/temper-io/src/listen.rs: Arc shares a trait object\nscope: 2 of 2 crates read",
            true,
        ),
        (
            "it clears the base's first finding",
            1,
            red,
            "scope: 1 of 2 crates read\nscope: its own line",
            true,
        ),
        (
            "the base's lines come back only as ok lines",
            1,
            "scope: a finding",
            "scope: a finding: ok",
            true,
        ),
        (
            "the base's ok lines are gone with it",
            1,
            "scope: a finding\nlisten.rs: ok",
            "scope: a finding",
            false,
        ),
    ];
    for (what, base_code, base_said, text, refused) in kept_cases {
        let got = kept_the_base("48-scope", base_code, base_said, text).is_some();
        if got != refused {
            let (want, was) = if refused {
                ("error", "judged")
            } else {
                ("judged", "error")
            };
            broken.push(format!(
                "the plant runner's rules: when {what}, a plant must be {want}, and was {was}"
            ));
        }
    }
    (cases.len() + kept_cases.len(), broken)
}

type KeptCase<'a> = (&'a str, i32, &'a str, &'a str, bool);

type LineCase<'a> = (&'a str, &'a str, bool, &'a str, i32, &'a str, &'a str);
type FitCase<'a> = (&'a str, &'a str, Option<&'a str>, &'a str, &'a str, bool);

fn line_cases() -> (usize, Vec<String>) {
    let line = "Verus trust escape";
    let its_own = "no-escapes: crates/temper-step/src/lib.rs: Verus trust escape assume_new";
    let another = "no-escapes: crates/temper-step/src/lib.rs: \"pré\": non-ASCII outside a literal";
    let script = "42-no-escapes";
    let storm = "a_storm_holds_every_invariant";
    let at_seed = "a_storm_holds_every_invariant seed 3 trace h FAILED: transition 41: two holders at position 7";
    let crashed = "a_storm_holds_every_invariant seed 2 CRASHED, which is not red: exit 1 with no failed assertion: \
                   x trace h FAILED: two holders at position 7";
    let not_a_seed = "a_storm_holds_every_invariant: two holders at position 7";
    let judged_cases: [LineCase<'_>; 9] = [
        ("the check fails on its line", script, false, line, 1, its_own, "caught"),
        (
            "the check fails on another line than its own",
            script,
            false,
            line,
            1,
            another,
            "missed",
        ),
        (
            "its line is only on a line the check calls ok",
            script,
            false,
            line,
            1,
            "Verus trust escape: ok",
            "missed",
        ),
        (
            "the check passes, saying its line",
            script,
            false,
            line,
            0,
            its_own,
            "missed",
        ),
        (
            "the check crashes on its line",
            script,
            false,
            line,
            2,
            its_own,
            "error",
        ),
        (
            "a scenario's failed seed says its line",
            storm,
            true,
            "two holders",
            1,
            at_seed,
            "caught",
        ),
        (
            "a scenario fails on another line than its own",
            storm,
            true,
            "a gap",
            1,
            at_seed,
            "missed",
        ),
        (
            "only a crashed seed's text holds its line",
            storm,
            true,
            "two holders",
            1,
            crashed,
            "missed",
        ),
        (
            "its line is a scenario's, but no failed seed's",
            storm,
            true,
            "two holders",
            1,
            not_a_seed,
            "missed",
        ),
    ];
    let diff =
        |body: &str| format!("diff --git a/x.rs b/x.rs\n--- a/x.rs\n+++ b/x.rs\n@@ -1 +1,2 @@\n fn f() {{}}\n{body}\n");
    let added = diff("+ignore!(Tracked::assume_new());");
    let echoed = diff("+// a Verus trust escape here");
    let plus_plus = diff("+++ a Verus trust escape here");
    let taken_out = diff("-// a Verus trust escape here");
    let in_why = format!("check: 42-no-escapes\nwhy: a Verus trust escape\n\n{added}");
    let in_path = added.replace("x.rs", "Verus trust escape.rs");
    let one_holder = Some("one_holder_at_a_position");
    let fit_cases: [FitCase<'_>; 9] = [
        (
            "its line is said only with the plant",
            line,
            None,
            "",
            added.as_str(),
            false,
        ),
        (
            "its line is only in the plant's why",
            line,
            None,
            "",
            in_why.as_str(),
            false,
        ),
        (
            "its check says its line without the plant too",
            line,
            None,
            its_own,
            added.as_str(),
            true,
        ),
        ("its line is text the patch adds", line, None, "", echoed.as_str(), true),
        (
            "its line is in an added line that starts ++",
            line,
            None,
            "",
            plus_plus.as_str(),
            true,
        ),
        (
            "its line is in what the patch takes out",
            line,
            None,
            "",
            taken_out.as_str(),
            true,
        ),
        (
            "its line is in a path the patch names",
            line,
            None,
            "",
            in_path.as_str(),
            true,
        ),
        ("its header line `line:` is empty", "", None, "", added.as_str(), true),
        (
            "it names an invariant and a line",
            line,
            one_holder,
            "",
            added.as_str(),
            true,
        ),
    ];
    let mut broken = vec![];
    for (what, check, scenario, line, code, text, want) in judged_cases {
        let (got, _) = judged(check, scenario, None, Some(line), code, text);
        if got != want {
            broken.push(format!(
                "the plant runner's rules: when {what}, a plant must be {want}, and was {got}"
            ));
        }
    }
    for (what, line, invariant, said_clean, patch, refused) in fit_cases {
        let plant = Plant {
            id: "C-16".to_string(),
            name: "a-plant".to_string(),
            file: "plants/C-16/a-plant.patch".to_string(),
            check: "42-no-escapes".to_string(),
            invariant: invariant.map(str::to_string),
            line: Some(line.to_string()),
            by: None,
            seeds: None,
        };
        let got = unfit_line(&plant, said_clean, patch).is_some();
        if got != refused {
            let (want, was) = if refused {
                ("refused", "run")
            } else {
                ("run", "refused")
            };
            broken.push(format!(
                "the plant runner's rules: when {what}, a plant must be {want}, and was {was}"
            ));
        }
    }
    (judged_cases.len() + fit_cases.len(), broken)
}

fn failure(what: &str, stderr: &[u8]) -> String {
    let stderr = String::from_utf8_lossy(stderr);
    let first = stderr.lines().find(|l| l.starts_with("error")).unwrap_or_default();
    format!("{what}, which catches nothing: {first}")
}

pub fn plant_cmd(args: &[String]) -> Result<bool> {
    let target = args.first().ok_or("plant needs an ID or all")?.clone();
    let share = share_arg(&args[1..])?;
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
    let chosen = match share {
        Some((at, of)) => {
            // The split reads every record but this commit's own, which a share's run adds to as it ends.
            let records = (
                &last_secs(&state, Some(head.as_str())),
                &clean_secs(&state, Some(head.as_str())),
            );
            let (checks, split) = share_of(&chosen, records, at, of);
            let named: Vec<&str> = checks
                .iter()
                .map(|check| if check.is_empty() { "-" } else { check })
                .collect();
            println!(
                "plant: share {at} of {of}, of {} checks weighing {} s by the records, takes {} of them: {}",
                split.0,
                split.1,
                named.len(),
                named.join(" ")
            );
            let taken: Vec<&Plant> = chosen
                .iter()
                .copied()
                .filter(|plant| checks.contains(plant.check.as_str()))
                .collect();
            if taken.is_empty() && !chosen.is_empty() {
                println!(
                    "plant: share {at} of {of} takes none of the {} plants of {target}",
                    chosen.len()
                );
                return Ok(strays.is_empty());
            }
            taken
        }
        None => chosen,
    };
    if chosen.is_empty() {
        println!("plant: none to run for {target}");
        return Ok(target == "all" && strays.is_empty());
    }

    let (_, build_output) = structure::members(&root)?;
    fs::create_dir_all(build_output.join("plants")).map_err(|e| e.to_string())?;
    let lock = fs::File::create(build_output.join("plants").join("lock")).map_err(|e| e.to_string())?;
    lock.lock().map_err(|e| e.to_string())?;

    let slots = slots().min(chosen.len());
    let answers_on = tree_is_commit(&root)?;
    let benches: Vec<Bench> = (0..slots)
        .map(|slot| Bench::new(&root, slot, &head, answers_on))
        .collect::<Result<_>>()?;
    let results: Vec<DstLine> = fs::read_to_string(state.join("dst").join(&head))
        .unwrap_or_default()
        .lines()
        .filter_map(DstLine::parse)
        .collect();
    let passed = passed_at(&state, &head);
    let storms = suite_scenarios(&root, &tree);
    let is_storm = |check: &str| storms.iter().any(|name| name == check) && !benches[0].is_script(check);
    let by_line = |check: &str| chosen.iter().any(|p| p.check == check && p.line.is_some());
    let checks: BTreeSet<&str> = chosen
        .iter()
        .map(|plant| plant.check.as_str())
        .filter(|check| is_plain_name(check))
        .collect();
    // Each check's answer on the clean tree, set once: here for a check that passed at this commit, which no plant on
    // it needs again, and by the bench that runs it for every other.
    let bases: HashMap<&str, OnceLock<Base>> = checks.iter().map(|check| (*check, OnceLock::new())).collect();
    let to_run: Vec<&str> = checks
        .into_iter()
        .filter(|check| {
            let known = !by_line(check) && !is_storm(check) && passed.iter().any(|name| name == check);
            if known && let Some(base) = bases.get(check) {
                base.set(Base::Whole(0, String::new())).ok();
            }
            !known
        })
        .collect();
    // The longest first, by each plant's seconds in the newest record of it here, and one with none before all of
    // those; the clean runs before any plant, each ordered by the seconds of the plants that wait on it. A bench then
    // takes the first of a check it has run before the first, once some bench has started the first's check
    // (`Left::next`).
    let secs = last_secs(&state, None);
    let took = |plant: &Plant| {
        secs.get(&format!("{}/{}", plant.id, plant.name))
            .copied()
            .unwrap_or(u64::MAX)
    };
    let mut plants = chosen.clone();
    plants.sort_by_key(|plant| Reverse(took(plant)));
    let waits_on = |check: &str| {
        chosen
            .iter()
            .filter(|p| p.check == check)
            .map(|p| took(p))
            .fold(0, u64::saturating_add)
    };
    let mut clean = to_run.clone();
    clean.sort_by_key(|check| Reverse(waits_on(check)));
    let left = Mutex::new(Left {
        clean: clean.into(),
        plants,
        waiting: to_run.iter().copied().collect(),
        started: BTreeSet::new(),
        failed: None,
    });
    let answered = Condvar::new();
    let done = Mutex::new(Vec::new());
    let cleaned = Mutex::new(Vec::new());
    let working = AtomicUsize::new(benches.len());
    thread::scope(|scope| {
        for (slot, bench) in benches.iter().enumerate() {
            let (left, answered, done, bases, working) = (&left, &answered, &done, &bases, &working);
            let cleaned = &cleaned;
            let (results, is_storm, by_line, head) = (&results, &is_storm, &by_line, &head);
            scope.spawn(move || {
                // The checks this bench has run, whose own builds its target holds (`Left::next`).
                let mut ran: BTreeSet<&str> = BTreeSet::new();
                while bench.room(slot, working) {
                    let mut now = left.lock().unwrap_or_else(PoisonError::into_inner);
                    match now.next(&ran) {
                        Job::Done => return,
                        Job::Wait => drop(answered.wait(now).unwrap_or_else(PoisonError::into_inner)),
                        Job::Clean(check) => {
                            drop(now);
                            let running = Running { left, answered, check };
                            ran.insert(check);
                            let started = Instant::now();
                            match bench.clean_answer(check, results, is_storm(check), by_line(check)) {
                                Ok(base) => {
                                    if let Ok(mut cleaned) = cleaned.lock() {
                                        cleaned.push((check, started.elapsed().as_secs()));
                                    }
                                    if let Base::Seeds(clean) = &base {
                                        println!("{}", clean.shown(check, head));
                                    }
                                    if let Some(answer) = bases.get(check) {
                                        answer.set(base).ok();
                                    }
                                }
                                Err(error) => {
                                    let mut now = left.lock().unwrap_or_else(PoisonError::into_inner);
                                    now.failed.get_or_insert(error);
                                }
                            }
                            drop(running);
                        }
                        Job::Plant(plant) => {
                            drop(now);
                            ran.insert(plant.check.as_str());
                            let started = Instant::now();
                            let base = bases.get(plant.check.as_str()).and_then(OnceLock::get);
                            let tried = bench.try_plant(plant, base);
                            if let Ok((verdict, why)) = &tried {
                                println!("{}/{}: {verdict} by {}: {why}", plant.id, plant.name, plant.check);
                            }
                            if let Ok(mut done) = done.lock() {
                                done.push((plant.file.clone(), tried, started.elapsed().as_secs()));
                            }
                        }
                    }
                }
            });
        }
    });
    if let Some(error) = left.into_inner().unwrap_or_else(PoisonError::into_inner).failed {
        return Err(error);
    }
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
        ok &= *verdict == "caught" || *verdict == UNCONFIRMED;
    }
    record(&state, "plants", &head, &lines)?;
    let cleaned = cleaned.into_inner().unwrap_or_default();
    let cleaned: String = cleaned
        .iter()
        .map(|(check, secs)| format!("{check} {} {secs}\n", now()))
        .collect();
    // Only the split's weights read it, so a run whose verdicts are recorded ends as before even if this can't be.
    if !cleaned.is_empty() {
        record(&state, CLEAN_RECORDS, &head, &cleaned).ok();
    }
    Ok(ok)
}

/// What is left of a plant run, which its benches share: the checks still to run on the clean tree, the plants not yet
/// started, the checks whose clean answer is not in yet, the checks some bench has started a run of, and the first
/// error a clean run ended with.
struct Left<'a> {
    clean: VecDeque<&'a str>,
    plants: Vec<&'a Plant>,
    waiting: BTreeSet<&'a str>,
    started: BTreeSet<&'a str>,
    failed: Option<String>,
}

enum Job<'a> {
    Clean(&'a str),
    Plant(&'a Plant),
    Wait,
    Done,
}

impl<'a> Left<'a> {
    /// A bench's next job: a check's clean run while one is left to start, else a plant whose check's answer is in, so
    /// that no plant waits on another check's clean run: the first left (the longest by the records, one with none
    /// first) when no bench has started a run of its check, else the first of a check this bench has run (`ran`), else
    /// the first. A check's own builds (47-determinism's linted targets, 45-app-input's MIR build, the libraries a
    /// script builds under its own name) stay in the bench's target, so a plant run's first run of a check on a bench
    /// builds what changed since that bench last ran it, often all of it, and a later one only what the plants since
    /// its last run there, and this one, changed: in the 70-plants split at d07334995 (ws-4 and ws-10, four benches
    /// each), by phase samples every 5 s, 47-determinism's 4 first runs on a bench took 769 s on average and its 10
    /// later ones 183 s, 45-app-input's 4 first runs 553 s and its 4 later ones 130 s. A bench waits while every plant
    /// left waits on a clean run still going, and is done once nothing is left or a clean run failed. A failed clean
    /// run ends the plant run with that error and records no verdict, as before; the plants already going finish first,
    /// and what they print counts for nothing. Which bench runs what, and when, changes how a plant is judged in
    /// nothing: it is judged against its own check's clean answer, on a bench of its own. Only an answer that rests on
    /// time or memory (a script's own time limit, `SEED_MINUTES`, the box's memory) can fall another way under other
    /// load, as it can between two runs of one tool.
    fn next(&mut self, ran: &BTreeSet<&str>) -> Job<'a> {
        if self.failed.is_some() {
            return Job::Done;
        }
        if let Some(check) = self.clean.pop_front() {
            self.started.insert(check);
            return Job::Clean(check);
        }
        let ready = |plant: &&Plant| !self.waiting.contains(plant.check.as_str());
        let first = self.plants.iter().position(ready);
        let warm = self
            .plants
            .iter()
            .position(|plant| ready(plant) && ran.contains(plant.check.as_str()));
        let unstarted = first.filter(|&at| !self.started.contains(self.plants[at].check.as_str()));
        match unstarted.or(warm).or(first) {
            Some(at) => {
                let plant = self.plants.remove(at);
                self.started.insert(plant.check.as_str());
                Job::Plant(plant)
            }
            None if self.plants.is_empty() => Job::Done,
            None => Job::Wait,
        }
    }
}

/// A check's clean run going on a bench. However it ends, with an answer, an error or a panic, the check then holds
/// back none of its plants and each bench waiting looks again; a panic ends the plant run as an error does.
struct Running<'s, 'a> {
    left: &'s Mutex<Left<'a>>,
    answered: &'s Condvar,
    check: &'a str,
}

impl Drop for Running<'_, '_> {
    fn drop(&mut self) {
        let mut left = self.left.lock().unwrap_or_else(PoisonError::into_inner);
        left.waiting.remove(self.check);
        if thread::panicking() {
            left.failed
                .get_or_insert(format!("{}'s run on the clean tree panicked", self.check));
        }
        self.answered.notify_all();
    }
}

/// `plant <ID|all> --share <i>/<n>`: the share of the plants this run takes, when the background checks split one plant
/// run over several machines; none without it.
fn share_arg(rest: &[String]) -> Result<Option<(usize, usize)>> {
    match rest {
        [] => Ok(None),
        [flag, value] if flag == "--share" => {
            let parsed = value
                .split_once('/')
                .and_then(|(at, of)| Some((at.parse::<usize>().ok()?, of.parse::<usize>().ok()?)));
            match parsed {
                Some((at, of)) if 1 <= at && at <= of => Ok(Some((at, of))),
                _ => Err(format!("--share takes <i>/<n>, with i from 1 to n, not {value:?}")),
            }
        }
        _ => Err(format!(
            "plant takes an ID or all, then --share <i>/<n> or nothing, not {rest:?}"
        )),
    }
}

/// The checks that share `at` of `of` takes, of the plants chosen. Each share takes whole checks, so a check's clean run
/// happens on one machine only, once, and each plant is judged there against its own check's clean answer, as in a run
/// of all of them on one machine. Each plant counts as its seconds in the newest record of it here (`last_secs`); one
/// with none as the mean of its check's plants that have one, or with none of those as the median of every chosen plant
/// that has one, and each as at least 1; and each check's newest clean run recorded here, at any commit (`clean_secs`,
/// none without one). The checks go longest first by that sum, the name first on a tie, each to the share with the
/// fewest seconds so far, the lowest on a tie. Every share reads the same plants at the same commit, and the same
/// records once the background checks give each machine the records of the machine that keeps them, so the shares
/// together take each check once. Which share takes a check changes how its plants are judged in
/// nothing: it is the split of one run's work over machines, as the benches split a run's on one machine.
fn share_of<'a>(
    chosen: &[&'a Plant],
    (secs, clean): (&HashMap<String, u64>, &HashMap<String, u64>),
    at: usize,
    of: usize,
) -> (BTreeSet<&'a str>, (usize, u64)) {
    let recorded = |plant: &Plant| secs.get(&format!("{}/{}", plant.id, plant.name)).copied();
    let mut known: Vec<u64> = chosen.iter().filter_map(|plant| recorded(plant)).collect();
    known.sort_unstable();
    let median = known.get(known.len() / 2).copied().unwrap_or(1);
    let mut of_check: BTreeMap<&str, (u64, u64)> = BTreeMap::new();
    for plant in chosen {
        if let Some(took) = recorded(plant) {
            let (sum, count) = of_check.entry(plant.check.as_str()).or_default();
            *sum = sum.saturating_add(took);
            *count += 1;
        }
    }
    let mut by_check: BTreeMap<&str, u64> = BTreeMap::new();
    for plant in chosen {
        let mean = of_check.get(plant.check.as_str()).map(|(sum, count)| sum / count);
        let took = recorded(plant).or(mean).unwrap_or(median).max(1);
        let sum = by_check.entry(plant.check.as_str()).or_default();
        *sum = sum.saturating_add(took);
    }
    // And each check's newest run on the clean tree recorded here, which its share makes once where it runs one.
    for (check, sum) in &mut by_check {
        *sum = sum.saturating_add(clean.get(*check).copied().unwrap_or(0));
    }
    let mut checks: Vec<(&str, u64)> = by_check.into_iter().collect();
    checks.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    let split = (
        checks.len(),
        checks.iter().fold(0u64, |all, (_, sum)| all.saturating_add(*sum)),
    );
    // A share past the number of checks takes none, as it would among `of` shares: each check goes to a share that
    // holds none while one does.
    let mut loads = vec![0u64; of.min(checks.len())];
    let mut taken = BTreeSet::new();
    for (check, sum) in checks {
        let least = (0..loads.len())
            .min_by_key(|share| (loads[*share], *share))
            .unwrap_or(0);
        loads[least] = loads[least].saturating_add(sum);
        if least + 1 == at {
            taken.insert(check);
        }
    }
    (taken, split)
}

/// Where a plant run records how long each check's run on the clean tree took, one line a clean run,
/// `<check> <time> <secs>`, under the commit: read only by `share_of`, to weigh each check, never by a verdict or the
/// ledger.
const CLEAN_RECORDS: &str = "plants-clean";

/// Each check's seconds on the clean tree as the newest record of it here gives them (`CLEAN_RECORDS`), but for the
/// record of the commit `leave_out` names.
fn clean_secs(state: &Path, leave_out: Option<&str>) -> HashMap<String, u64> {
    let entries = fs::read_dir(state.join(CLEAN_RECORDS)).into_iter().flatten().flatten();
    let entries = entries.filter(|entry| leave_out.is_none_or(|commit| entry.file_name() != commit));
    let mut records: Vec<(SystemTime, PathBuf)> = entries
        .filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.path())))
        .collect();
    records.sort();
    let mut secs = HashMap::new();
    for (_, record) in records {
        for line in fs::read_to_string(record).unwrap_or_default().lines() {
            if let [check, _, took] = line.split(' ').collect::<Vec<_>>()[..]
                && let Ok(took) = took.parse()
            {
                secs.insert(check.to_string(), took);
            }
        }
    }
    secs
}

/// Each plant's seconds as the newest record of it here gives them (`record`), by its ID and name, but for the record of
/// the commit `leave_out` names. Only the order the work starts in, and which share of a split run takes each check
/// (`share_of`), read them, never a verdict.
fn last_secs(state: &Path, leave_out: Option<&str>) -> HashMap<String, u64> {
    let entries = fs::read_dir(state.join("plants")).into_iter().flatten().flatten();
    let entries = entries.filter(|entry| leave_out.is_none_or(|commit| entry.file_name() != commit));
    let mut records: Vec<(SystemTime, PathBuf)> = entries
        .filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.path())))
        .collect();
    records.sort();
    let mut secs = HashMap::new();
    for (_, record) in records {
        for line in fs::read_to_string(record).unwrap_or_default().lines() {
            if let [key, _, _, _, took] = line.split(' ').collect::<Vec<_>>()[..]
                && let Ok(took) = took.parse()
            {
                secs.insert(key.to_string(), took);
            }
        }
    }
    secs
}

/// Adds these lines to this commit's record in this directory of the state directory: `plants`, each plant's verdict
/// (`<ID>/<name> <check> <verdict> <time> <secs>`), which the ledger reads; `CLEAN_RECORDS`, each clean run's seconds.
fn record(state: &Path, dir: &str, commit: &str, lines: &str) -> Result<()> {
    let dir = state.join(dir);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join(commit))
        .map_err(|e| e.to_string())?;
    file.write_all(lines.as_bytes()).map_err(|e| e.to_string())
}
