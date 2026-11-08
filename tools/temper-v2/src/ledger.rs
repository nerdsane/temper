//! The promise ledger: one row per SPEC ID, computed from git and the check results on main.
//!
//! A row counts as met only under docs/VERIFICATION.md's rule. Nothing here reads an agent's
//! report, and everything but the history of red and green is read at main's tip alone: a tip with
//! no landing of its own has no met row. A check that names an ID but never ran counts for nothing,
//! and so does a `RED.md` line that entered history after green, whose commit the simulator was never
//! seen failing at, whose seed does not pass at the tip, or whose scenario changed or whose code did
//! not between red and green.

use std::collections::{BTreeSet, HashMap};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use crate::dst::DstLine;
use crate::json::quote;
use crate::plant::{self, PlantLine};
use crate::source::{attributes, is_plain_name, scan, source_files};
use crate::structure;
use crate::{
    Record, Result, all_records, cargo, check_scripts, git, git_opt, git_paths, is_ancestor, is_executable, repo_root,
    state_dir,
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
/// a `check = "..."` beside it, or else the file's stem.
pub struct Decl {
    pub file: String,
    pub check: String,
    pub route: String,
    pub ids: Vec<String>,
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
        let covering = |d: &Decl| d.check == plant.check && d.ids.contains(&plant.id) && Some(&d.route) == route;
        if !decls.iter().any(covering) {
            let shown = route.map_or("?", String::as_str);
            broken.push(format!(
                "{at}: its check {:?} does not cover {} by its route, {shown}",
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

    for line in &broken {
        println!("ledger-check: {line}");
    }
    if broken.is_empty() {
        println!("ledger-check: ok ({} IDs, {} covers lines)", ids.len(), decls.len());
    }
    Ok(broken.is_empty())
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
    tip_landed: bool,
}

impl Ledger {
    fn no_rows(tip_landed: bool) -> Ledger {
        Ledger {
            rows: Vec::new(),
            must_have: (0, 0),
            apps: (0, 0, 0),
            all: (0, 0),
            tip_landed,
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
    route: String,
    ran: bool,
    /// It ran at the tip, and failed: a scenario still red, as it may be until its machine exists.
    failing: bool,
    counts: bool,
    last_pass: Option<String>,
    seeds: Option<u64>,
    /// The commit the scenario was seen failing at, when that came before `green`.
    red: Option<String>,
    green: Option<String>,
}

struct PlantState {
    name: String,
    check: String,
    verdict: String,
    commit: Option<String>,
}

/// Everything recorded at the commits on main, newest first.
pub struct History {
    root: PathBuf,
    commits: Vec<String>,
    /// Landings only: a `check` run proves nothing about how main got here.
    landings: HashMap<String, Record>,
    dst: HashMap<String, Vec<DstLine>>,
    /// The plant verdicts at the tip. An older verdict says nothing about this tree.
    plants: Vec<PlantLine>,
    /// Every commit `land` rebased, and what it became.
    rebased: Vec<(String, String)>,
    seeds_needed: u64,
}

fn read_lines<T>(path: &Path, parse: impl Fn(&str) -> Option<T>) -> Vec<T> {
    let text = fs::read_to_string(path).unwrap_or_default();
    text.lines().filter_map(parse).collect()
}

impl History {
    /// What is recorded for main as it stands, which is nothing if there is no main.
    pub fn load(root: &Path, state: &Path) -> Result<History> {
        let main = git_opt(root, &["rev-parse", "--verify", "--quiet", "refs/heads/main"]);
        History::at(root, state, main.as_deref().unwrap_or_default())
    }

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
        let mut landings = HashMap::new();
        for record in all_records(state).into_iter().filter(|r| r.landed) {
            landings.insert(record.commit.clone(), record);
        }
        Ok(History {
            root: root.to_path_buf(),
            commits,
            landings,
            dst,
            plants: read_lines(&state.join("plants").join(main), PlantLine::parse),
            rebased: read_lines(&state.join("rebased"), |line| {
                let (old, new) = line.split_once(' ')?;
                Some((old.to_string(), new.to_string()))
            }),
            seeds_needed: at_main
                .read(root, "checks/dst-seeds")
                .and_then(|text| text.trim().parse().ok())
                .filter(|seeds| *seeds > 0)
                .unwrap_or(u64::MAX),
        })
    }

    /// The landing of main's tip, and only of its tip: a commit that reached main another way has
    /// none, and its rows count for nothing until a landing passes.
    fn tip_landing(&self) -> Option<&Record> {
        self.landings.get(self.commits.first()?)
    }

    /// A script counts only if the landing of main's tip shows it passed.
    fn script(&self, decl: &Decl) -> Covering {
        let passed = |record: &Record| record.checks.iter().any(|c| c.0 == decl.check && c.1);
        let ran = self.tip_landing().is_some_and(passed);
        let last_pass = self.commits.iter().find(|c| self.landings.get(*c).is_some_and(passed));
        Covering {
            name: decl.check.clone(),
            route: decl.route.clone(),
            ran,
            failing: false,
            counts: ran,
            last_pass: last_pass.cloned(),
            seeds: None,
            red: None,
            green: None,
        }
    }

    /// What ran at this commit, or at what `land` rebased into it. A rebase forgets no earlier pass.
    fn passed_at(&self, name: &str, commit: &str) -> bool {
        let before = self
            .rebased
            .iter()
            .filter(|(_, new)| new == commit)
            .map(|(old, _)| old.as_str());
        let forms = std::iter::once(commit).chain(before);
        let lines = forms.filter_map(|form| self.dst.get(form)).flatten();
        let mut lines = lines.filter(|l| l.scenario == name).peekable();
        lines.peek().is_some() && lines.all(DstLine::clean)
    }

    /// A scenario counts if the results at main's tip show it passing on the set number of seeds,
    /// each run twice, after a red that meets `red_before` at a commit before its green one.
    fn scenario(&self, decl: &Decl) -> Covering {
        let name = decl.check.as_str();
        // A tip with no landing has no results that count, whatever was run at it.
        let tip = self.commits.first().filter(|_| self.tip_landing().is_some());
        let lines = tip.and_then(|tip| self.dst.get(tip)).into_iter().flatten();
        let at_tip: Vec<&DstLine> = lines.filter(|l| l.scenario == name).collect();
        let ran = !at_tip.is_empty() && at_tip.iter().all(|l| l.clean());
        let seeds = at_tip.iter().filter(|l| l.twice).map(|l| l.seeds).max();
        let green = self.commits.iter().rev().find(|c| self.passed_at(name, c));
        let red = green.and_then(|green| self.red_before(name, &decl.file, green, &at_tip));
        Covering {
            name: name.to_string(),
            route: decl.route.clone(),
            ran,
            failing: !at_tip.is_empty() && !ran,
            counts: ran && red.is_some() && seeds.is_some_and(|n| n >= self.seeds_needed),
            last_pass: self.commits.iter().find(|c| self.passed_at(name, c)).cloned(),
            seeds,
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
            let on_main = self.on_main_before(&red.commit, green)?;
            let same = self.same_scenario(name, file, &on_main, green) && self.same_file(file, &on_main, tip);
            (same && self.code_changed(&on_main, green)).then(|| red.commit.clone())
        })
    }

    /// Is this the scenario that ran at `from`? Its own file must not have changed, and neither may
    /// anything it shares: the scenarios crate and the files beside it. New files may arrive, another
    /// scenario's file may change, a `RED.md` grows, and a `mod.rs` may gain lines to list a scenario.
    fn same_scenario(&self, name: &str, file: &str, from: &str, to: &str) -> bool {
        if !self.same_file(file, from, to) {
            return false;
        }
        let args = ["diff", "--name-status", "--no-renames", from, to, "--"];
        let args: Vec<&str> = args.into_iter().chain(["scenarios", SCENARIO_CRATE]).collect();
        let Ok(changed) = git_paths(&self.root, &args) else {
            return false;
        };
        changed.chunks(2).all(|change| {
            let [status, path] = change else { return false };
            status == "A"
                || path.ends_with("RED.md")
                || self.speaks_for_another(name, path, from)
                || (path.ends_with("mod.rs") && only_adds_lines(&self.root, path, from, to))
        })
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

    /// May this failing run land? SPEC section 0: a unit can land before the machine its scenario
    /// needs, and that scenario stays red until the machine exists. So a scenario may fail on an
    /// assertion only if it never passed on main, and a `RED.md` line in this tree names a seed the
    /// simulator saw fail and which still fails. Having passed on main, failing is a regression.
    pub fn stays_red(&self, root: &Path, line: &DstLine) -> bool {
        if line.assertion.is_empty() || !line.crash.is_empty() || !line.mismatch.is_empty() {
            return false;
        }
        if self.commits.iter().any(|commit| self.passed_at(&line.scenario, commit)) {
            return false;
        }
        let lines = red_lines(root, &Tree::Work);
        let reds = lines.iter().filter_map(|text| parse_red(text));
        let mut reds = reds.map(|red| red.with_full_commit(root));
        reds.any(|red| red.scenario == line.scenario && line.assertion.contains(&red.seed) && self.seen_failing(&red))
    }

    /// A `RED.md` line alone is only text: the simulator must have failed this seed at this commit.
    fn seen_failing(&self, red: &Red) -> bool {
        let lines = self.dst.get(&red.commit).into_iter().flatten();
        lines
            .filter(|l| l.scenario == red.scenario)
            .any(|l| l.assertion.contains(&red.seed))
    }

    /// This commit, or what `land` rebased it into, if that is an ancestor of green.
    fn on_main_before(&self, commit: &str, green: &str) -> Option<String> {
        let rebased = self
            .rebased
            .iter()
            .filter(|(old, _)| old == commit)
            .map(|(_, new)| new.as_str());
        let mut forms = std::iter::once(commit).chain(rebased);
        let before = forms.find(|form| *form != green && is_ancestor(&self.root, form, green));
        before.map(str::to_string)
    }

    /// The verdict for a plant at main's tip, by the check its header names now. A tip with no landing
    /// has none.
    fn plant(&self, plant: &plant::Plant) -> PlantState {
        let key = format!("{}/{}", plant.id, plant.name);
        let verdicts = self.plants.iter().rev().filter(|_| self.tip_landing().is_some());
        let found = verdicts.into_iter().find(|l| l.key == key && l.check == plant.check);
        PlantState {
            name: plant.name.clone(),
            check: plant.check.clone(),
            verdict: found.map_or("not run".to_string(), |line| line.verdict.clone()),
            commit: found.and(self.commits.first().cloned()),
        }
    }
}

pub fn compute(root: &Path, state: &Path, main: &str) -> Result<Ledger> {
    if main.is_empty() {
        return Ok(Ledger::no_rows(false));
    }
    let on_main = History::at(root, state, main)?;
    let tree = Tree::At(main.to_string());
    let Some(ids) = tree.read(root, "promises/ids.txt") else {
        return Ok(Ledger::no_rows(on_main.tip_landing().is_some()));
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
        let by_route = |c: &&Covering| c.route == route && c.counts;
        let caught =
            |p: &PlantState| p.verdict == "caught" && checks.iter().filter(by_route).any(|c| c.name == p.check);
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
            .tip_landing()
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
        tip_landed: on_main.tip_landing().is_some(),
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
        if !self.tip_landed {
            println!("main's tip has no landing of its own, so no row counts until land passes");
        }
        if self.rows.is_empty() {
            println!("main's tip has no promises/ids.txt, so there are no rows");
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
                let mut line = format!("    {} [{}]", check.name, check.route);
                line.push_str(match (check.ran, check.failing) {
                    (true, _) => " ran",
                    (_, true) => " red at the tip",
                    _ => " no result at the tip",
                });
                if let Some(commit) = &check.last_pass {
                    line.push_str(&format!(", last pass {}", short(commit)));
                }
                if let Some(seeds) = check.seeds {
                    line.push_str(&format!(" on {seeds} seeds"));
                }
                if check.route == "dst" {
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
                println!("    plant {} by {}: {}{at}", plant.name, plant.check, plant.verdict);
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
                            "{{\"check\":{},\"route\":{},\"ran\":{},\"failing\":{},\"counts\":{},\"last_pass\":{},\"seeds\":{},\"red\":{},\"green\":{}}}",
                            quote(&c.name),
                            quote(&c.route),
                            c.ran,
                            c.failing,
                            c.counts,
                            or_null(&c.last_pass),
                            c.seeds.map_or("null".to_string(), |n| n.to_string()),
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
                            "{{\"plant\":{},\"check\":{},\"verdict\":{},\"caught\":{},\"commit\":{}}}",
                            quote(&p.name),
                            quote(&p.check),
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
            "\"numbers\":{{\"must_have\":{{\"met\":{must_met},\"of\":{must_of}}},\"apps\":{{\"admitted\":{admitted},\"parity\":{parity},\"of\":{apps}}},\"all\":{{\"met\":{met},\"of\":{all}}}}},\"tip_landed\":{},\"rows\":[{}]",
            self.tip_landed,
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

/// Used by `land`: a commit that was rebased keeps its red, under its new id.
pub fn record_rebase(root: &Path, main: &str, old_tip: &str, new_tip: &str) -> Result<()> {
    if old_tip == new_tip {
        return Ok(());
    }
    let state = state_dir(root)?;
    let key = "--format=%H %at %s";
    let listed = |range: String| git(root, &["log", key, &range]);
    let new = listed(format!("{main}..{new_tip}"))?;
    let base = git(root, &["merge-base", main, old_tip])?;
    let old = listed(format!("{base}..{old_tip}"))?;
    let mut lines = String::new();
    let mut unmatched: Vec<&str> = new.lines().collect();
    for line in old.lines() {
        let Some((old_sha, what)) = line.split_once(' ') else {
            continue;
        };
        let same = unmatched
            .iter()
            .position(|l| l.split_once(' ').is_some_and(|(_, w)| w == what));
        if let Some((new_sha, _)) = same.and_then(|at| unmatched.remove(at).split_once(' ')) {
            lines.push_str(&format!("{old_sha} {new_sha}\n"));
        }
    }
    let path = state.join("rebased");
    let mut text = fs::read_to_string(&path).unwrap_or_default();
    text.push_str(&lines);
    fs::write(path, text).map_err(|e| e.to_string())
}
