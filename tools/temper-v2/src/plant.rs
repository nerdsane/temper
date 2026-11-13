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

const NOT_A_PLANT: [&str; 6] = ["checks/", "tools/", "plants/", "promises/", ".claude/", "AGENTS.md"];
const SCENARIO_ITSELF: [&str; 2] = ["scenarios/", "crates/temper-scenarios/"];
const HEADER_KEYS: [&str; 5] = ["check:", "why:", "invariant:", "by:", "line:"];
/// The verdict of a plant that names no line and no invariant when its check exits 1: red, but nothing shows the plant's
/// bug is what failed it, so it is never caught and no row counts it.
pub const UNCONFIRMED: &str = "red-reason-unconfirmed";

pub fn slots() -> usize {
    thread::available_parallelism().map_or(1, |n| (n.get() / 4).max(1))
}

pub struct Plant {
    pub id: String,
    pub name: String,
    pub file: String,
    pub check: String,
    pub invariant: Option<String>,
    pub line: Option<String>,
    pub by: Option<String>,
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
        plants.push(Plant {
            id: id.to_string(),
            name: name.to_string(),
            check: check.unwrap_or_default().trim().to_string(),
            invariant: invariant.map(|i| i.trim().to_string()),
            line: line.map(|l| l.trim().to_string()),
            by: by.map(str::trim).filter(|b| !b.is_empty()).map(str::to_string),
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
}

impl Bench {
    fn new(root: &Path, slot: usize, head: &str) -> Result<Bench> {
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
        command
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

    fn base(&self, check: &str, results: &[DstLine]) -> Result<(i32, String)> {
        let seeds_needed = self.seeds.parse().unwrap_or(u64::MAX);
        let repeated = |l: &DstLine| l.repeated_enough(self.twice_first);
        let is_it = |l: &&DstLine| l.scenario == check && repeated(l) && l.seeds >= seeds_needed;
        let found: Vec<&DstLine> = results.iter().filter(is_it).collect();
        if !found.is_empty() {
            return Ok((i32::from(!found.iter().all(|l| l.clean())), String::new()));
        }
        self.reset()?;
        self.run_check(check, false)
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

    fn try_plant(&self, plant: &Plant, bases: &HashMap<String, (i32, String)>) -> Result<(&'static str, String)> {
        if !is_plain_name(&plant.check) {
            return Ok((
                "error",
                format!("its header names no check it can run: {:?}", plant.check),
            ));
        }
        let Some((base_code, base_said)) = bases.get(&plant.check) else {
            return Ok(("error", format!("{} has no answer without the plant", plant.check)));
        };
        let Ok(patch) = git(&self.worktree, &["show", &format!("HEAD:{}", plant.file)]) else {
            return Ok(("error", format!("{} does not read at this commit", plant.file)));
        };
        self.reset()?;
        let scenario = !self.is_script(&plant.check);
        if let Some(why) = before_the_plant(plant, scenario, *base_code, base_said, &patch) {
            return Ok(("error", why));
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
        let (code, text) = self.run_check(&plant.check, true)?;
        if tree_hash(&self.worktree)? != tree {
            return Ok(("error", "the tree changed while the plant built or ran".to_string()));
        }
        if let Some(why) = kept_the_base(&plant.check, *base_code, base_said, &text) {
            return Ok(("error", why));
        }
        let (invariant, line) = (plant.invariant.as_deref(), plant.line.as_deref());
        Ok(judged(&plant.check, scenario, invariant, line, code, &text))
    }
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

fn failed_seed<'a>(line: &'a str, check: &str) -> Option<&'a str> {
    let rest = line.strip_prefix(&format!("{check} seed "))?;
    let (seed, rest) = rest.split_once(" trace ")?;
    let (hash, said) = rest.split_once(" FAILED: ")?;
    let digits = !seed.is_empty() && seed.bytes().all(|b| b.is_ascii_digit());
    (digits && !hash.is_empty() && !hash.contains(' ')).then_some(said)
}

fn broke(line: &str, check: &str, invariant: &str) -> bool {
    let Some(said) = failed_seed(line, check) else {
        return false;
    };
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
    let cases: [Case<'_>; 12] = [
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
    (cases.len() + line_cases + base_cases, broken)
}

type BaseCase<'a> = (&'a str, Option<&'a str>, bool, i32, &'a str, bool);

fn base_cases() -> (usize, Vec<String>) {
    let line = "Arc keyed by a bare app name";
    let base_red =
        "scope: crates/temper-io/src/listen.rs: Arc shares a trait object, and nothing can read what one holds";
    let patch =
        "diff --git a/x.rs b/x.rs\n--- a/x.rs\n+++ b/x.rs\n@@ -1 +1,2 @@\n fn f() {}\n+static CATALOG: u8 = 0;\n";
    let cases: [BaseCase<'_>; 8] = [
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
    let passed = passed_at(&state, &head);
    let mut bases = HashMap::new();
    let checks: BTreeSet<&str> = chosen
        .iter()
        .map(|plant| plant.check.as_str())
        .filter(|check| is_plain_name(check))
        .collect();
    let to_run: Vec<&str> = checks
        .into_iter()
        .filter(|check| {
            let by_line = chosen.iter().any(|p| p.check == *check && p.line.is_some());
            let known = !by_line && passed.iter().any(|name| name == check);
            if known {
                bases.insert(check.to_string(), (0, String::new()));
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
                    let answer = bench.base(check, results);
                    if let Ok(mut answers) = answers.lock() {
                        answers.push((check.to_string(), answer));
                    }
                }
            });
        }
    });
    for (check, answer) in answers.into_inner().unwrap_or_default() {
        bases.insert(check, answer?);
    }

    let next = AtomicUsize::new(0);
    let done = Mutex::new(Vec::new());
    thread::scope(|scope| {
        for bench in &benches {
            let (chosen, next, done, bases) = (&chosen, &next, &done, &bases);
            scope.spawn(move || {
                while let Some(plant) = chosen.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let started = Instant::now();
                    let tried = bench.try_plant(plant, bases);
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
        ok &= *verdict == "caught" || *verdict == UNCONFIRMED;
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
