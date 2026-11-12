//! `temper-v2 dst`: runs the scenarios binary, prints each trace hash, and with `--twice` checks
//! that one seed gives one trace. With `--twice-first N` every seed still runs, but only the first N
//! and those `RED.md` names run a second time: a line of that kind says `twice=false`, and how many
//! were `repeated=`, so it can't be read as every seed twice.
//!
//! The binary comes from the crate `temper-scenarios`, which must link `temper-sim`. It runs with no
//! environment, in an empty directory:
//! - `--list` prints one scenario name per line;
//! - `--invariants` prints one line for each of the suite storm's invariants: its name, a space, and the IDs its
//!   `covers()` names, separated by commas;
//! - `--run <name> --seed <n>` prints exactly one line `trace <hash>` and exits 0 when the scenario
//!   holds;
//! - a failed assertion exits 1 with that line and ends stderr with `<name> seed <n>: <what failed>`,
//!   or fails an `assert!` in the workspace's code. Any other ending is a crash, which is not red and
//!   catches no plant.

use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;

use crate::ledger::{Decl, Tree, decls, red_seeds};
use crate::source::is_plain_name;
use crate::{
    IN_PLANT, Result, SHARED_BUILD, STOP_AT_RED, cargo, git, now, plant, repo_root, run_in_box, state_dir, structure,
    tree_is_commit,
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
    /// Every seed it tried ran twice. A run that repeated only some of them says false.
    pub twice: bool,
    /// How many of the seeds it tried ran a second time.
    pub repeated: u64,
    pub assertion: Vec<u64>,
    pub crash: Vec<u64>,
    pub mismatch: Vec<u64>,
    /// Each seed that did not pass, by its scenario, its seed and why, which is no part of this line: a run's record keeps
    /// it beside these, in `dst-why`.
    pub why: Vec<String>,
}

impl DstLine {
    pub fn clean(&self) -> bool {
        self.assertion.is_empty() && self.crash.is_empty() && self.mismatch.is_empty()
    }

    /// Did this run try this seed?
    pub fn ran(&self, seed: u64) -> bool {
        (self.first..self.first.saturating_add(self.seeds)).contains(&seed) || self.also.contains(&seed)
    }

    /// Did this run repeat what's asked of it? That is every seed, unless `checks/60-dst` at its commit
    /// asks for a sample, whose number comes from `twice_first_in`.
    pub fn repeated_enough(&self, twice_first: Option<u64>) -> bool {
        self.twice || twice_first.is_some_and(|sample| self.repeated >= sample)
    }

    pub fn parse(line: &str) -> Option<DstLine> {
        let field = |key: &str| line.split(' ').find_map(|w| w.strip_prefix(key)?.strip_prefix('='));
        let seeds = |key: &str| -> Vec<u64> {
            let list = field(key).unwrap_or_default().split(',');
            list.filter_map(|s| s.parse().ok()).collect()
        };
        let count: u64 = field("seeds")?.parse().ok()?;
        let also = seeds("also");
        let twice = field("twice")? == "true";
        // A line older than this field repeated all it tried, or nothing.
        let every_seed = count.saturating_add(also.len() as u64);
        let repeated = field("repeated").and_then(|repeated| repeated.parse().ok());
        Some(DstLine {
            scenario: field("scenario")?.to_string(),
            first: field("first").and_then(|first| first.parse().ok()).unwrap_or(0),
            seeds: count,
            also,
            twice,
            repeated: repeated.unwrap_or(if twice { every_seed } else { 0 }),
            assertion: seeds("assertion"),
            crash: seeds("crash"),
            mismatch: seeds("mismatch"),
            why: Vec::new(),
        })
    }

    fn write(&self, time: u64) -> String {
        let csv = |seeds: &[u64]| seeds.iter().map(u64::to_string).collect::<Vec<_>>().join(",");
        format!(
            "scenario={} first={} seeds={} also={} twice={} repeated={} assertion={} crash={} mismatch={} time={time}\n",
            self.scenario,
            self.first,
            self.seeds,
            csv(&self.also),
            self.twice,
            self.repeated,
            csv(&self.assertion),
            csv(&self.crash),
            csv(&self.mismatch)
        )
    }
}

/// The sample a script asks `dst` to repeat, if a line of it, and not a comment, says `--twice-first N`.
/// With none, nothing but every seed twice answers for a scenario.
pub fn twice_first_in(script: &str) -> Option<u64> {
    let lines = script.lines().filter(|line| !line.trim_start().starts_with('#'));
    let mut words = lines.flat_map(str::split_whitespace);
    words.find(|word| *word == "--twice-first")?;
    words.next()?.parse().ok()
}

/// The seed count a script asks `dst` for, if a line of it, and not a comment, says `--seeds N` with a number.
pub fn seeds_in(script: &str) -> Option<u64> {
    let lines = script.lines().filter(|line| !line.trim_start().starts_with('#'));
    let mut words = lines.flat_map(str::split_whitespace);
    words.find(|word| *word == "--seeds")?;
    words.next()?.parse().ok()
}

/// What a run repeats, from its flags: every seed, a sample, or neither. A sample as large as the run
/// repeats every seed, and `--twice` says that.
fn repeats(twice: bool, twice_first: Option<u64>, count: u64) -> (bool, Option<u64>) {
    let every_seed = twice_first.is_some_and(|sample| sample >= count);
    (twice || every_seed, twice_first.filter(|_| !every_seed))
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
    let mut twice_first = None;
    let mut shard = None;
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
            "--twice-first" => twice_first = Some(number("--twice-first")?),
            "--shard" => shard = Some(parse_shard(flags.next().map_or("", String::as_str))?),
            other if !other.starts_with("--") => target = Some(other.to_string()),
            other => return Err(format!("dst: unknown flag {other}")),
        }
    }
    let target = target.ok_or("dst needs a scenario name, names with commas, or all")?;
    if count == Some(0) {
        return Err("--seeds 0 runs nothing, which is no result".to_string());
    }
    if twice_first == Some(0) {
        return Err("--twice-first 0 repeats no sample, so ask for none".to_string());
    }
    if twice && twice_first.is_some() {
        return Err("--twice repeats every seed and --twice-first only some, so ask for one".to_string());
    }
    if shard.is_some() && target != "all" {
        return Err("--shard splits `dst all`, and a scenario named here runs whole".to_string());
    }
    run_in_box()?;

    let root = repo_root()?;
    let scenario_decls: Vec<_> = decls(&root, &Tree::Work)
        .into_iter()
        .filter(|decl| decl.route == "dst" && decl.file.starts_with("scenarios/"))
        .collect();
    let declared: Vec<String> = scenario_decls.iter().map(|decl| decl.check.clone()).collect();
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
    // A stream's plain `temper-v2 dst` in a shared tree builds in a target of its own, `<target>/dst` (the lead, about
    // 6:44 pm): in the tree's target its link met objects another build's incremental session left, and at opt-level
    // 1, ThinLTO with incremental, failed (ws-3, a2-placement). A target its caller names (CARGO_TARGET_DIR: a plant's
    // slot, the gate's continuous runs), and the checks' own run after checks/10-build (SHARED_BUILD), keep theirs, where
    // the binary is built already and cargo builds nothing more (the lead, about 7:37 pm).
    let named = env::var_os("CARGO_TARGET_DIR").is_some() || env::var_os(SHARED_BUILD).is_some();
    let own_target = if named {
        target_dir.clone()
    } else {
        target_dir.join("dst")
    };
    build(&root, &own_target)?;
    let state = state_dir(&root)?;
    // The run is of a copy of what this build left, so a build beside it that links the program anew cannot change
    // the bytes between one seed and the next: the checks below 60 run beside it.
    let own = Nowhere::make_named(&state, "dst-binary")?;
    let binary = own.0.join(BINARY);
    fs::copy(own_target.join("debug").join(BINARY), &binary).map_err(|e| format!("a copy of {BINARY}: {e}"))?;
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
        // What the ledger reads of a suite invariant, its covers line, is what the storm judges it by, its `covers()`.
        let judged = invariants(&binary, &nowhere.0)?;
        for why in invariants_disagree(&scenario_decls, &judged) {
            println!("dst: {why}");
            ok = false;
        }
        // And what `--invariants` prints is the list the suite registers, as its source has it, so a line added to the
        // binary's printing can't name an invariant the storm never runs.
        let read = |path: &str| fs::read_to_string(root.join(path)).unwrap_or_default();
        for why in unregistered(&judged, &registered_invariants(read)) {
            println!("dst: {why}");
            ok = false;
        }
        match shard {
            Some(shard) => in_shard(listed, shard),
            None => listed,
        }
    } else {
        let asked: Vec<String> = target.split(',').map(str::to_string).collect();
        if let Some(name) = asked.iter().find(|name| !listed.contains(name)) {
            return Err(format!("{BINARY} does not list the scenario {name}"));
        }
        asked
    };

    let commit = git(&root, &["rev-parse", "HEAD"])?;
    let clean_tree = tree_is_commit(&root)?;
    let (twice, twice_first) = repeats(twice, twice_first, count.unwrap_or(1));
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
        twice_first,
        stop_at_red: env::var_os(STOP_AT_RED).is_some(),
        quiet: false,
    };
    let bench = Bench {
        root: &root,
        binary: &binary,
        cwd: &nowhere.0,
    };
    let mut crashed = false;
    let mut assertion = false;
    // One binary and one seed give one trace, so a binary byte for byte the same as one that passed these seeds
    // answers as that run did: Sesh, decision 115. A plant's own run never takes one, and a failure is never kept.
    let reuse = (clean_tree && env::var_os(IN_PLANT).is_none() && env::var_os("TEMPER_V2_FRESH").is_none())
        .then(|| passed_before(&root, &state, &binary, &scenarios, &run))
        .flatten();
    if let Some(reuse) = &reuse
        && let Some((at, kept)) = &reuse.passed
    {
        for line in kept.lines() {
            if let Some(line) = DstLine::parse(line) {
                record(&state, &commit, &line)?;
            }
        }
        println!("dst: {} scenario(s), {} seed(s) each", scenarios.len(), run.count);
        println!(
            "dst: this scenarios binary passed these seeds at {}, byte for byte the same, so that answer stands",
            &at[..at.len().min(12)]
        );
        return Ok(ok);
    }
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
    if let Some((index, shards)) = shard {
        println!(
            "dst: shard {} of {shards}: the other shards' scenarios did not run here",
            index + 1
        );
    }
    if let Some(sample) = run.twice_first {
        println!("dst: each seed ran once, and only the first {sample} and each seed RED.md names ran twice");
    }
    if let Some(reuse) = &reuse
        && ok
        && finished
    {
        let text: String = lines.iter().map(|line| line.write(now())).collect();
        fs::create_dir_all(reuse.file.parent().unwrap_or(&state)).ok();
        fs::write(&reuse.file, format!("{commit}\n{text}")).ok();
    }
    // Which seed a run stops at is a race, and any assertion is an answer: the crash beside it is no less wrong.
    if crashed && !(run.stop_at_red && assertion) {
        return Err("a scenario crashed instead of finishing or failing an assertion".to_string());
    }
    Ok(ok)
}

/// Where a binary's pass on these seeds is kept, and that pass, if there is one: the commit and its lines.
struct Reuse {
    file: PathBuf,
    passed: Option<(String, String)>,
}

/// The binary's bytes, the scenarios, and every seed each runs and repeats name a pass.
fn passed_before(root: &Path, state: &Path, binary: &Path, scenarios: &[String], run: &SeedRun) -> Option<Reuse> {
    let bytes = git(root, &["hash-object", "--no-filters", &binary.to_string_lossy()]).ok()?;
    let mut text = format!(
        "{bytes}\nfirst={} count={} twice={} twice_first={:?}\n",
        run.first, run.count, run.twice, run.twice_first
    );
    for scenario in scenarios {
        let reds: Vec<String> = run
            .reds
            .iter()
            .filter(|(name, _)| name == scenario)
            .map(|(_, seed)| seed.to_string())
            .collect();
        text.push_str(&format!("{scenario} {}\n", reds.join(",")));
    }
    let dir = state.join("dst-passed");
    fs::create_dir_all(&dir).ok()?;
    let key_file = dir.join(format!("key-{}", std::process::id()));
    fs::write(&key_file, &text).ok()?;
    let key = git(root, &["hash-object", "--no-filters", &key_file.to_string_lossy()]);
    fs::remove_file(&key_file).ok();
    let key = key.ok()?;
    let file = dir.join(key);
    let passed = fs::read_to_string(&file).ok().and_then(|kept| {
        let (at, lines) = kept.split_once('\n')?;
        Some((at.to_string(), lines.to_string()))
    });
    Some(Reuse { file, passed })
}

/// `i/n`, from 1, as the place in the list it starts from and how many shards there are.
fn parse_shard(value: &str) -> Result<(usize, usize)> {
    let parsed = value
        .split_once('/')
        .and_then(|(index, shards)| Some((index.parse::<usize>().ok()?, shards.parse::<usize>().ok()?)));
    match parsed {
        Some((index, shards)) if index >= 1 && index <= shards => Ok((index - 1, shards)),
        _ => Err(format!("--shard: {value:?} is not i/n with i from 1 to n")),
    }
}

/// Every nth scenario, whole. A scenario never splits across shards, so a line in the results is still one
/// scenario on all its seeds, and the shards of one commit together are every scenario once.
fn in_shard(listed: Vec<String>, (index, shards): (usize, usize)) -> Vec<String> {
    let in_it = |(at, _): &(usize, String)| at % shards == index;
    listed
        .into_iter()
        .enumerate()
        .filter(in_it)
        .map(|(_, name)| name)
        .collect()
}

/// Sesh: "building same stuff many times". `-p` alone settles features for this crate's tree, so its
/// dependencies come out unlike those `cargo build --workspace` made, and every crate above them builds
/// a second time in the same directory. `--workspace --bin` settles them as that build does and still
/// builds only this program and what it links, in the target `dst_cmd` picks.
fn build(root: &Path, target: &Path) -> Result<()> {
    let out = cargo()
        .args(["build", "-q", "--locked", "--workspace", "--bin", BINARY])
        .arg("--target-dir")
        .arg(target)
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

/// A directory of this run's own, empty for the binary to run in, gone when the run ends.
struct Nowhere(PathBuf);

impl Nowhere {
    fn make(state: &Path) -> Result<Nowhere> {
        Nowhere::make_named(state, "dst-nowhere")
    }

    fn make_named(state: &Path, name: &str) -> Result<Nowhere> {
        let dir = state.join(format!("{name}-{}", std::process::id()));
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

/// Each of the storm's invariants, by its name, with the IDs its `covers()` names, as `--invariants` prints them.
fn invariants(binary: &Path, cwd: &Path) -> Result<Vec<(String, Vec<String>)>> {
    let out = scenario_command(binary, cwd)
        .arg("--invariants")
        .output()
        .map_err(|e| format!("{}: {e}", binary.display()))?;
    if !out.status.success() {
        return Err(format!("{BINARY} --invariants failed"));
    }
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let mut found = vec![];
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let (name, ids) = line.split_once(' ').unwrap_or((line, ""));
        if !is_plain_name(name) {
            return Err(format!(
                "{BINARY} --invariants names {name:?}, which is not one plain word"
            ));
        }
        let ids = ids
            .split(',')
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .map(str::to_string);
        found.push((name.to_string(), ids.collect()));
    }
    Ok(found)
}

/// Where a suite invariant's covers lines and its `covers()` part: each invariant's lines name the IDs its code does,
/// and a line names only an invariant the storm has, one registered in the suite's own list, which a new file alone
/// can't add.
fn invariants_disagree(decls: &[Decl], judged: &[(String, Vec<String>)]) -> Vec<String> {
    let mut disagree = vec![];
    for (name, ids) in judged {
        let mut lines: Vec<String> = decls
            .iter()
            .filter(|decl| decl.invariant.as_deref() == Some(name.as_str()))
            .flat_map(|decl| decl.ids.iter().cloned())
            .collect();
        lines.sort();
        lines.dedup();
        let mut code = ids.clone();
        code.sort();
        code.dedup();
        if lines != code {
            disagree.push(format!(
                "the invariant {name}'s covers() names {code:?}, and its covers lines {lines:?}"
            ));
        }
    }
    for decl in decls {
        let Some(invariant) = &decl.invariant else { continue };
        if !judged.iter().any(|(name, _)| name == invariant) {
            disagree.push(format!(
                "{}: its covers line names the invariant {invariant}, which the storm does not have (`--invariants`), \
                 so no `covers()` holds its IDs",
                decl.file
            ));
        }
    }
    disagree
}

/// The storm's invariants as scenarios/suite/invariant.rs registers them, read from source: each
/// `Box::new(super::<file>::<Type>` in `every()`, by the string its `impl Invariant for <Type>` in
/// `scenarios/suite/<file>.rs` returns from `fn name`. An entry it can't read is named as unread, so it agrees with
/// nothing.
fn registered_invariants(read: impl Fn(&str) -> String) -> Vec<String> {
    let list = read("scenarios/suite/invariant.rs");
    let every = list.find("pub fn every()").map_or("", |at| &list[at..]);
    let body = every.find("vec![").map_or("", |at| {
        let rest = &every[at..];
        &rest[..rest.find(']').unwrap_or(rest.len())]
    });
    let mut names = vec![];
    for entry in body.split("Box::new(super::").skip(1) {
        let name = entry.split_once("::").and_then(|(file, rest)| {
            let ty: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
            let source = read(&format!("scenarios/suite/{file}.rs"));
            let implemented = source.find(&format!("impl Invariant for {ty} "))?;
            let impl_body = &source[implemented..];
            let named = impl_body.find("fn name(")?;
            let after = &impl_body[named..];
            let next_fn = after[1..].find("fn ").map_or(after.len(), |at| at + 1);
            let literal = after[..next_fn].split('"').nth(1)?;
            Some(literal.to_string())
        });
        names.push(name.unwrap_or_else(|| format!("<unread: {}>", entry.lines().next().unwrap_or_default().trim())));
    }
    names
}

/// The rules above on made-up sources, lists and runs: what `dst all` refuses and what it lets through.
pub fn invariant_cases() -> (usize, Vec<String>) {
    let list = "pub fn every() -> Vec<Box<dyn Invariant>> {\n    vec![\n        Box::new(super::inv_a::First),\n        \
                Box::new(super::inv_b::Second::default()),\n    ]\n}\n";
    let file_a = "impl Invariant for First {\n    fn name(&self) -> &'static str {\n        \"first\"\n    }\n}\n";
    let file_b = "impl Invariant for Second {\n    fn name(&self) -> &'static str {\n        \"second\"\n    }\n}\n";
    let read = |path: &str| match path {
        "scenarios/suite/invariant.rs" => list.to_string(),
        "scenarios/suite/inv_a.rs" => file_a.to_string(),
        "scenarios/suite/inv_b.rs" => file_b.to_string(),
        _ => String::new(),
    };
    let registered = registered_invariants(read);
    let printed = |names: &[&str]| -> Vec<(String, Vec<String>)> {
        names.iter().map(|name| ((*name).to_string(), vec![])).collect()
    };
    let mut broken = vec![];
    if registered != ["first", "second"] {
        broken.push(format!(
            "the registered list reads as {registered:?}, not [\"first\", \"second\"]"
        ));
    }
    let agree: [(&str, &[&str], bool); 4] = [
        ("the binary prints the registered list", &["second", "first"], true),
        (
            "the binary prints one the suite does not register",
            &["first", "second", "forged"],
            false,
        ),
        ("the binary leaves one out", &["first"], false),
        ("the binary prints one twice", &["first", "first", "second"], false),
    ];
    for (what, names, holds) in agree {
        if unregistered(&printed(names), &registered).is_empty() != holds {
            let verdict = if holds {
                "must agree, and did not"
            } else {
                "must disagree, and did not"
            };
            broken.push(format!("the registered invariants: when {what}, the lists {verdict}"));
        }
    }
    let run = |code: i32, stderr: &str| Output {
        status: std::os::unix::process::ExitStatusExt::from_raw(code << 8),
        stdout: b"trace h\n".to_vec(),
        stderr: stderr.as_bytes().to_vec(),
    };
    let one = run(1, "it seed 3: transition 4: first (S-X) broke: y\n");
    let two = run(
        1,
        "it seed 3: trace check: G-ACK is broken\nit seed 3: transition 4: first (S-X) broke: y\n",
    );
    let root = Path::new("/");
    if !matches!(classify(root, "it", 3, &one), Outcome::Assertion(_)) {
        broken.push("a seed's one failure line must read as an assertion".to_string());
    }
    if !matches!(classify(root, "it", 3, &two), Outcome::Crash(_)) {
        broken.push("a seed with two failure lines must read as a crash".to_string());
    }
    let names = |names: &[&str]| -> Vec<String> { names.iter().map(|name| (*name).to_string()).collect() };
    if listed_twice(&names(&["first", "second"])).is_some() {
        broken.push("a list of scenarios that names each once must be taken".to_string());
    }
    if listed_twice(&names(&["first", "second", "first"])).is_none_or(|name| name != "first") {
        broken.push("a list of scenarios that names one twice must be refused for it".to_string());
    }
    (agree.len() + 5, broken)
}

/// A scenario `--list` names twice. `--run` takes the first of a name, so a second could run in the place of the
/// first, and a red recorded of one would count for the other.
fn listed_twice(names: &[String]) -> Option<&String> {
    let mut seen = BTreeSet::new();
    names.iter().find(|name| !seen.insert(name.as_str()))
}

/// Where what `--invariants` printed and what the suite registers part, by name.
fn unregistered(judged: &[(String, Vec<String>)], registered: &[String]) -> Vec<String> {
    let mut printed: Vec<&str> = judged.iter().map(|(name, _)| name.as_str()).collect();
    let mut listed: Vec<&str> = registered.iter().map(String::as_str).collect();
    printed.sort_unstable();
    listed.sort_unstable();
    if printed == listed {
        return vec![];
    }
    vec![format!(
        "{BINARY} --invariants prints {printed:?}, and scenarios/suite/invariant.rs registers {listed:?}"
    )]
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
    if let Some(name) = listed_twice(&names) {
        return Err(format!("{BINARY} lists {name:?} twice, and `--run` takes the first"));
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
    // A scenario says how it failed once. A second line of that form, as a line added to the binary could print, would
    // say what failed in other words than the scenario's.
    let failure_lines = stderr
        .lines()
        .filter(|l| l.starts_with(&format!("{scenario} seed {seed}: ")))
        .count();
    if failure_lines > 1 {
        return Outcome::Crash(format!("{failure_lines} lines say how seed {seed} failed, not one"));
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
    /// Repeat only this many of the first seeds, and those `reds` names, and no other.
    twice_first: Option<u64>,
    /// End at the first seed that fails, for a run that only needs to know one does.
    stop_at_red: bool,
    /// Print nothing per seed. A fixture's failures are no scenario's, and the gate reads these lines.
    quiet: bool,
}

impl SeedRun {
    /// Does this seed run a second time?
    fn repeats(&self, scenario: &str, seed: u64) -> bool {
        let in_sample = |sample: u64| {
            (self.first..self.first.saturating_add(sample)).contains(&seed)
                || self.reds.iter().any(|(name, red)| name == scenario && *red == seed)
        };
        self.twice || self.twice_first.is_some_and(in_sample)
    }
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
                    let one = run_seed(bench, scenario, seed, run.repeats(scenario, seed));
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
    let say = |text: String| {
        if !run.quiet {
            println!("{text}");
        }
    };
    let mut lines = Vec::new();
    for scenario in scenarios {
        let mut line = DstLine {
            scenario: scenario.to_string(),
            first: run.first,
            seeds: run.count,
            also: also_of(scenario).into_iter().collect(),
            twice: run.twice,
            repeated: 0,
            assertion: Vec::new(),
            crash: Vec::new(),
            mismatch: Vec::new(),
            why: Vec::new(),
        };
        for (_, seed, one) in done.iter().filter(|(of, ..)| *of == scenario.as_str()) {
            line.repeated = line.repeated.saturating_add(u64::from(run.repeats(scenario, *seed)));
            let hash = one.hash.as_deref().unwrap_or("-");
            match &one.outcome {
                Outcome::Pass => say(format!("{scenario} seed {seed} trace {hash}")),
                Outcome::Assertion(text) => {
                    say(format!("{scenario} seed {seed} trace {hash} FAILED: {text}"));
                    line.assertion.push(*seed);
                    line.why
                        .push(format!("scenario={scenario} seed={seed} assertion={text}"));
                    if clean_tree {
                        say(format!(
                            "  RED.md line: scenario={scenario} seed={seed} commit={commit} assertion={text}"
                        ));
                    }
                }
                Outcome::Crash(text) => {
                    say(format!("{scenario} seed {seed} CRASHED, which is not red: {text}"));
                    line.crash.push(*seed);
                    line.why.push(format!("scenario={scenario} seed={seed} crash={text}"));
                }
                Outcome::Mismatch(a, b) => {
                    say(format!(
                        "{scenario} seed {seed} NOT DETERMINISTIC: trace {a} then trace {b}"
                    ));
                    line.mismatch.push(*seed);
                    line.why.push(format!(
                        "scenario={scenario} seed={seed} mismatch=trace {a} then trace {b}"
                    ));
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
    file.write_all(line.write(now()).as_bytes())
        .map_err(|e| e.to_string())?;
    // What failed and why, one line each, in a directory of its own: the one above holds a line for each scenario, and
    // nothing here is a result to read as one.
    if line.why.is_empty() {
        return Ok(());
    }
    let dir = state.join("dst-why");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join(commit))
        .map_err(|e| e.to_string())?;
    let said: String = line
        .why
        .iter()
        .map(|why| format!("{}\n", why.replace('\n', " ")))
        .collect();
    file.write_all(said.as_bytes()).map_err(|e| e.to_string())
}

// ---- what a sample still catches, on a program of its own ----

/// Stands in for the scenarios binary, so nothing here turns on what the real scenarios do. A trace
/// that holds the shell's process id is one no two runs share.
const SAMPLE_PROGRAM: &str = r#"#!/bin/sh
case "$2 $4" in
  "flaky_in_the_sample 3"|"flaky_outside 25"|"flaky_on_its_red 25"|"flaky_on_a_red_past_the_run 99") echo "trace $$" ;;
  "fails_outside 25") echo "trace 1"; echo "fails_outside seed 25: it failed" >&2; exit 1 ;;
  "crashes_outside 25") echo "trace 1"; exit 3 ;;
  *) echo "trace 1" ;;
esac
"#;
const SAMPLE_SEEDS: u64 = 30;
const SAMPLE: u64 = 5;

/// One scenario under one way of repeating seeds, and the line it must come to.
struct SampleCase {
    what: &'static str,
    scenario: &'static str,
    twice: bool,
    twice_first: Option<u64>,
    reds: &'static [u64],
    assertion: &'static [u64],
    crash: &'static [u64],
    mismatch: &'static [u64],
    repeated: u64,
}

/// A scenario with nothing wrong, under a sample: what each case below changes it from.
const SAMPLED: SampleCase = SampleCase {
    what: "a scenario with nothing wrong passes",
    scenario: "steady",
    twice: false,
    twice_first: Some(SAMPLE),
    reds: &[],
    assertion: &[],
    crash: &[],
    mismatch: &[],
    repeated: SAMPLE,
};

const SAMPLE_CASES: [SampleCase; 9] = [
    SAMPLED,
    SampleCase {
        what: "a trace that differs on a seed in the sample fails",
        scenario: "flaky_in_the_sample",
        mismatch: &[3],
        ..SAMPLED
    },
    SampleCase {
        what: "an assertion on a seed outside the sample fails, since every seed runs",
        scenario: "fails_outside",
        assertion: &[25],
        ..SAMPLED
    },
    SampleCase {
        what: "a crash on a seed outside the sample fails, since every seed runs",
        scenario: "crashes_outside",
        crash: &[25],
        ..SAMPLED
    },
    SampleCase {
        what: "a trace that differs on a seed RED.md names, past the sample, fails",
        scenario: "flaky_on_its_red",
        reds: &[25],
        mismatch: &[25],
        repeated: SAMPLE + 1,
        ..SAMPLED
    },
    SampleCase {
        what: "a trace that differs on a seed RED.md names, past the run, fails",
        scenario: "flaky_on_a_red_past_the_run",
        reds: &[99],
        mismatch: &[99],
        repeated: SAMPLE + 1,
        ..SAMPLED
    },
    // What a sample gives up, written down: this is why nothing may read its line as every seed twice.
    SampleCase {
        what: "a trace that differs only outside the sample is not seen, and the line says twice=false",
        scenario: "flaky_outside",
        ..SAMPLED
    },
    SampleCase {
        what: "that same trace fails under --twice",
        scenario: "flaky_outside",
        twice: true,
        twice_first: None,
        mismatch: &[25],
        repeated: SAMPLE_SEEDS,
        ..SAMPLED
    },
    SampleCase {
        what: "that same trace fails under a sample as large as the run, which is --twice",
        scenario: "flaky_outside",
        twice_first: Some(SAMPLE_SEEDS),
        mismatch: &[25],
        repeated: SAMPLE_SEEDS,
        ..SAMPLED
    },
];

/// What each way of repeating seeds catches, through the code `dst` itself runs, and what a line of it
/// says when it is read back. Returns how many cases ran, and what broke.
pub fn sample_cases() -> Result<(usize, Vec<String>)> {
    let dir = Nowhere::make(&env::temp_dir())?;
    let binary = dir.0.join("scenarios");
    fs::write(&binary, SAMPLE_PROGRAM).map_err(|e| e.to_string())?;
    fs::set_permissions(&binary, fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
    let bench = Bench {
        root: &dir.0,
        binary: &binary,
        cwd: &dir.0,
    };
    let mut broken = Vec::new();
    for case in &SAMPLE_CASES {
        let (twice, twice_first) = repeats(case.twice, case.twice_first, SAMPLE_SEEDS);
        let run = SeedRun {
            first: 0,
            count: SAMPLE_SEEDS,
            reds: case.reds.iter().map(|red| (case.scenario.to_string(), *red)).collect(),
            twice,
            twice_first,
            stop_at_red: false,
            quiet: true,
        };
        let names = [case.scenario.to_string()];
        let lines = run_scenarios(&bench, &names, &run, "no commit", false);
        let read_back = lines.first().and_then(|line| DstLine::parse(&line.write(0)));
        let as_it_must = read_back.is_some_and(|line| {
            (
                line.assertion.as_slice(),
                line.crash.as_slice(),
                line.mismatch.as_slice(),
            ) == (case.assertion, case.crash, case.mismatch)
                && line.repeated == case.repeated
                && line.twice == (case.repeated == SAMPLE_SEEDS)
                && line.seeds == SAMPLE_SEEDS
        });
        if !as_it_must {
            let said = lines.first().map_or(String::new(), |line| line.write(0));
            broken.push(format!("a sample: {}, and the line was {}", case.what, said.trim_end()));
        }
    }
    // Lines from before `repeated=` say what they did by `twice=` alone.
    let older = |twice: &str| format!("scenario=a first=0 seeds=8 also=99 twice={twice} assertion= crash= mismatch=");
    for (twice, repeated) in [("true", 9), ("false", 0)] {
        if DstLine::parse(&older(twice)).is_none_or(|line| line.repeated != repeated) {
            broken.push(format!(
                "a sample: a line from before repeated= with twice={twice} must say {repeated}"
            ));
        }
    }
    // A flag counts only where it runs: on a line of the script, and not in a comment beside it.
    let asked =
        "# back to --twice, not --twice-first 7\ndst all --seeds \"$(cat checks/dst-seeds)\" --twice-first 20\n";
    let not_asked = "# not --twice-first 20\ndst all --seeds \"$(cat checks/dst-seeds)\" --twice\n";
    if twice_first_in(asked) != Some(20) || twice_first_in(not_asked).is_some() {
        broken.push("a sample: --twice-first must be read from the script's command, never its comments".to_string());
    }
    Ok((SAMPLE_CASES.len().saturating_add(2), broken))
}
