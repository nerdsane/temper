//! The promise ledger: one row per SPEC ID, computed from git and the check results on main.
//!
//! A row counts as met only under docs/VERIFICATION.md's rule. Nothing here reads an agent's
//! report, and everything but the history of red and green is read at one commit alone, the last on
//! main with a green gate. A check that names an ID but never ran counts for nothing,
//! and so does a `RED.md` line that entered history after green, whose commit the simulator was never
//! seen failing at, whose seed does not pass at the tip, or whose scenario changed or whose code did
//! not between red and green.

use std::cell::OnceCell;
use std::collections::{BTreeSet, HashMap};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use crate::dst::{self, DstLine, twice_first_in};
use crate::json::quote;
use crate::plant::{self, PlantLine};
use crate::push;
use crate::source::{attributes, is_plain_name, scan, source_files};
use crate::structure;
use crate::{
    Record, Result, all_records, cargo, check_scripts, git, git_opt, git_paths, git_raw, is_ancestor, is_executable,
    repo_root,
};

pub const ROUTES: [&str; 6] = ["proven", "runtime", "dst", "qa", "structure", "budget"];
/// Where a check may declare what it covers: a script in its own text, a scenario in its own source.
const DECLARED_IN: [&str; 2] = ["checks", "scenarios"];
/// Everywhere but these, a covers line would claim a check it is not part of. These speak of covers
/// lines without being one: the rules, the tool that reads them, and patches of plants that plant one.
const MAY_MENTION_COVERS: [&str; 7] = [
    ".",
    ":(exclude)checks",
    ":(exclude)scenarios",
    ":(exclude)plants",
    ":(exclude)tools",
    ":(exclude)AGENTS.md",
    ":(exclude)docs/VERIFICATION.md",
];
/// The code behind a scenario is what lies here, apart from the scenarios crate itself.
const CODE: [&str; 2] = ["crates", "vendor"];
const SCENARIO_CRATE: &str = "crates/temper-scenarios/";
/// Where the scenarios binary lists each unit's scenarios: a new unit only gains lines here.
const SCENARIO_MAIN: &str = "crates/temper-scenarios/src/main.rs";
const SCENARIO_BINARY: &str = "temper-scenarios";
const COVERS_LINE: &str = r"(^|[^A-Za-z0-9_])covers[[:space:]]*=[[:space:]]*\[";

// ---- reading a tree ----

/// Where to read from: a commit, or the working tree with its uncommitted changes.
pub enum Tree {
    At(String),
    Work,
}

impl Tree {
    pub fn read(&self, root: &Path, path: &str) -> Option<String> {
        match self {
            Tree::At(rev) => git(root, &["show", &format!("{rev}:{path}")]).ok(),
            Tree::Work => fs::read_to_string(root.join(path)).ok(),
        }
    }

    pub fn files(&self, root: &Path, dir: &str) -> Vec<String> {
        let listing = match self {
            Tree::At(rev) => git_paths(root, &["ls-tree", "-r", "--name-only", rev, "--", dir]),
            Tree::Work => git_paths(
                root,
                &["ls-files", "--cached", "--others", "--exclude-standard", "--", dir],
            ),
        };
        listing.unwrap_or_default()
    }

    /// The files under `paths` holding a line that matches `pattern`.
    fn grep(&self, root: &Path, pattern: &str, paths: &[&str]) -> Vec<String> {
        let mut args = vec!["grep", "-l", "-I", "-E", pattern];
        let prefix = match self {
            Tree::At(rev) => {
                args.push(rev);
                format!("{rev}:")
            }
            Tree::Work => {
                args.insert(1, "--untracked");
                String::new()
            }
        };
        args.push("--");
        args.extend(paths);
        let found = git_paths(root, &args).unwrap_or_default();
        found
            .iter()
            .map(|l| l.strip_prefix(&prefix).unwrap_or(l).to_string())
            .collect()
    }
}

// ---- covers lines ----

/// One `covers = ["S-..."]` line, with the route beside it, and the name of the check it declares:
/// a `check = "..."` beside it, or else the file's stem. Under `scenarios/suite/` it may also name the invariant that
/// holds those IDs (`invariant = "..."`): one of the storm's invariants, by the name its failure gives it, which
/// `temper-v2 dst all` holds to the invariant's `covers()`. Such an ID counts on a plant that invariant catches, never
/// on a red, since an invariant written over code that already exists has no red to show.
pub struct Decl {
    pub file: String,
    pub check: String,
    pub route: String,
    pub ids: Vec<String>,
    pub invariant: Option<String>,
    /// Who owns the invariant, `owner = "<stream>"` beside it: no plant of its owner's counts for it.
    pub owner: Option<String>,
}

/// Where the suite's invariants are declared.
pub const SUITE: &str = "scenarios/suite/";

/// The names the suite's own registry gives its scenarios: each `name: "..."` in `scenarios/suite/mod.rs`.
fn suite_scenarios(root: &Path, tree: &Tree) -> Vec<String> {
    let text = tree.read(root, &format!("{SUITE}mod.rs")).unwrap_or_default();
    let named = text.lines().filter_map(|line| line.trim().strip_prefix("name:"));
    named
        .filter_map(|value| quoted(value.trim()))
        .map(str::to_string)
        .collect()
}

fn field<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let mut from = 0;
    while let Some(found) = line[from..].find(key) {
        let start = from + found;
        from = start + key.len();
        let inside_a_word = line[..start]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_alphanumeric() || c == '_');
        if let (false, Some(value)) = (inside_a_word, line[from..].trim_start().strip_prefix('=')) {
            return Some(value.trim_start());
        }
    }
    None
}

fn quoted(value: &str) -> Option<&str> {
    value.strip_prefix('"')?.split('"').next()
}

/// A declaration is its covers line and the lines around it, up to two away, with no blank line
/// or other covers line between.
pub fn parse_decls(file: &str, text: &str) -> Vec<Decl> {
    let lines: Vec<&str> = text.lines().collect();
    let ends_block = |line: &str| !line.chars().any(char::is_alphanumeric) || field(line, "covers").is_some();
    let beside = |i: usize, key: &str| -> Option<String> {
        let below = lines[i + 1..].iter().take(2).take_while(|l| !ends_block(l));
        let above = lines[..i].iter().rev().take(2).take_while(|l| !ends_block(l));
        let mut block = std::iter::once(&lines[i]).chain(below).chain(above);
        block.find_map(|l| field(l, key).and_then(quoted)).map(str::to_string)
    };
    let stem = Path::new(file)
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    let mut found = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let Some(value) = field(line, "covers").and_then(|v| v.strip_prefix('[')) else {
            continue;
        };
        let ids = value.split(']').next().unwrap_or_default().split(',');
        let ids = ids.map(|id| id.trim().trim_matches('"').to_string());
        found.push(Decl {
            file: file.to_string(),
            check: beside(i, "check").unwrap_or_else(|| stem.clone()),
            route: beside(i, "route").unwrap_or_default(),
            ids: ids.filter(|id| !id.is_empty()).collect(),
            invariant: beside(i, "invariant"),
            owner: beside(i, "owner"),
        });
    }
    found
}

pub fn decls(root: &Path, tree: &Tree) -> Vec<Decl> {
    let files = tree.grep(root, COVERS_LINE, &DECLARED_IN);
    let read = files.iter().filter_map(|f| Some((f, tree.read(root, f)?)));
    read.flat_map(|(f, text)| parse_decls(f, &text)).collect()
}

// ---- RED.md ----

/// A line `scenario=<name> seed=<n> commit=<sha> assertion=<text>` in a `RED.md`, as `temper-v2 dst`
/// prints it.
struct Red {
    scenario: String,
    seed: u64,
    commit: String,
}

fn parse_red(line: &str) -> Option<Red> {
    let field = |key: &str| {
        let words = line.split_whitespace();
        words.map(|w| w.trim_matches('`')).find_map(|w| w.strip_prefix(key))
    };
    Some(Red {
        scenario: field("scenario=")?.to_string(),
        seed: field("seed=")?.parse().ok()?,
        commit: field("commit=")?.to_string(),
    })
}

impl Red {
    /// Results are kept under full commit ids. A commit git doesn't know stays as written and matches
    /// nothing, so it can't count.
    fn with_full_commit(mut self, root: &Path) -> Red {
        let commit = format!("{}^{{commit}}", self.commit);
        if let Some(full) = git_opt(root, &["rev-parse", "--verify", "--quiet", &commit]) {
            self.commit = full;
        }
        self
    }
}

/// The lines of every `RED.md` that say which scenario they are about.
fn red_lines(root: &Path, tree: &Tree) -> Vec<String> {
    let files = tree.grep(root, "scenario=", &[":(glob)**/RED.md"]);
    let texts = files.iter().filter_map(|f| tree.read(root, f));
    let lines = texts.flat_map(|t| t.lines().map(str::to_string).collect::<Vec<_>>());
    lines.filter(|l| l.contains("scenario=")).collect()
}

/// Every scenario and seed that a `RED.md` in the working tree names. Green must pass these too: a
/// scenario that fails only on a seed no run tries has shown nothing.
pub fn red_seeds(root: &Path) -> Vec<(String, u64)> {
    let lines = red_lines(root, &Tree::Work);
    let reds = lines.iter().filter_map(|line| parse_red(line));
    reds.map(|red| (red.scenario, red.seed)).collect()
}

// ---- the IDs ----

/// SPEC lives outside this repo, at the path in `TEMPER_V2_SPEC`. A check that can't read it can't
/// answer, so a missing path is an error.
fn spec_path() -> Result<PathBuf> {
    env::var_os("TEMPER_V2_SPEC")
        .map(PathBuf::from)
        .ok_or_else(|| "TEMPER_V2_SPEC does not say where SPEC.md is".to_string())
}

/// Each `### <ID> <title>` heading in SPEC with its `- Route:` word, in SPEC's order.
fn spec_entries(path: &Path) -> Result<Vec<(String, String)>> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let is_id = |word: &&str| {
        let digits = word.rsplit('-').next().unwrap_or_default();
        !digits.is_empty()
            && digits.chars().all(|c| c.is_ascii_digit())
            && word.starts_with(|c: char| c.is_ascii_uppercase())
            && word.contains('-')
    };
    let mut entries: Vec<(String, String)> = Vec::new();
    let mut in_entry = false;
    for line in text.lines() {
        if line.starts_with("## ") {
            in_entry = false;
        } else if let Some(heading) = line.strip_prefix("### ") {
            let id = heading.split_whitespace().next().filter(is_id);
            in_entry = id.is_some();
            entries.extend(id.map(|id| (id.to_string(), String::new())));
        } else if let (true, Some(route)) = (in_entry, line.strip_prefix("- Route:"))
            && let Some(entry) = entries.last_mut()
            && entry.1.is_empty()
        {
            entry.1 = route.trim().to_string();
        }
    }
    match entries.iter().find(|(_, route)| !ROUTES.contains(&route.as_str())) {
        Some((id, route)) => Err(format!("SPEC gives {id} the route {route:?}")),
        None => Ok(entries),
    }
}

fn list_lines(text: &str) -> Vec<String> {
    let lines = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'));
    lines.map(str::to_string).collect()
}

/// `temper-v2 ids [--routes] [SPEC.md]`: prints the lists, to regenerate `promises/ids.txt` and
/// `promises/routes.txt`.
pub fn ids_cmd(args: &[String]) -> Result<bool> {
    let routes = args.iter().any(|a| a == "--routes");
    let path = args.iter().find(|a| *a != "--routes").map(PathBuf::from);
    let path = path.map_or_else(spec_path, Ok)?;
    for (id, route) in spec_entries(&path)? {
        if routes {
            println!("{id} {route}");
        } else {
            println!("{id}");
        }
    }
    Ok(true)
}

/// `ID route` lines as a map, for SPEC's rows and the rows beyond them.
fn routes_in(root: &Path, tree: &Tree) -> HashMap<String, String> {
    let mut lines = list_lines(&tree.read(root, "promises/routes.txt").unwrap_or_default());
    lines.extend(list_lines(&tree.read(root, "promises/extra.txt").unwrap_or_default()));
    let pairs = lines.iter().filter_map(|l| l.split_once(' '));
    pairs.map(|(id, route)| (id.to_string(), route.to_string())).collect()
}

/// The rows that are promises but no SPEC entry yet: `promises/extra.txt`, `ID route` per line.
fn extra_ids(root: &Path, tree: &Tree) -> Vec<String> {
    let lines = list_lines(&tree.read(root, "promises/extra.txt").unwrap_or_default());
    let ids = lines.iter().map(|l| l.split(' ').next().unwrap_or_default());
    ids.map(str::to_string).collect()
}

/// `promises/held.txt`: rows that can't count yet, `ID why` per line. The check of a held row may
/// pass; it does not yet do what SPEC's entry says, so the number must not say so.
fn held_rows(root: &Path, tree: &Tree) -> HashMap<String, String> {
    let lines = list_lines(&tree.read(root, "promises/held.txt").unwrap_or_default());
    let pairs = lines.iter().map(|l| l.split_once(' ').unwrap_or((l, "")));
    pairs.map(|(id, why)| (id.to_string(), why.to_string())).collect()
}

// ---- ledger-check: the tree's lists agree with each other and with SPEC ----

pub fn check_cmd() -> Result<bool> {
    let root = repo_root()?;
    let tree = Tree::Work;
    let mut broken = Vec::new();
    let entries = spec_entries(&spec_path()?)?;
    let ids = list_lines(&tree.read(&root, "promises/ids.txt").unwrap_or_default());
    if ids.iter().ne(entries.iter().map(|(id, _)| id)) {
        broken.push("promises/ids.txt differs from SPEC's headings: regenerate it with temper-v2 ids".to_string());
    }
    let routes = list_lines(&tree.read(&root, "promises/routes.txt").unwrap_or_default());
    let spec_routes = entries.iter().map(|(id, route)| format!("{id} {route}"));
    if routes.iter().cloned().ne(spec_routes) {
        broken.push("promises/routes.txt differs from SPEC: regenerate it with temper-v2 ids --routes".to_string());
    }
    let extra = extra_ids(&root, &tree);
    for id in extra.iter().filter(|id| ids.contains(id)) {
        broken.push(format!("promises/extra.txt: {id} is already a SPEC ID"));
    }
    let known: BTreeSet<&str> = ids.iter().chain(&extra).map(String::as_str).collect();
    let route_of = routes_in(&root, &tree);
    for id in extra
        .iter()
        .filter(|id| !route_of.get(*id).is_some_and(|r| ROUTES.contains(&r.as_str())))
    {
        broken.push(format!("promises/extra.txt: {id} needs one of the routes {ROUTES:?}"));
    }
    for id in list_lines(&tree.read(&root, "promises/must-have.txt").unwrap_or_default()) {
        if !known.contains(id.as_str()) {
            broken.push(format!("promises/must-have.txt: {id} is not a row"));
        }
    }
    for (id, why) in held_rows(&root, &tree) {
        if !known.contains(id.as_str()) {
            broken.push(format!("promises/held.txt: {id} is not a row"));
        }
        if why.is_empty() {
            broken.push(format!("promises/held.txt: {id} says no reason"));
        }
    }

    let decls = decls(&root, &tree);
    let suite_scenarios = suite_scenarios(&root, &tree);
    for decl in &decls {
        let at = format!("{}: {}", decl.file, decl.check);
        if !ROUTES.contains(&decl.route.as_str()) {
            broken.push(format!("{at}: route {:?} is not one of {ROUTES:?}", decl.route));
        }
        if decl.ids.is_empty() {
            broken.push(format!("{at}: its covers line names no ID"));
        }
        for id in decl.ids.iter().filter(|id| !known.contains(id.as_str())) {
            broken.push(format!("{at}: {id} is not a SPEC ID"));
        }
        if decl.file.starts_with("checks/") {
            // A script speaks for itself and for nothing else.
            if decl.file != format!("checks/{}", decl.check) {
                broken.push(format!("{at}: a script's covers line names the script itself"));
            }
            if decl.route == "dst" {
                broken.push(format!("{at}: a dst check must be a scenario, not a script"));
            }
            if !is_executable(&root.join(&decl.file)) {
                broken.push(format!("{at}: it is not executable"));
            }
        } else {
            if decl.route != "dst" {
                broken.push(format!(
                    "{at}: a scenario's route is dst; any other route is a script in checks/"
                ));
            }
            if !is_plain_name(&decl.check) {
                broken.push(format!("{at}: a scenario's name is one plain word"));
            }
        }
        if let Some(invariant) = &decl.invariant {
            if !decl.file.starts_with(SUITE) {
                broken.push(format!("{at}: only the suite's files name an invariant ({SUITE})"));
            }
            if decl.owner.as_deref().is_none_or(|owner| !is_plain_name(owner)) {
                broken.push(format!(
                    "{at}: an invariant names its owner, `owner = \"<stream>\"`, beside it"
                ));
            }
            if !suite_scenarios.contains(&decl.check) {
                broken.push(format!(
                    "{at}: an invariant's check is one of the suite's own scenarios ({SUITE}mod.rs), and {} is not",
                    decl.check
                ));
            }
            if !is_plain_name(invariant) {
                broken.push(format!("{at}: an invariant's name is one plain word"));
            }
        }
    }
    for file in tree.grep(&root, COVERS_LINE, &MAY_MENTION_COVERS) {
        broken.push(format!(
            "{file}: a covers line counts only in the script or scenario it speaks for"
        ));
    }
    for script in check_scripts(&root)? {
        let name = format!("checks/{}", script.file_name().unwrap_or_default().to_string_lossy());
        if !decls.iter().any(|decl| decl.file == name) {
            broken.push(format!("{name}: every check names an ID and a route"));
        }
    }

    for stray in plant::strays(&root, &tree) {
        broken.push(format!(
            "{stray}: it would never run; a plant is plants/<ID>/<name>.patch, in plain words"
        ));
    }
    for plant in plant::load(&root, &tree) {
        let at = format!("plants/{}/{}", plant.id, plant.name);
        if !known.contains(plant.id.as_str()) {
            broken.push(format!("{at}: {} is not a SPEC ID", plant.id));
        }
        let route = route_of.get(&plant.id);
        let covering = |d: &Decl| {
            d.check == plant.check
                && d.invariant == plant.invariant
                && d.ids.contains(&plant.id)
                && Some(&d.route) == route
        };
        if plant.invariant.is_some() {
            match &plant.by {
                None => broken.push(format!(
                    "{at}: a plant against an invariant names its author, `by: <stream>`"
                )),
                Some(by) if !is_plain_name(by) => {
                    broken.push(format!(
                        "{at}: a plant's author, `by: <stream>`, is one plain word, not {by:?}"
                    ));
                }
                Some(by) => {
                    let owned = decls
                        .iter()
                        .filter(|d| covering(d))
                        .any(|d| d.owner.as_deref() == Some(by.as_str()));
                    if owned {
                        broken.push(format!(
                            "{at}: its author, {by}, owns the invariant it is filed against, and an invariant counts only \
                             on another hand's plant"
                        ));
                    }
                }
            }
        }
        if !decls.iter().any(covering) {
            let shown = route.map_or("?", String::as_str);
            let of = plant
                .invariant
                .as_ref()
                .map_or_else(String::new, |i| format!(" (invariant {i:?})"));
            broken.push(format!(
                "{at}: its check {:?}{of} does not cover {} by its route, {shown}",
                plant.check, plant.id
            ));
        }
    }

    for line in red_lines(&root, &tree) {
        if parse_red(&line).is_none() {
            broken.push(format!("a RED.md line needs scenario=, seed= and commit=: {line}"));
        }
    }

    for dir in ["crates", "tools", "scenarios"] {
        for path in source_files(&root.join(dir), &root) {
            let tokens = scan(&String::from_utf8_lossy(&fs::read(&path).unwrap_or_default())).tokens;
            if declares_unit_test(&tokens) {
                let shown = path.strip_prefix(&root).unwrap_or(&path).display().to_string();
                broken.push(format!("{shown}: a unit test names no ID and does not land"));
            }
        }
    }
    let (members, _) = structure::members(&root)?;
    broken.extend(scenarios_not_compiled(&root, &decls, &members)?);
    for member in &members {
        let test_like = |kind: &&String| matches!(kind.as_str(), "test" | "bench" | "example");
        for kind in member.target_kinds.iter().filter(test_like) {
            broken.push(format!(
                "{}: a {kind} target names no ID and does not land",
                member.name
            ));
        }
    }
    // Whatever a macro builds, the compiler still lists it.
    for test in structure::compiled_unit_tests(&root)? {
        broken.push(format!("a unit test names no ID and does not land: {test}"));
    }
    let red_cases = red_cases()?;
    broken.extend(red_cases.broken.iter().cloned());
    let (sample_cases, broken_sample) = dst::sample_cases()?;
    broken.extend(broken_sample);
    let (suite_cases, broken_suite) = suite_cases();
    broken.extend(broken_suite);
    let (plant_cases, broken_plants) = plant::judged_cases();
    broken.extend(broken_plants);
    let (invariant_cases, broken_invariants) = dst::invariant_cases();
    broken.extend(broken_invariants);
    let (list_cases, broken_lists) = push::list_cases();
    broken.extend(broken_lists);
    let (approval_cases, broken_approvals) = push::approval_cases();
    broken.extend(broken_approvals);
    let (touched_cases, broken_touched) = crate::touched_cases();
    broken.extend(broken_touched);

    for line in &broken {
        println!("ledger-check: {line}");
    }
    if broken.is_empty() {
        println!(
            "ledger-check: ok ({} IDs, {} covers lines, {} cases of the rules of red, {sample_cases} of a sample, \
             {suite_cases} of the suite's invariants, {plant_cases} of the plant runner's, {invariant_cases} of dst's \
             lists, {list_cases} of push's lists, {approval_cases} of push's approvals, {touched_cases} of check's \
             touched-by)",
            ids.len(),
            decls.len(),
            red_cases.ran
        );
    }
    Ok(broken.is_empty())
}

/// Whether a list lost and changed no line, and each run of lines it gained is whole declarations in their place, for
/// push and the rules of red. In `main.rs` a unit's `#[path = "../../../scenarios/<area>[/<unit>]/mod.rs"]` over its
/// `mod <name>;`, and its `.chain(<name>::SCENARIOS)` in the list, or a crate file's `mod <name>;` alone under a name
/// new to it (the lead, about 6:40 pm). In another `mod.rs` a `mod` or `pub mod`, alone or
/// under a `#[path]` in its folder, and its `Entry { name: "<name>", run: <name>::run }` in its `SCENARIOS`. A module
/// line sits at the line's start beside the others and under no attribute, so none is split, re-aimed or put in a
/// body. A judging list (push's `LISTS_THAT_JUDGE`) gains nothing. A new module's file is new code no one reviewed, as
/// a new file always was: an `impl Drop` or a method that wins over a trait's can change what code already there does.
/// A name listed twice is refused by `temper-v2 dst` (`listed_twice`).
pub fn adds_only_declarations(root: &Path, path: &str, from: &str, to: &str) -> bool {
    let main = path == SCENARIO_MAIN;
    let list = path.ends_with("/mod.rs") && !push::LISTS_THAT_JUDGE.contains(&path);
    // A file git reads as binary has no lines in a diff, and `only_adds_lines` refuses it.
    if !(main || list) || !only_adds_lines(root, path, from, to) {
        return false;
    }
    let literal = format!(":(literal){path}");
    let (Ok(diff), Ok(text)) = (
        git(root, &["diff", "-U0", "--no-renames", from, to, "--", &literal]),
        git_raw(root, &["show", &format!("{to}:{path}")]),
    ) else {
        return false;
    };
    let lines: Vec<&str> = text.lines().collect();
    let runs: Option<Vec<(usize, usize)>> = diff
        .lines()
        .filter_map(|line| line.strip_prefix("@@ "))
        .map(added_run)
        .collect();
    let Some(runs) = runs.filter(|runs| !runs.is_empty()) else {
        return false;
    };
    let gained = |&(start, count): &(usize, usize)| lines.get(start..start.checked_add(count)?);
    let Some(gained) = runs.iter().map(gained).collect::<Option<Vec<_>>>() else {
        return false;
    };
    // In `main.rs` a lone `mod` brings in a crate file, code no one reviewed as any new file is, and is never a unit.
    // Its name is new to `main.rs`, or the module would stand in for a crate or item `main.rs` already names.
    let exists = |path: String| git(root, &["cat-file", "-e", &format!("{to}:{path}")]).is_ok();
    let named = git_raw(root, &["show", &format!("{from}:{path}")]).map(|text| scan(&text).tokens);
    let new_name = |name: &str| {
        named
            .as_ref()
            .is_ok_and(|tokens| !tokens.iter().any(|token| token == name))
    };
    let crate_file = |name: &str| {
        new_name(name)
            && ["", "/mod"]
                .iter()
                .any(|end| exists(format!("{SCENARIO_CRATE}src/{name}{end}.rs")))
    };
    let units = gained
        .iter()
        .flat_map(|run| modules_declared(main, run).unwrap_or_default());
    let units = units.filter(|&(_, at_a_path)| at_a_path || !main);
    let declared: Vec<&str> = units.map(|(name, _)| name).collect();
    runs.iter().zip(&gained).all(|(&(start, count), run)| {
        // The lines above and below the run in the file as it now stands.
        let above = start.checked_sub(1).and_then(|i| lines.get(i)).copied();
        let below = lines.get(start.saturating_add(count)).copied();
        let among_modules = above.is_some_and(|line| module_named(line).is_some())
            || below.is_some_and(|line| module_named(line).is_some() || line.starts_with("#[path = \""));
        // What comes before the run, read as the compiler reads it: an attribute ends in `]`, past any comment.
        let before = scan(&lines.get(..start).unwrap_or_default().join("\n"));
        let under_an_attribute = before.unterminated || before.tokens.last().is_some_and(|token| token == "]");
        let whole = modules_declared(main, run).is_some_and(|names| {
            names
                .iter()
                .all(|&(name, at_a_path)| !main || at_a_path || crate_file(name))
        });
        let declares = whole && among_modules && !under_an_attribute;
        let lists = if main {
            let joins = above.is_some_and(chains_a_list) || below.is_some_and(chains_a_list);
            joins
                && run
                    .iter()
                    .all(|line| chained(line).is_some_and(|name| declared.contains(&name)))
        } else {
            in_the_scenarios(&lines, start, below)
                && entries_named(run).is_some_and(|names| names.iter().all(|name| declared.contains(name)))
        };
        declares || lists
    })
}

/// The crate's `main.rs` and every `mod.rs`: what they gain is held by `adds_only_declarations`, and holding another
/// scenario's covers line never frees one (the lead, about 6:33 pm).
fn is_a_list(path: &str) -> bool {
    path == SCENARIO_MAIN || path.ends_with("/mod.rs")
}

/// A hunk's header, `-<a>,0 +<c>[,<d>] @@`: where its added lines start in the later file, from 0, and how many.
fn added_run(header: &str) -> Option<(usize, usize)> {
    let later = header.split(' ').nth(1)?.strip_prefix('+')?;
    let (start, count) = later.split_once(',').unwrap_or((later, "1"));
    let (start, count): (usize, usize) = (start.parse().ok()?, count.parse().ok()?);
    Some((start.checked_sub(1)?, count))
}

/// The module a line at the line's start declares from a file: `mod <name>;` or `pub mod <name>;`.
fn module_named(line: &str) -> Option<&str> {
    let rest = line.strip_prefix("pub mod ").or_else(|| line.strip_prefix("mod "))?;
    let name = rest.strip_suffix(';')?;
    let plain = !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    plain.then_some(name)
}

/// The names a run of lines declares, and whether each is under a `#[path]`, if it is only whole module declarations:
/// in `main.rs` a unit's `#[path]` over its `mod`, or a crate file's `mod <name>;` alone, and in any other list a `mod`
/// alone or under a `#[path]` that stays in the list's folder.
fn modules_declared<'a>(main: bool, run: &[&'a str]) -> Option<Vec<(&'a str, bool)>> {
    let mut names = Vec::new();
    let mut rest = run;
    while let [first, after @ ..] = rest {
        let path = first
            .strip_prefix("#[path = \"")
            .and_then(|line| line.strip_suffix("\"]"));
        let (module, left) = match path {
            Some(path)
                if if main {
                    is_a_unit(path)
                } else {
                    stays_in_its_folder(path)
                } =>
            {
                after.split_first()?
            }
            Some(_) => return None,
            None if main && !first.starts_with("mod ") => return None,
            None => (first, after),
        };
        names.push((module_named(module)?, path.is_some()));
        rest = left;
    }
    (!names.is_empty()).then_some(names)
}

/// `../../../scenarios/<area>[/<unit>]/mod.rs`, as `main.rs` names a unit.
fn is_a_unit(path: &str) -> bool {
    let folder = path
        .strip_prefix("../../../scenarios/")
        .and_then(|rest| rest.strip_suffix("/mod.rs"));
    folder.is_some_and(|folder| folder.split('/').count() <= 2 && folder.split('/').all(is_plain_name))
}

/// A Rust file at or under the list's own folder, by plain names.
fn stays_in_its_folder(path: &str) -> bool {
    path.strip_suffix(".rs")
        .is_some_and(|path| path.split('/').all(is_plain_name))
}

/// A line of `main.rs`'s list of scenarios that joins one unit's: `.chain(<name>::SCENARIOS)`.
fn chained(line: &str) -> Option<&str> {
    line.trim()
        .strip_prefix(".chain(")
        .and_then(|rest| rest.strip_suffix("::SCENARIOS)"))
}

fn chains_a_list(line: &str) -> bool {
    chained(line).is_some()
}

/// The scenarios a run of lines lists, if it is only whole entries of the one shape
/// `Entry { name: "<name>", run: <name>::run }`, as rustfmt writes it.
fn entries_named<'a>(run: &[&'a str]) -> Option<Vec<&'a str>> {
    if run.is_empty() || !run.len().is_multiple_of(4) {
        return None;
    }
    run.chunks(4)
        .map(|entry| {
            let [open, name, runs, close] = entry else { return None };
            let named = name.trim().strip_prefix("name: \"")?.strip_suffix("\",")?;
            let ran = runs.trim().strip_prefix("run: ")?.strip_suffix("::run,")?;
            (open.trim() == "Entry {" && close.trim() == "}," && named == ran).then_some(named)
        })
        .collect()
}

/// Whether lines added at `start` sit among the entries of the list's `SCENARIOS`, and not of another list.
fn in_the_scenarios(lines: &[&str], start: usize, below: Option<&str>) -> bool {
    let opener = lines.get(..start).and_then(|before| {
        before
            .iter()
            .rev()
            .find(|line| line.ends_with("= &[") || line.trim() == "];")
    });
    let opens_the_scenarios = opener.is_some_and(|line| *line == "pub const SCENARIOS: &[Entry] = &[");
    opens_the_scenarios && below.is_some_and(|line| matches!(line.trim(), "Entry {" | "];"))
}

// ---- the rules of red, on a history of their own ----

const OWN_FILE: &str = "scenarios/area/unit/it.rs";
const OWN_RED: &str = "scenarios/area/unit/RED.md";
const OWN_LIST: &str = "scenarios/area/unit/mod.rs";
const OWN_README: &str = "scenarios/area/unit/README.md";
const OWN_MANIFEST: &str = "scenarios/area/unit/Cargo.toml";
const OWN_NEIGHBOUR: &str = "scenarios/area/unit/neighbour.rs";
const SHARED: &str = "scenarios/area/unit/shared.rs";
/// Its name ends as a `mod.rs` does, and it is not one.
const NAMED_LIKE_A_LIST: &str = "scenarios/area/unit/listmod.rs";
/// Its name ends the way the scenarios binary's `main.rs` does, and it is not that file.
const NAMED_LIKE_MAIN: &str = "scenarios/area/unit/domain.rs";
const CRATE_MANIFEST: &str = "crates/temper-scenarios/Cargo.toml";
const CRATE_HELPER: &str = "crates/temper-scenarios/src/helper.rs";
/// A crate file a case adds beside `main.rs`.
const FRESH: &str = "crates/temper-scenarios/src/fresh.rs";
const OTHER_README: &str = "scenarios/area/other/README.md";
const OTHER_LIST: &str = "scenarios/area/other/mod.rs";
const OTHER_MANIFEST: &str = "scenarios/area/other/Cargo.toml";
const OTHER_SCENARIO: &str = "scenarios/area/other/another.rs";
const OTHER_RUST: &str = "scenarios/area/other/helper.rs";
const USED_RUST: &str = "scenarios/area/used/helper.rs";
const USED_LIST: &str = "scenarios/area/used/mod.rs";
/// A list whose lines judge (push's `LISTS_THAT_JUDGE`).
const JUDGING_LIST: &str = "scenarios/suite/mod.rs";
const DEEPER_RUST: &str = "scenarios/area/deeper/helper.rs";
const CODE_FILE: &str = "crates/code/src/lib.rs";
const EDITED: &str = "fn scenario() { edited(); }\n";
const EDITED_AGAIN: &str = "fn scenario() { edited(); again(); }\n";
const RUST: &str = "fn one() {}\nfn two() {}\n";
const WORDS: &str = "some words\nmore words\n";
const DECLARES: &str = "// covers = [\"S-X-01\"]\n// route = \"dst\"\n\nfn one() {}\nfn two() {}\n";
const MAIN: &str = "#[path = \"../../../scenarios/area/unit/mod.rs\"]
mod area_unit;
#[path = \"../../../scenarios/area/other/mod.rs\"]
mod area_other;
#[path = \"../../../scenarios/area/used/mod.rs\"]
mod area_used;
#[path = \"../../../scenarios/area/deeper/mod.rs\"]
mod area_deeper;
fn every_scenario() { area_unit::SCENARIOS; area_other::SCENARIOS; area_used::SCENARIOS; area_deeper::SCENARIOS; }
fn main() {}
";

/// The tree each case starts from.
const FIRST_TREE: [(&str, &str); 19] = [
    (OWN_FILE, "fn scenario() {}\n"),
    (OWN_LIST, RUST),
    (OWN_README, WORDS),
    (OWN_MANIFEST, WORDS),
    (OWN_NEIGHBOUR, DECLARES),
    (SHARED, RUST),
    (NAMED_LIKE_MAIN, RUST),
    (NAMED_LIKE_A_LIST, RUST),
    (SCENARIO_MAIN, MAIN),
    (CRATE_MANIFEST, WORDS),
    (CRATE_HELPER, RUST),
    (OTHER_README, WORDS),
    (OTHER_LIST, RUST),
    (OTHER_MANIFEST, WORDS),
    (OTHER_SCENARIO, DECLARES),
    (OTHER_RUST, RUST),
    (USED_RUST, RUST),
    (DEEPER_RUST, RUST),
    (CODE_FILE, "pub fn code() {}\n"),
];

/// What happens to the last line of a file.
#[derive(Clone, Copy)]
enum Edit {
    Gains,
    Loses,
    Changes,
}

impl Edit {
    fn on(self, text: &str) -> String {
        let kept = text.trim_end().rsplit_once('\n').map_or("", |(kept, _)| kept);
        match self {
            Edit::Gains => format!("{text}fn gained() {{}}\n"),
            Edit::Loses => format!("{kept}\n"),
            Edit::Changes => format!("{kept}\nfn changed() {{}}\n"),
        }
    }

    fn says(self) -> &'static str {
        match self {
            Edit::Gains => "gains a line",
            Edit::Loses => "loses a line",
            Edit::Changes => "changes a line",
        }
    }
}

/// One file edited between red and green, and whether the red must still count.
const BETWEEN_RED_AND_GREEN: [(&str, &str, Edit, bool); 24] = [
    ("main.rs", SCENARIO_MAIN, Edit::Gains, false),
    ("main.rs", SCENARIO_MAIN, Edit::Loses, false),
    ("main.rs", SCENARIO_MAIN, Edit::Changes, false),
    ("the crate's Cargo.toml", CRATE_MANIFEST, Edit::Gains, true),
    ("the crate's Cargo.toml", CRATE_MANIFEST, Edit::Loses, false),
    ("the crate's Cargo.toml", CRATE_MANIFEST, Edit::Changes, false),
    ("a Cargo.toml in its own folder", OWN_MANIFEST, Edit::Gains, true),
    ("a Cargo.toml in its own folder", OWN_MANIFEST, Edit::Changes, false),
    ("a mod.rs in its own folder", OWN_LIST, Edit::Gains, false),
    ("a mod.rs in its own folder", OWN_LIST, Edit::Loses, false),
    ("a README in its own folder", OWN_README, Edit::Changes, true),
    (
        "another scenario's file in its own folder",
        OWN_NEIGHBOUR,
        Edit::Changes,
        true,
    ),
    ("a Rust file in its own folder", SHARED, Edit::Gains, false),
    ("a Rust file in its own folder", SHARED, Edit::Changes, false),
    ("a Rust file of the crate", CRATE_HELPER, Edit::Gains, false),
    ("a Rust file of the crate", CRATE_HELPER, Edit::Changes, false),
    (
        "a Rust file only named like main.rs",
        NAMED_LIKE_MAIN,
        Edit::Gains,
        false,
    ),
    ("the scenario's own file", OWN_FILE, Edit::Gains, false),
    ("a README in another unit's folder", OTHER_README, Edit::Changes, true),
    ("a Rust file in another unit's folder", OTHER_RUST, Edit::Changes, true),
    ("a mod.rs in another unit's folder", OTHER_LIST, Edit::Loses, true),
    (
        "a Cargo.toml in another unit's folder",
        OTHER_MANIFEST,
        Edit::Changes,
        true,
    ),
    (
        "a scenario's file in another unit's folder",
        OTHER_SCENARIO,
        Edit::Changes,
        true,
    ),
    ("a Rust file in a unit it doesn't use", USED_RUST, Edit::Changes, true),
];

/// With these files as they stand at red, a line of another unit's Rust changes before green. Does the red
/// still count? Only if what the files say doesn't reach it.
const ACROSS_FOLDERS: [(&str, &str, &str, &str, bool); 13] = [
    (
        "a use of its module names it",
        SHARED,
        "use crate::area_used::helper::thing;\n",
        USED_RUST,
        false,
    ),
    (
        "a use of one module leaves another unit free",
        SHARED,
        "use crate::area_used::helper::thing;\n",
        OTHER_RUST,
        true,
    ),
    (
        "a use by a braced path names it",
        SHARED,
        "use crate::{area_used::helper};\n",
        USED_RUST,
        false,
    ),
    (
        "a use from the root by super names it",
        OWN_LIST,
        "use super::area_used::helper;\n",
        USED_RUST,
        false,
    ),
    (
        "a use of a scenario's file names it",
        SHARED,
        "use crate::area_other::another::helper;\n",
        OTHER_SCENARIO,
        false,
    ),
    (
        "a #[path] that climbs out may name it",
        SHARED,
        "#[path = \"../used/helper.rs\"]\nmod helper;\n",
        USED_RUST,
        false,
    ),
    (
        "an include! that climbs out may name it",
        SHARED,
        "include!(\"../used/helper.rs\");\n",
        USED_RUST,
        false,
    ),
    (
        "an include! that isn't plainly written may name it",
        SHARED,
        "include!(concat!(\"../used\", \"/helper.rs\"));\n",
        USED_RUST,
        false,
    ),
    (
        "a macro that crosses needs no name",
        OTHER_RUST,
        "#[macro_export]\nmacro_rules! helper { () => {} }\n",
        OTHER_SCENARIO,
        false,
    ),
    (
        "the crate's code uses it for everyone",
        CRATE_HELPER,
        "pub use crate::area_used::helper;\n",
        USED_RUST,
        false,
    ),
    (
        "a #[path] that stays in its folder reaches nothing else",
        SHARED,
        "#[path = \"more.rs\"]\nmod helper;\n",
        USED_RUST,
        true,
    ),
    (
        "a comment names it and uses nothing",
        SHARED,
        "// crate::area_used::helper\nfn one() {}\n",
        USED_RUST,
        true,
    ),
    (
        "a string names it and uses nothing",
        SHARED,
        "const NOTE: &str = \"area_used\";\n",
        USED_RUST,
        true,
    ),
];

/// A throwaway repository, and what the simulator is said to have done in it, held in memory. Nothing
/// here reads or writes the results of any gate.
struct RedCases {
    history: History,
    made: usize,
    ran: usize,
    broken: Vec<String>,
    /// What the last case found.
    covering: Option<Covering>,
}

impl Drop for RedCases {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.history.root).ok();
    }
}

impl RedCases {
    fn new() -> Result<RedCases> {
        let root = env::temp_dir().join(format!("temper-v2-red-cases-{}", std::process::id()));
        fs::remove_dir_all(&root).ok();
        fs::create_dir_all(&root).map_err(|e| e.to_string())?;
        git(&root, &["init", "--quiet"])?;
        Ok(RedCases {
            history: History {
                root,
                commits: Vec::new(),
                gates: HashMap::new(),
                dst: HashMap::new(),
                plants: Vec::new(),
                seeds_needed: 1,
                twice_first: None,
            },
            made: 0,
            ran: 0,
            broken: Vec::new(),
            covering: None,
        })
    }

    /// Each commit's message is its own, so that no two cases can make one commit between them.
    fn commit(&mut self, files: &[(&str, &str)]) -> Result<String> {
        let root = &self.history.root;
        for (path, text) in files {
            let path = root.join(path);
            fs::create_dir_all(path.parent().unwrap_or(root)).map_err(|e| e.to_string())?;
            fs::write(path, text).map_err(|e| e.to_string())?;
        }
        self.made = self.made.saturating_add(1);
        let message = format!("commit {}", self.made);
        git(root, &["add", "--all"])?;
        let who = ["-c", "user.name=red cases", "-c", "user.email=red@cases.invalid"];
        let how = ["-c", "core.hooksPath=/dev/null", "commit", "--quiet", "--allow-empty"];
        let args = [&who[..], &how[..], &["--no-verify", "--no-gpg-sign", "-m", &message]].concat();
        git(root, &args)?;
        git(root, &["rev-parse", "HEAD"])
    }

    fn edits(&mut self, path: &str, edit: Edit) -> Result<String> {
        let text = fs::read_to_string(self.history.root.join(path)).map_err(|e| e.to_string())?;
        self.commit(&[(path, &edit.on(&text))])
    }

    fn back_to(&self, commit: &str) -> Result<()> {
        git(&self.history.root, &["reset", "--quiet", "--hard", commit]).map(|_| ())
    }

    /// The simulator ran seed 1 at this commit.
    fn ran_at(&mut self, commit: &str, failed: bool) {
        let assertion = if failed { "1" } else { "" };
        let line = format!("scenario=it first=1 seeds=1 also= twice=true assertion={assertion} crash= mismatch=");
        let lines = self.history.dst.entry(commit.to_string()).or_default();
        lines.extend(DstLine::parse(&line));
    }

    /// A line in `RED.md` naming this commit, in a commit of its own.
    fn says_red(&mut self, commit: &str) -> Result<()> {
        let path = self.history.root.join(OWN_RED);
        let before = fs::read_to_string(path).unwrap_or_default();
        let text = format!("{before}scenario=it seed=1 commit={commit} assertion=it failed\n");
        self.commit(&[(OWN_RED, &text)]).map(|_| ())
    }

    /// A red the simulator saw, with these files as they now stand.
    fn red(&mut self, files: &[(&str, &str)]) -> Result<String> {
        let failed = self.commit(files)?;
        self.ran_at(&failed, true);
        self.says_red(&failed)?;
        Ok(failed)
    }

    /// The code changes by more than a comment, and the scenario passes.
    fn builds(&mut self) -> Result<String> {
        let text = format!("pub fn code() {{ built_at({}); }}\n", self.made);
        let green = self.commit(&[(CODE_FILE, &text)])?;
        self.ran_at(&green, false);
        Ok(green)
    }

    /// The scenario passes with these files as they now stand, and no code changed.
    fn passes(&mut self, files: &[(&str, &str)]) -> Result<String> {
        let green = self.commit(files)?;
        self.ran_at(&green, false);
        Ok(green)
    }

    /// With a green gate here, does the scenario count?
    fn expect(&mut self, what: &str, counts: bool) -> Result<()> {
        let root = &self.history.root;
        let tip = git(root, &["rev-parse", "HEAD"])?;
        let commits = git(root, &["rev-list", &tip])?;
        self.history.commits = commits.lines().map(str::to_string).collect();
        let record = Record {
            commit: tip.clone(),
            time: 0,
            ok: true,
            gate: true,
            checks: Vec::new(),
        };
        self.history.gates = HashMap::from([(tip, record)]);
        let decl = Decl {
            file: OWN_FILE.to_string(),
            check: "it".to_string(),
            route: "dst".to_string(),
            ids: Vec::new(),
            invariant: None,
            owner: None,
        };
        self.ran = self.ran.saturating_add(1);
        let covering = self.history.scenario(&decl);
        if covering.counts != counts {
            let verdict = if counts {
                "must count, and did not"
            } else {
                "must not count, and did"
            };
            self.broken
                .push(format!("the rules of red: when {what}, the scenario {verdict}"));
        }
        self.covering = Some(covering);
        Ok(())
    }
}

/// `checks/60-dst` asks for this sample, on 200 seeds, and this ran at green. Does the scenario count, and
/// how many seeds must its row say were repeated, if that isn't all of them?
type SampleAtGreen = (&'static str, Option<u64>, &'static str, bool, Option<u64>);
const SAMPLE_AT_GREEN: [SampleAtGreen; 7] = [
    (
        "the script asks for a sample and each seed ran once, that many of them twice",
        Some(20),
        "seeds=200 also= twice=false repeated=20",
        true,
        Some(20),
    ),
    (
        "the script asks for a sample and more than that ran twice, for RED.md's seeds",
        Some(20),
        "seeds=200 also= twice=false repeated=23",
        true,
        Some(23),
    ),
    (
        "the script asks for a sample and every seed ran twice",
        Some(20),
        "seeds=200 also= twice=true repeated=200",
        true,
        None,
    ),
    (
        "the script asks for a sample and fewer than that ran twice",
        Some(20),
        "seeds=200 also= twice=false repeated=19",
        false,
        None,
    ),
    (
        "the script asks for a sample and each seed ran once, none twice",
        Some(20),
        "seeds=200 also= twice=false",
        false,
        None,
    ),
    (
        "the script asks for a sample, which ran on fewer seeds than the count",
        Some(20),
        "seeds=199 also= twice=false repeated=20",
        false,
        Some(20),
    ),
    (
        "the script is back to every seed twice, and only a sample ran",
        None,
        "seeds=200 also= twice=false repeated=20",
        false,
        None,
    ),
];

/// What the rule of red allows, each beside what it still refuses, run through the same code as
/// `status`. A case that can't be set up is an error, so it can't pass for a finding.
fn red_cases() -> Result<RedCases> {
    let mut cases = RedCases::new()?;
    cases.red(&FIRST_TREE)?;
    let said_red = git(&cases.history.root, &["rev-parse", "HEAD"])?;
    cases.builds()?;
    cases.expect("nothing changes between red and green", true)?;
    for (file, path, edit, counts) in BETWEEN_RED_AND_GREEN {
        cases.back_to(&said_red)?;
        cases.edits(path, edit)?;
        cases.builds()?;
        cases.expect(&format!("{file} {}", edit.says()), counts)?;
    }

    for (what, file, text, changed, counts) in ACROSS_FOLDERS {
        cases.back_to(&said_red)?;
        cases.red(&[(file, text)])?;
        cases.edits(changed, Edit::Changes)?;
        cases.builds()?;
        cases.expect(&format!("across folders, {what}"), counts)?;
    }

    // `main.rs` may gain another unit, whole and in its place, and only that.
    let listed = format!(
        "{MAIN}fn listed() -> usize {{\n    area_unit::SCENARIOS\n        \
                          .chain(area_other::SCENARIOS)\n}} // l\n"
    );
    let l = listed.as_str();
    let put = |text: &str, at: &str, added: &str| text.replacen(at, &format!("{added}{at}"), 1);
    let unit = "#[path = \"../../../scenarios/area/new-unit/mod.rs\"]\nmod area_new_unit;\n";
    let suite = "#[path = \"../../../scenarios/suite/mod.rs\"]\nmod suite;\n";
    let climbs = "#[path = \"../../../scenarios/area/../../../crates/code/mod.rs\"]\nmod area_new_unit;\n";
    let lone = "#[path = \"../../../scenarios/area/new-unit/mod.rs\"]\n";
    let indented = "    #[path = \"../../../scenarios/area/new-unit/mod.rs\"]\n    mod area_new_unit;\n";
    let (end, body, every, other) = (
        "} // l",
        "    area_unit::SCENARIOS",
        "fn every_scenario",
        "mod area_other;",
    );
    let other_chain = "        .chain(area_deeper::SCENARIOS)\n";
    let lists_it = put(&put(l, every, unit), end, "        .chain(area_new_unit::SCENARIOS)\n");
    let no_unit = format!("{}pub use area_used::helper;\n", put(MAIN, every, unit));
    let binary = format!("{MAIN}// \0\n");
    let noted = put(MAIN, other, "// a note\n");
    let spaced = put(MAIN, other, "\n");
    let (blocked, held) = (
        put(MAIN, other, "/* a note */\n"),
        put(MAIN, other, "#[cfg(all(\n    test\n))]\n"),
    );
    let (blocked_split, held_split) = (put(&blocked, other, unit), put(&held, other, unit));
    let spaced_split = put(&spaced, other, unit);
    let names_fresh = format!("{MAIN}fn uses() {{ fresh::thing(); }}\n");
    let shadows = put(&names_fresh, every, "mod fresh;\n");
    let chains_fresh = put(
        &put(l, every, "mod fresh;\n"),
        end,
        "        .chain(fresh::SCENARIOS)\n",
    );
    let noted_split = put(&noted, other, unit);
    let covers = format!("{MAIN}{DECLARES}");
    let covers_gains = format!("{covers}fn gained() {{}}\n");
    let binary_gains = format!("{binary}fn gained() {{}}\n");
    let alone = |module: &str| put(MAIN, every, module);
    let at_a_path = "#[path = \"fresh.rs\"]\nmod fresh;\n";
    let main_cases: [(&str, &str, String, bool); 23] = [
        ("gains a crate file's mod alone", MAIN, alone("mod fresh;\n"), true),
        (
            "gains a crate file's mod under a #[path]",
            MAIN,
            alone(at_a_path),
            false,
        ),
        ("gains a crate file's pub mod", MAIN, alone("pub mod fresh;\n"), false),
        ("gains an inline mod", MAIN, alone("mod fresh {\n}\n"), false),
        ("gains a mod with no crate file", MAIN, alone("mod missing;\n"), false),
        (
            "gains a crate file's mod under a name it uses",
            &names_fresh,
            shadows,
            false,
        ),
        ("lists a crate file's mod as a unit", l, chains_fresh, false),
        ("splits a unit across a blank line", &spaced, spaced_split, false),
        ("splits a unit across a block comment", &blocked, blocked_split, false),
        ("splits a unit under an attribute of lines", &held, held_split, false),
        ("gains a unit's #[path] and mod", MAIN, put(MAIN, every, unit), true),
        ("gains a unit and lists it", l, lists_it, true),
        ("gains a unit one folder down", MAIN, put(MAIN, every, suite), true),
        ("gains a #[path] that climbs", MAIN, put(MAIN, every, climbs), false),
        ("gains a unit and a line no unit's", MAIN, no_unit, false),
        ("gains a lone #[path] over a mod", MAIN, put(MAIN, other, lone), false),
        ("splits a unit with another", MAIN, put(MAIN, other, unit), false),
        ("splits a unit across a comment", &noted, noted_split, false),
        ("holds another's covers and gains a line", &covers, covers_gains, false),
        ("gains a unit in a body, indented", l, put(l, body, indented), false),
        ("gains a unit in a body, unindented", l, put(l, body, unit), false),
        ("lists a unit it does not gain", l, put(l, end, other_chain), false),
        ("gains a line, read as binary", &binary, binary_gains, false),
    ];
    for (what, at_red, at_green, counts) in main_cases {
        cases.back_to(&said_red)?;
        cases.red(&[(SCENARIO_MAIN, at_red)])?;
        cases.commit(&[(SCENARIO_MAIN, &at_green), (FRESH, RUST)])?;
        cases.builds()?;
        cases.expect(&format!("main.rs {what}"), counts)?;
    }

    // A list it uses may gain a module, but not one whose lines judge, and a file only named like a list is none.
    let names_the_suite = format!("{MAIN}#[path = \"../../../scenarios/suite/mod.rs\"]\nmod suite;\n");
    let uses_both = "use crate::area_used::helper::thing;\nuse crate::suite::invariant;\n";
    let helper = "mod helper;\n";
    let at_red = [
        (SCENARIO_MAIN, names_the_suite.as_str()),
        (SHARED, uses_both),
        (USED_LIST, helper),
    ];
    let at_red = [
        at_red.as_slice(),
        &[(JUDGING_LIST, helper), (NAMED_LIKE_A_LIST, helper)],
    ]
    .concat();
    for (list, counts) in [(USED_LIST, true), (JUDGING_LIST, false), (NAMED_LIKE_A_LIST, false)] {
        cases.back_to(&said_red)?;
        cases.red(&at_red)?;
        cases.commit(&[(list, "mod helper;\nmod added;\n")])?;
        cases.builds()?;
        cases.expect(&format!("{list}, which it uses, gains a module"), counts)?;
    }

    // A unit's mod.rs may gain whole modules and their scenarios' entries in their place, and only that.
    let list = "//! A unit.\nmod it;\nmod neighbour;\n\nfn helper() {\n    one();\n}\n\npub const OTHERS: &[Entry] = &[\n];\n\n\
                pub const SCENARIOS: &[Entry] = &[\n    Entry {\n        name: \"it\",\n        run: it::run,\n    },\n];\n// e\n";
    let entry =
        |module: &str| format!("    Entry {{\n        name: \"added\",\n        run: {module}::run,\n    }},\n");
    let (ent, misnamed) = (entry("added"), entry("neighbour"));
    let (mods, tail, others) = ("\nfn helper", "];\n// e", "];\n\npub const SCENARIOS");
    let (held, one, fn_end) = ("mod neighbour;", "    one();", "}\n\npub const OTHERS");
    let (module, two, impostor) = ("mod added;\n", "    two();\n", "#[path = \"impostor.rs\"]\n");
    let below = "#[path = \"sub/added.rs\"]\nmod added;\n";
    let above = "#[path = \"../other/helper.rs\"]\nmod added;\n";
    let modded = put(list, mods, module);
    let unit_cases: [(&str, String, bool); 10] = [
        ("gains a module and its entry", put(&modded, tail, &ent), true),
        ("gains a module", modded.clone(), true),
        ("gains a #[path] module in its folder", put(list, mods, below), true),
        ("gains a #[path] module that climbs out", put(list, mods, above), false),
        ("re-aims a module it holds", put(list, held, impostor), false),
        ("gains an entry for no new module", put(list, tail, &ent), false),
        ("gains an entry in another list", put(&modded, others, &ent), false),
        ("gains a line inside a function", put(list, fn_end, two), false),
        ("gains a module inside a function", put(list, one, module), false),
        ("gains an entry of another shape", put(&modded, tail, &misnamed), false),
    ];
    for (what, at_green, counts) in unit_cases {
        cases.back_to(&said_red)?;
        cases.red(&[(OWN_LIST, list)])?;
        cases.commit(&[(OWN_LIST, &at_green)])?;
        cases.builds()?;
        cases.expect(&format!("a unit's mod.rs {what}"), counts)?;
    }

    // A list, or a file of the crate, that holds another scenario's covers line is not freed by it.
    for (file, what) in [(OWN_LIST, "a mod.rs"), (CRATE_HELPER, "a Rust file of the crate")] {
        cases.back_to(&said_red)?;
        cases.red(&[(file, DECLARES)])?;
        cases.edits(file, Edit::Loses)?;
        cases.builds()?;
        cases.expect(
            &format!("{what} that holds another scenario's covers line loses a line"),
            false,
        )?;
    }

    // The chain is followed: this unit uses one that uses another.
    cases.back_to(&said_red)?;
    let first = "use crate::area_used::helper::thing;\n";
    let second = "use crate::area_deeper::helper::thing;\n";
    cases.red(&[(SHARED, first), (USED_RUST, second)])?;
    cases.edits(DEEPER_RUST, Edit::Changes)?;
    cases.builds()?;
    cases.expect(
        "what it uses across folders uses a third unit's Rust, which changes",
        false,
    )?;

    // A line of `main.rs` that shares a unit reaches it from every scenario.
    cases.back_to(&said_red)?;
    cases.red(&[(SCENARIO_MAIN, &format!("{MAIN}pub use area_used::helper;\n"))])?;
    cases.edits(USED_RUST, Edit::Changes)?;
    cases.builds()?;
    cases.expect("main.rs shares a unit whose Rust changes", false)?;

    // Only the later end uses it: a new file, which may arrive, names it.
    cases.back_to(&said_red)?;
    cases.commit(&[("scenarios/area/unit/new.rs", first)])?;
    cases.edits(USED_RUST, Edit::Changes)?;
    cases.builds()?;
    cases.expect("a new file starts to use Rust across folders, which changes", false)?;

    // The compiler reads through a link, and git sees no change in it.
    cases.back_to(&said_red)?;
    let link = cases.history.root.join("scenarios/area/unit/linked.rs");
    std::os::unix::fs::symlink("../used/helper.rs", link).map_err(|e| e.to_string())?;
    cases.red(&[])?;
    cases.edits(USED_RUST, Edit::Changes)?;
    cases.builds()?;
    cases.expect("a symlink in its own folder points at Rust that changes", false)?;

    // Edited to pass: the only red is of the file before the edit.
    cases.back_to(&said_red)?;
    cases.commit(&[(OWN_FILE, EDITED)])?;
    cases.builds()?;
    cases.expect("the scenario is edited between its red and its first pass", false)?;

    // From here it has passed once, on the file as it first stood.
    cases.back_to(&said_red)?;
    let first_pass = cases.builds()?;

    cases.passes(&[(OWN_FILE, EDITED)])?;
    cases.expect("an edit after its first pass passes with no new red", false)?;
    cases.builds()?;
    cases.expect("an edit after its first pass passes on new code with no new red", false)?;

    cases.back_to(&first_pass)?;
    cases.red(&[(OWN_FILE, EDITED)])?;
    cases.builds()?;
    cases.expect("an edit after its first pass has a new red and new code", true)?;
    cases.passes(&[(OWN_FILE, EDITED_AGAIN)])?;
    cases.expect("it is edited again after that green", false)?;

    cases.back_to(&first_pass)?;
    cases.passes(&[(OWN_FILE, EDITED)])?;
    cases.red(&[])?;
    cases.builds()?;
    cases.expect("an edit passes first and fails only later", false)?;

    cases.back_to(&first_pass)?;
    let never_seen = cases.commit(&[(OWN_FILE, EDITED)])?;
    cases.says_red(&never_seen)?;
    cases.builds()?;
    cases.expect("the simulator never saw an edit's new red fail", false)?;

    cases.back_to(&first_pass)?;
    cases.red(&[(OWN_FILE, EDITED)])?;
    let code = fs::read_to_string(cases.history.root.join(CODE_FILE)).map_err(|e| e.to_string())?;
    cases.passes(&[(CODE_FILE, &format!("// a comment\n{code}"))])?;
    cases.expect("only a comment changes after an edit's new red", false)?;

    cases.back_to(&first_pass)?;
    let aside = cases.commit(&[(OWN_FILE, EDITED)])?;
    cases.ran_at(&aside, true);
    cases.back_to(&first_pass)?;
    cases.commit(&[(OWN_FILE, EDITED)])?;
    cases.says_red(&aside)?;
    cases.builds()?;
    cases.expect("an edit's new red is no ancestor of its green", false)?;

    // Only a run the script at this commit asks for answers, and its row says which it was.
    cases.history.seeds_needed = 200;
    for (what, asked, ran, counts, twice_only_on) in SAMPLE_AT_GREEN {
        cases.back_to(&said_red)?;
        let green = cases.commit(&[(CODE_FILE, &format!("pub fn code() {{ sampled({}); }}\n", cases.made))])?;
        let line = format!("scenario=it first=1 {ran} assertion= crash= mismatch=");
        cases
            .history
            .dst
            .insert(green, DstLine::parse(&line).into_iter().collect());
        cases.history.twice_first = asked;
        cases.expect(what, counts)?;
        let said = cases.covering.as_ref().and_then(|covering| covering.twice_only_on);
        if said != twice_only_on {
            cases
                .broken
                .push(format!("a sample: when {what}, its row says {said:?} seeds ran twice"));
        }
    }

    Ok(cases)
}

/// A scenario counts only as what the binary really runs, so a covers line must sit in a file the
/// compiler read for it, and the binary's code must call the simulator: linking it is not running it.
/// Whether each scenario's run goes through the simulator, no check here can say: that is the audit's.
fn scenarios_not_compiled(root: &Path, decls: &[Decl], members: &[structure::Member]) -> Result<Vec<String>> {
    let scenarios: Vec<&Decl> = decls.iter().filter(|d| d.file.starts_with("scenarios/")).collect();
    let Some(binary) = members.iter().find(|m| m.name == SCENARIO_BINARY) else {
        return Ok(Vec::new());
    };
    let reads = structure::compiler_reads(cargo(), root)?;
    let empty = structure::Reads::default();
    let read = reads.get(&binary.dir).unwrap_or(&empty);
    let real = |file: &str| root.join(file).canonicalize().unwrap_or_else(|_| root.join(file));
    let mut broken = Vec::new();
    for decl in scenarios.iter().filter(|decl| !read.files.contains(&real(&decl.file))) {
        broken.push(format!(
            "{}: it declares the scenario {}, but no compiler reads it for {SCENARIO_BINARY}",
            decl.file, decl.check
        ));
    }
    let names_the_simulator = |path: &PathBuf| {
        let text = fs::read(path).unwrap_or_default();
        scan(&String::from_utf8_lossy(&text))
            .tokens
            .iter()
            .any(|t| t == "temper_sim")
    };
    if !read.files.iter().any(names_the_simulator) {
        broken.push(format!(
            "{SCENARIO_BINARY} names temper-sim only in its manifest: its code never calls the simulator"
        ));
    }
    Ok(broken)
}

/// Any attribute that names `test`, by any path, and under any `cfg`.
fn declares_unit_test(tokens: &[String]) -> bool {
    attributes(tokens)
        .iter()
        .any(|attribute| attribute.iter().any(|t| t == "test"))
}

// ---- status ----

pub struct Ledger {
    rows: Vec<Row>,
    must_have: (usize, usize),
    apps: (usize, usize, usize),
    all: (usize, usize),
    /// There is a green gate for these rows to stand on.
    green: bool,
}

impl Ledger {
    fn no_rows(green: bool) -> Ledger {
        Ledger {
            rows: Vec::new(),
            must_have: (0, 0),
            apps: (0, 0, 0),
            all: (0, 0),
            green,
        }
    }
}

struct Row {
    id: String,
    route: String,
    must_have: bool,
    /// Why this row can't count yet, from `promises/held.txt`.
    held: Option<String>,
    checks: Vec<Covering>,
    plants: Vec<PlantState>,
    met: bool,
}

/// One check that covers a row, and whether it counts.
struct Covering {
    name: String,
    /// The suite invariant it is, if it is one: it counts for an ID only on a plant of that ID it caught.
    invariant: Option<String>,
    /// That invariant's owner, as its covers line names it.
    owner: Option<String>,
    route: String,
    ran: bool,
    /// It ran at the tip, and failed: a scenario still red, as it may be until its machine exists.
    failing: bool,
    counts: bool,
    last_pass: Option<String>,
    seeds: Option<u64>,
    /// When the run that answers repeated only some of its seeds, how many: the rest ran once.
    twice_only_on: Option<u64>,
    /// The commit the scenario was seen failing at, when that came before `green`.
    red: Option<String>,
    green: Option<String>,
}

struct PlantState {
    name: String,
    check: String,
    invariant: Option<String>,
    by: Option<String>,
    verdict: String,
    commit: Option<String>,
}

/// Everything recorded at a commit on main and its history, newest first.
struct History {
    root: PathBuf,
    commits: Vec<String>,
    /// Gates only: a `check` run proves nothing about how main got here.
    gates: HashMap<String, Record>,
    dst: HashMap<String, Vec<DstLine>>,
    /// The plant verdicts at the tip. An older verdict says nothing about this tree.
    plants: Vec<PlantLine>,
    seeds_needed: u64,
    /// The sample `checks/60-dst` asks for at this commit, if it asks for one.
    twice_first: Option<u64>,
}

fn read_lines<T>(path: &Path, parse: impl Fn(&str) -> Option<T>) -> Vec<T> {
    let text = fs::read_to_string(path).unwrap_or_default();
    text.lines().filter_map(parse).collect()
}

/// `scenarios/<area>/<unit>`, for a file in that folder. A file nearer the top stands for the folder it
/// is in, so a scenario there shares all that lies under it.
fn unit_folder(path: &str) -> String {
    let dir = path.rsplit_once('/').map_or("", |(dir, _)| dir);
    dir.split('/').take(3).collect::<Vec<_>>().join("/")
}

fn in_folder(path: &str, folder: &str) -> bool {
    path.strip_prefix(folder).is_some_and(|rest| rest.starts_with('/'))
}

/// What `main.rs` calls each unit, and the unit's folder: `#[path = ".../scenarios/<area>/<unit>/mod.rs"]`
/// over `mod <name>;`.
fn units_in(tokens: &[String]) -> Vec<(String, String)> {
    let mut units = Vec::new();
    for (i, words) in tokens.windows(3).enumerate() {
        if let ["path", "=", written] = [words[0].as_str(), words[1].as_str(), words[2].as_str()]
            && let Some((_, under)) = written.split_once("/scenarios/")
        {
            let name = tokens[i..].iter().skip_while(|t| *t != "mod").nth(1);
            units.extend(name.map(|name| (name.clone(), unit_folder(&format!("scenarios/{under}")))));
        }
    }
    units
}

/// `main.rs` names every unit to declare it and to list its scenarios. A unit it names any other way, all
/// of the crate can reach through it.
fn main_shares(tokens: &[String], unit: &str) -> bool {
    let word = |i: usize| tokens.get(i).map_or("", String::as_str);
    (0..tokens.len()).any(|i| {
        let declares = i.checked_sub(1).is_some_and(|before| word(before) == "mod");
        let lists = word(i.saturating_add(1)) == "::"
            && matches!(word(i.saturating_add(2)), "SCENARIOS" | "KNOWN_FAILING" | "INVARIANTS");
        word(i) == unit && !declares && !lists
    })
}

/// Does this literal stay in the folder of the file that wrote it? One that isn't plainly written can't
/// be said to.
fn climbs(written: Option<&String>) -> bool {
    written.is_none_or(|text| {
        let path = text.trim_start_matches(['r', '#', '"']);
        !text.contains('"') || text.contains("..") || path.starts_with('/')
    })
}

fn include_climbs(tokens: &[String]) -> bool {
    let includes = |t: &String| matches!(t.as_str(), "include" | "include_str" | "include_bytes");
    let bang = |i: usize| tokens.get(i.saturating_add(1)).is_some_and(|t| t == "!");
    let written = |i: usize| tokens.get(i.saturating_add(3));
    (0..tokens.len()).any(|i| includes(&tokens[i]) && bang(i) && climbs(written(i)))
}

fn path_climbs(tokens: &[String]) -> bool {
    let climbing = |words: &[String]| words[0] == "path" && words[1] == "=" && climbs(words.get(2));
    attributes(tokens).iter().any(|attr| attr.windows(3).any(climbing))
}

impl History {
    fn at(root: &Path, state: &Path, main: &str) -> Result<History> {
        let at_main = Tree::At(main.to_string());
        let mut dst = HashMap::new();
        for entry in fs::read_dir(state.join("dst"))
            .into_iter()
            .flatten()
            .filter_map(|e| e.ok())
        {
            let commit = entry.file_name().to_string_lossy().to_string();
            dst.insert(commit, read_lines(&entry.path(), DstLine::parse));
        }
        let commits: Vec<String> = if main.is_empty() {
            Vec::new()
        } else {
            git(root, &["rev-list", main])?.lines().map(str::to_string).collect()
        };
        let mut gates = HashMap::new();
        for record in all_records(state).into_iter().filter(|r| r.gate) {
            gates.insert(record.commit.clone(), record);
        }
        Ok(History {
            root: root.to_path_buf(),
            commits,
            gates,
            dst,
            plants: read_lines(&state.join("plants").join(main), PlantLine::parse),
            // The count checks/60-dst runs, decision 115, and checks/dst-seeds where it names none.
            seeds_needed: at_main
                .read(root, "checks/60-dst")
                .as_deref()
                .and_then(dst::seeds_in)
                .or_else(|| {
                    at_main
                        .read(root, "checks/dst-seeds")
                        .and_then(|text| text.trim().parse().ok())
                })
                .filter(|seeds| *seeds > 0)
                .unwrap_or(u64::MAX),
            twice_first: at_main.read(root, "checks/60-dst").as_deref().and_then(twice_first_in),
        })
    }

    /// The gate of this commit, and only of this commit.
    fn tip_gate(&self) -> Option<&Record> {
        self.gates.get(self.commits.first()?)
    }

    /// A script counts only if the gate of this commit shows it passed.
    fn script(&self, decl: &Decl) -> Covering {
        let passed = |record: &Record| record.checks.iter().any(|c| c.0 == decl.check && c.1);
        let ran = self.tip_gate().is_some_and(passed);
        let last_pass = self.commits.iter().find(|c| self.gates.get(*c).is_some_and(passed));
        Covering {
            name: decl.check.clone(),
            invariant: None,
            owner: None,
            route: decl.route.clone(),
            ran,
            failing: false,
            counts: ran,
            last_pass: last_pass.cloned(),
            seeds: None,
            twice_only_on: None,
            red: None,
            green: None,
        }
    }

    /// What ran at this commit.
    fn passed_at(&self, name: &str, commit: &str) -> bool {
        let lines = self.dst.get(commit).into_iter().flatten();
        let mut lines = lines.filter(|l| l.scenario == name).peekable();
        lines.peek().is_some() && lines.all(DstLine::clean)
    }

    /// A scenario counts if the results at this commit show it passing on the set number of seeds,
    /// each run twice or as many of them as `checks/60-dst` at this commit asks, after a red that meets
    /// `red_before` at a commit before its green one. Its green
    /// is the oldest pass of its file as it stands at the tip: a pass of an older file says nothing
    /// about this one, so a scenario edited after its first pass needs a new red, and may have one.
    fn scenario(&self, decl: &Decl) -> Covering {
        let name = decl.check.as_str();
        // A commit with no green gate has no results that count, whatever was run at it.
        let tip = self.commits.first().filter(|_| self.tip_gate().is_some());
        let lines = tip.and_then(|tip| self.dst.get(tip)).into_iter().flatten();
        let at_tip: Vec<&DstLine> = lines.filter(|l| l.scenario == name).collect();
        let ran = !at_tip.is_empty() && at_tip.iter().all(|l| l.clean());
        // The run on the most seeds answers, and at one count a run that repeated them all says more.
        let repeated = at_tip.iter().filter(|l| l.repeated_enough(self.twice_first));
        let answers = repeated.max_by_key(|l| (l.seeds, l.twice));
        let seeds = answers.map(|l| l.seeds);
        let as_it_stands = |c: &String| {
            self.commits
                .first()
                .is_some_and(|tip| self.same_file(&decl.file, c, tip))
        };
        let mut passes = self.commits.iter().rev().filter(|c| self.passed_at(name, c));
        let green = passes.find(|c| as_it_stands(c));
        let red = green.and_then(|green| self.red_before(name, &decl.file, green, &at_tip));
        // A suite invariant has no red to show: it counts on its seeds here, and for each ID only on a plant of that ID
        // it caught (`counts_for`).
        let shown = decl.invariant.is_some() || red.is_some();
        Covering {
            name: name.to_string(),
            invariant: decl.invariant.clone(),
            owner: decl.owner.clone(),
            route: decl.route.clone(),
            ran,
            failing: !at_tip.is_empty() && !ran,
            counts: ran && shown && seeds.is_some_and(|n| n >= self.seeds_needed),
            last_pass: self.commits.iter().find(|c| self.passed_at(name, c)).cloned(),
            seeds,
            twice_only_on: answers.filter(|l| !l.twice).map(|l| l.repeated),
            red,
            green: green.cloned(),
        }
    }

    /// The red that makes this green count. Its `RED.md` line must already be in history before
    /// green, the simulator must have seen that seed fail, and that seed must now pass at the tip.
    /// Between red and green the scenario and all it shares must be the same and the code behind it
    /// must have changed, and its own file must still be the same at the tip: a scenario that passes
    /// without its unit's code, that passes because it was edited, or that was widened after its
    /// green, proves nothing.
    fn red_before(&self, name: &str, file: &str, green: &str, at_tip: &[&DstLine]) -> Option<String> {
        let tip = self.commits.first()?;
        let parent = git_opt(&self.root, &["rev-parse", "--verify", "--quiet", &format!("{green}^")])?;
        let lines = red_lines(&self.root, &Tree::At(parent));
        let reds = lines.iter().filter_map(|line| parse_red(line));
        let reds = reds.map(|red| red.with_full_commit(&self.root));
        let passes_now = |seed: u64| at_tip.iter().any(|l| l.clean() && l.ran(seed));
        let mut reds = reds.filter(|red| red.scenario == name && self.seen_failing(red) && passes_now(red.seed));
        reds.find_map(|red| {
            let before = red.commit != green && is_ancestor(&self.root, &red.commit, green);
            let same =
                before && self.same_scenario(name, file, &red.commit, green) && self.same_file(file, &red.commit, tip);
            (same && self.code_changed(&red.commit, green)).then(|| red.commit.clone())
        })
    }

    /// Is this the scenario that ran at `from`? Its own file must not have changed, and neither may
    /// the Rust it shares: the scenarios crate, its own folder, and any folder its code reaches. Rust in
    /// another unit's folder that it doesn't reach says nothing about it. New files may arrive, and
    /// another scenario's file beside it may change. A `Cargo.toml` may gain lines, and may not lose or
    /// change one. A `mod.rs` and the crate's `main.rs` may gain only whole declarations in their place
    /// (`adds_only_declarations`), and a `mod.rs` whose lines decide what runs or how it is judged not even
    /// those. Only a file in its own folder that is no list is freed by holding another scenario's covers line. Any
    /// other file that isn't Rust may change: a `RED.md` grows, and a README is not the scenario.
    fn same_scenario(&self, name: &str, file: &str, from: &str, to: &str) -> bool {
        if !self.same_file(file, from, to) {
            return false;
        }
        let args = ["diff", "--name-status", "--no-renames", from, to, "--"];
        let args: Vec<&str> = args.into_iter().chain(["scenarios", SCENARIO_CRATE]).collect();
        let Ok(changed) = git_paths(&self.root, &args) else {
            return false;
        };
        let own = unit_folder(file);
        // Asked only if something elsewhere changed, and then once. It reads every file it reaches.
        let reached = OnceCell::new();
        let reaches = |path: &str| {
            let folders = reached.get_or_init(|| self.reached_from(&own, from).zip(self.reached_from(&own, to)));
            let reached_by = |(at_from, at_to): &(BTreeSet<String>, BTreeSet<String>)| {
                at_from.iter().chain(at_to).any(|folder| in_folder(path, folder))
            };
            folders.as_ref().is_none_or(reached_by)
        };
        changed.chunks(2).all(|change| {
            let [status, path] = change else { return false };
            let manifest = path.ends_with("/Cargo.toml");
            let elsewhere = !in_folder(path, &own) && !path.starts_with(SCENARIO_CRATE);
            status == "A"
                || (!manifest && !path.ends_with(".rs"))
                || (elsewhere && !reaches(path))
                || (in_folder(path, &own) && !is_a_list(path) && self.speaks_for_another(name, path, from))
                || (manifest && only_adds_lines(&self.root, path, from, to))
                || adds_only_declarations(&self.root, path, from, to)
        })
    }

    /// The folders of `scenarios/` that code in `own` can use at `commit`, following what compiles and
    /// not where it sits. Every unit builds into one binary, so one uses another by the name `main.rs`
    /// gives its module, however the path to it is spelled, and so does the crate's shared code. What
    /// can't be followed from the source answers `None`, which reaches everything: a macro that crosses
    /// needs no module's name, a `#[path]` or an `include!` that climbs out may name any file, and the
    /// compiler reads through a symlink.
    fn reached_from(&self, own: &str, commit: &str) -> Option<BTreeSet<String>> {
        let tree = Tree::At(commit.to_string());
        let crossing_macro = tree.grep(&self.root, "macro_export|macro_use", &["scenarios", SCENARIO_CRATE]);
        if !crossing_macro.is_empty() {
            return None;
        }
        let main = scan(&tree.read(&self.root, SCENARIO_MAIN)?);
        if main.unterminated || include_climbs(&main.tokens) {
            return None;
        }
        let units = units_in(&main.tokens);
        let shared = units.iter().filter(|(name, _)| main_shares(&main.tokens, name));
        let mut reached: BTreeSet<String> = shared.map(|(_, folder)| folder.clone()).collect();
        reached.insert(own.to_string());
        let mut to_read: Vec<String> = reached.iter().cloned().collect();
        to_read.push(SCENARIO_CRATE.to_string());
        while let Some(folder) = to_read.pop() {
            for entry in git_paths(&self.root, &["ls-tree", "-r", commit, "--", &folder]).ok()? {
                let (kind, path) = entry.split_once('\t')?;
                if kind.starts_with("120000") {
                    return None;
                }
                if path == SCENARIO_MAIN || !path.ends_with(".rs") {
                    continue;
                }
                let source = scan(&tree.read(&self.root, path)?);
                if source.unterminated || include_climbs(&source.tokens) || path_climbs(&source.tokens) {
                    return None;
                }
                for (name, unit) in &units {
                    if source.tokens.contains(name) && reached.insert(unit.clone()) {
                        to_read.push(unit.clone());
                    }
                }
            }
        }
        Some(reached)
    }

    fn same_file(&self, file: &str, from: &str, to: &str) -> bool {
        let blob = |commit: &str| {
            git_opt(
                &self.root,
                &["rev-parse", "--verify", "--quiet", &format!("{commit}:{file}")],
            )
        };
        blob(from).is_some() && blob(from) == blob(to)
    }

    fn speaks_for_another(&self, name: &str, path: &str, commit: &str) -> bool {
        let text = Tree::At(commit.to_string()).read(&self.root, path).unwrap_or_default();
        let found = parse_decls(path, &text);
        !found.is_empty() && found.iter().all(|decl| decl.check != name)
    }

    /// Did the code behind a scenario change? A comment is no change, and the scenarios crate is the
    /// scenario. The simulator is code here: the DST audit, not this, reads each change to it.
    fn code_changed(&self, from: &str, to: &str) -> bool {
        let mut args = vec!["diff", "--name-only", "--no-renames", from, to, "--"];
        args.extend(CODE);
        let changed = git_paths(&self.root, &args).unwrap_or_default();
        let tokens = |commit: &str, path: &str| {
            let text = Tree::At(commit.to_string()).read(&self.root, path).unwrap_or_default();
            scan(&text).tokens
        };
        let mut code = changed.iter().filter(|path| !path.starts_with(SCENARIO_CRATE));
        code.any(|path| !path.ends_with(".rs") || tokens(from, path) != tokens(to, path))
    }

    /// A `RED.md` line alone is only text: the simulator must have failed this seed at this commit.
    fn seen_failing(&self, red: &Red) -> bool {
        let lines = self.dst.get(&red.commit).into_iter().flatten();
        lines
            .filter(|l| l.scenario == red.scenario)
            .any(|l| l.assertion.contains(&red.seed))
    }

    /// The verdict for a plant at this commit, by the check its header names now. With no gate there is none.
    fn plant(&self, plant: &plant::Plant) -> PlantState {
        let key = format!("{}/{}", plant.id, plant.name);
        let verdicts = self.plants.iter().rev().filter(|_| self.tip_gate().is_some());
        let found = verdicts.into_iter().find(|l| l.key == key && l.check == plant.check);
        PlantState {
            name: plant.name.clone(),
            check: plant.check.clone(),
            invariant: plant.invariant.clone(),
            by: plant.by.clone(),
            verdict: found.map_or("not run".to_string(), |line| line.verdict.clone()),
            commit: found.and(self.commits.first().cloned()),
        }
    }
}

/// The rule for a suite invariant, on checks and plants made up for it: it counts for an ID on a plant of that ID it
/// caught, and on nothing else.
fn suite_cases() -> (usize, Vec<String>) {
    let check = |invariant: Option<&str>, counts: bool| Covering {
        name: "a_storm_holds_every_invariant".to_string(),
        invariant: invariant.map(str::to_string),
        owner: invariant.map(|_| "t2".to_string()),
        route: "dst".to_string(),
        ran: counts,
        failing: false,
        counts,
        last_pass: None,
        seeds: None,
        twice_only_on: None,
        red: None,
        green: None,
    };
    let plant = |invariant: Option<&str>, verdict: &str, by: Option<&str>| PlantState {
        name: "a-bug".to_string(),
        check: "a_storm_holds_every_invariant".to_string(),
        invariant: invariant.map(str::to_string),
        by: by.map(str::to_string),
        verdict: verdict.to_string(),
        commit: None,
    };
    let it = Some("one_holder_at_a_position");
    let other = Some("a_log_has_no_gap");
    let writer = Some("plant-writer");
    let cases = [
        (
            "a plant filed against it by another hand is caught",
            check(it, true),
            vec![plant(it, "caught", writer)],
            true,
        ),
        (
            "its plant was missed",
            check(it, true),
            vec![plant(it, "missed", writer)],
            false,
        ),
        (
            "its plant has not run",
            check(it, true),
            vec![plant(it, "not run", writer)],
            false,
        ),
        (
            "its caught plant is by its own owner",
            check(it, true),
            vec![plant(it, "caught", Some("t2"))],
            false,
        ),
        (
            "its caught plant names no author",
            check(it, true),
            vec![plant(it, "caught", None)],
            false,
        ),
        (
            "only a plant against another invariant is caught",
            check(it, true),
            vec![plant(other, "caught", writer)],
            false,
        ),
        (
            "only a plant against the scenario as a whole is caught",
            check(it, true),
            vec![plant(None, "caught", writer)],
            false,
        ),
        ("it has no plant", check(it, true), vec![], false),
        (
            "its plant is caught but it does not pass on its seeds",
            check(it, false),
            vec![plant(it, "caught", writer)],
            false,
        ),
        (
            "a check that is no invariant counts as its rules say",
            check(None, true),
            vec![],
            true,
        ),
    ];
    let mut broken = vec![];
    for (what, check, plants, want) in &cases {
        if counts_for(check, plants) != *want {
            let verdict = if *want {
                "must count, and did not"
            } else {
                "must not count, and did"
            };
            broken.push(format!("the suite's invariants: when {what}, the invariant {verdict}"));
        }
    }
    (cases.len(), broken)
}

/// Whether a check counts for the ID these plants are of. A suite invariant counts only when one of those plants was
/// filed against it and it caught that plant: the plant runner calls a plant caught by an invariant only when that
/// invariant is the one that broke (`plant::judged`). Any other check counts as its own rules say.
fn counts_for(check: &Covering, plants: &[PlantState]) -> bool {
    let against = |p: &&PlantState| {
        p.check == check.name
            && p.invariant == check.invariant
            && p.by.is_some()
            && check.owner.is_some()
            && p.by != check.owner
    };
    check.counts && (check.invariant.is_none() || plants.iter().filter(against).any(|p| p.verdict == "caught"))
}

pub fn compute(root: &Path, state: &Path, main: &str) -> Result<Ledger> {
    if main.is_empty() {
        return Ok(Ledger::no_rows(false));
    }
    let on_main = History::at(root, state, main)?;
    let tree = Tree::At(main.to_string());
    let Some(ids) = tree.read(root, "promises/ids.txt") else {
        return Ok(Ledger::no_rows(true));
    };
    let must_have = list_lines(&tree.read(root, "promises/must-have.txt").unwrap_or_default());
    let route_of = routes_in(root, &tree);
    let held = held_rows(root, &tree);
    let decls = decls(root, &tree);
    let plants = plant::load(root, &tree);

    let mut rows = Vec::new();
    for id in list_lines(&ids).into_iter().chain(extra_ids(root, &tree)) {
        let covering = decls.iter().filter(|d| d.ids.contains(&id));
        let checks: Vec<Covering> = covering
            .map(|d| {
                if d.route == "dst" {
                    on_main.scenario(d)
                } else {
                    on_main.script(d)
                }
            })
            .collect();
        let of_id = plants.iter().filter(|p| p.id == id);
        let plants: Vec<PlantState> = of_id.map(|p| on_main.plant(p)).collect();
        // Met: a check by the route SPEC gives this ID that counts, and every planted bug caught by
        // one. Other checks may cover the ID too, but a route of one's own choosing proves nothing.
        let route = route_of.get(&id).cloned().unwrap_or_default();
        // What a check's `counts` says, in the printout and the JSON, is whether it counts for this row.
        let counted: Vec<bool> = checks.iter().map(|c| counts_for(c, &plants)).collect();
        let mut checks = checks;
        for (check, counts) in checks.iter_mut().zip(counted) {
            check.counts = counts;
        }
        let by_route = |c: &&Covering| c.route == route && c.counts;
        let caught = |p: &PlantState| {
            p.verdict == "caught"
                && checks
                    .iter()
                    .filter(by_route)
                    .any(|c| c.name == p.check && c.invariant == p.invariant)
        };
        let met = checks.iter().any(|c| by_route(&c)) && !plants.is_empty() && plants.iter().all(caught);
        let held = held.get(&id).cloned();
        rows.push(Row {
            must_have: must_have.contains(&id),
            met: met && held.is_none(),
            held,
            route,
            id,
            checks,
            plants,
        });
    }

    let apps = list_lines(&tree.read(root, "promises/apps.txt").unwrap_or_default());
    let passed = |prefix: &str, app: &String| {
        let name = format!("{prefix}-{app}");
        on_main
            .tip_gate()
            .is_some_and(|r| r.checks.iter().any(|c| c.0 == name && c.1))
    };
    let admitted = apps.iter().filter(|app| passed("admit", app)).count();
    let parity = apps.iter().filter(|app| passed("parity", app)).count();
    let must_met = rows.iter().filter(|r| r.must_have && r.met).count();
    let met = rows.iter().filter(|r| r.met).count();
    Ok(Ledger {
        must_have: (must_met, must_have.len()),
        apps: (admitted, parity, apps.len()),
        all: (met, rows.len()),
        green: true,
        rows,
    })
}

fn short(commit: &str) -> &str {
    commit.get(..12).unwrap_or(commit)
}

impl Ledger {
    pub fn print(&self) {
        let (must_met, must_of) = self.must_have;
        let (admitted, parity, apps) = self.apps;
        let (met, all) = self.all;
        println!("the distance to the goal (docs/VERIFICATION.md):");
        let no_list = |of: usize| if of == 0 { " (no list yet)" } else { "" };
        println!(
            "  1. UniKon must-have promises met: {must_met} of {must_of}{}",
            no_list(must_of)
        );
        println!(
            "  2. UniKon apps admitted on v2: {admitted} of {apps}, {parity} passed parity with v1{}",
            no_list(apps)
        );
        println!("  3. all promises met: {met} of {all}");
        let mut checks = self.rows.iter().flat_map(|row| &row.checks);
        if checks.any(|check| check.twice_only_on.is_some()) {
            println!("  at this gate each dst seed ran once and only a sample ran twice, not every seed twice");
        }
        if !self.green {
            println!("no gate has been green on main yet, so no row counts");
        } else if self.rows.is_empty() {
            println!("the last green gate's tree has no promises/ids.txt, so there are no rows");
        }
        println!("rows with a check or a plant:");
        for row in self
            .rows
            .iter()
            .filter(|r| !r.checks.is_empty() || !r.plants.is_empty() || r.held.is_some())
        {
            let state = match &row.held {
                Some(why) => format!("held: {why}"),
                None if row.met => "met".to_string(),
                None => "not met".to_string(),
            };
            println!("  {} [{}] {state}", row.id, row.route);
            for check in &row.checks {
                let of = check
                    .invariant
                    .as_ref()
                    .map_or_else(String::new, |i| format!(", invariant {i}"));
                let mut line = format!("    {}{of} [{}]", check.name, check.route);
                line.push_str(match (check.ran, check.failing) {
                    (true, _) => " ran",
                    (_, true) => " red at the gate",
                    _ => " no result at the gate",
                });
                if let Some(commit) = &check.last_pass {
                    line.push_str(&format!(", last pass {}", short(commit)));
                }
                if let Some(seeds) = check.seeds {
                    line.push_str(&format!(" on {seeds} seeds"));
                }
                if let Some(repeated) = check.twice_only_on {
                    line.push_str(&format!(", each once and {repeated} of them twice"));
                }
                if check.invariant.is_some() {
                    let caught = if check.counts { "caught" } else { "no caught" };
                    line.push_str(&format!(
                        ", a suite invariant: no red asked, {caught} plant of this row against it"
                    ));
                } else if check.route == "dst" {
                    match (&check.red, &check.green) {
                        (Some(red), Some(green)) => {
                            line.push_str(&format!(", red {} before green {}", short(red), short(green)));
                        }
                        _ => line.push_str(", no red before green"),
                    }
                }
                println!("{line}");
            }
            for plant in &row.plants {
                let at = plant
                    .commit
                    .as_deref()
                    .map_or(String::new(), |c| format!(" at {}", short(c)));
                let of = plant
                    .invariant
                    .as_ref()
                    .map_or_else(String::new, |i| format!(", invariant {i}"));
                println!("    plant {} by {}{of}: {}{at}", plant.name, plant.check, plant.verdict);
            }
        }
        let bare: Vec<&str> = self
            .rows
            .iter()
            .filter(|r| r.checks.is_empty() && r.plants.is_empty() && r.held.is_none())
            .map(|r| r.id.as_str())
            .collect();
        println!("rows with neither ({}): {}", bare.len(), bare.join(" "));
    }

    pub fn json(&self) -> String {
        let (must_met, must_of) = self.must_have;
        let (admitted, parity, apps) = self.apps;
        let (met, all) = self.all;
        let or_null = |value: &Option<String>| value.as_deref().map_or("null".to_string(), quote);
        let rows: Vec<String> = self
            .rows
            .iter()
            .map(|row| {
                let checks: Vec<String> = row
                    .checks
                    .iter()
                    .map(|c| {
                        format!(
                            "{{\"check\":{},\"invariant\":{},\"route\":{},\"ran\":{},\"failing\":{},\"counts\":{},\"last_pass\":{},\"seeds\":{},\"twice_only_on\":{},\"red\":{},\"green\":{}}}",
                            quote(&c.name),
                            or_null(&c.invariant),
                            quote(&c.route),
                            c.ran,
                            c.failing,
                            c.counts,
                            or_null(&c.last_pass),
                            c.seeds.map_or("null".to_string(), |n| n.to_string()),
                            c.twice_only_on.map_or("null".to_string(), |n| n.to_string()),
                            or_null(&c.red),
                            or_null(&c.green),
                        )
                    })
                    .collect();
                let plants: Vec<String> = row
                    .plants
                    .iter()
                    .map(|p| {
                        format!(
                            "{{\"plant\":{},\"check\":{},\"invariant\":{},\"verdict\":{},\"caught\":{},\"commit\":{}}}",
                            quote(&p.name),
                            quote(&p.check),
                            or_null(&p.invariant),
                            quote(&p.verdict),
                            p.verdict == "caught",
                            or_null(&p.commit),
                        )
                    })
                    .collect();
                format!(
                    "{{\"id\":{},\"route\":{},\"must_have\":{},\"met\":{},\"held\":{},\"checks\":[{}],\"plants\":[{}]}}",
                    quote(&row.id),
                    quote(&row.route),
                    row.must_have,
                    row.met,
                    or_null(&row.held),
                    checks.join(","),
                    plants.join(",")
                )
            })
            .collect();
        format!(
            "\"numbers\":{{\"must_have\":{{\"met\":{must_met},\"of\":{must_of}}},\"apps\":{{\"admitted\":{admitted},\"parity\":{parity},\"of\":{apps}}},\"all\":{{\"met\":{met},\"of\":{all}}}}},\"gate_green\":{},\"rows\":[{}]",
            self.green,
            rows.join(",")
        )
    }
}

/// Does this change to a file only add lines?
pub fn only_adds_lines(root: &Path, path: &str, from: &str, to: &str) -> bool {
    let literal = format!(":(literal){path}");
    let numbers = git(root, &["diff", "--numstat", "--no-renames", from, to, "--", &literal]);
    numbers.is_ok_and(|text| text.split_whitespace().nth(1) == Some("0"))
}
