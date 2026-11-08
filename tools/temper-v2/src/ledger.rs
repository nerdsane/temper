//! The promise ledger: one row per SPEC ID, computed from git and the check results on main.
//!
//! A row counts as met only under docs/VERIFICATION.md's rule. Nothing here reads an agent's
//! report, and everything but the history of red and green is read at main's tip alone: a tip with
//! no landing of its own has no met row. A check that names an ID but never ran counts for nothing,
//! and so does a `RED.md` line that entered history after green, whose commit the simulator was never
//! seen failing at, or whose scenario changed or whose code did not between red and green.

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
    Record, Result, all_records, check_scripts, git, git_opt, is_ancestor, is_executable, repo_root, state_dir,
};

pub const ROUTES: [&str; 6] = ["proven", "runtime", "dst", "qa", "structure", "budget"];
/// Where a check may declare what it covers: a script in its own text, a scenario in its own source.
const DECLARED_IN: [&str; 2] = ["checks", "scenarios"];
/// Where a covers line would claim a check it is not part of.
const NOT_DECLARED_IN: [&str; 2] = ["crates", "models"];
/// The code behind a scenario is what lies here, apart from the scenarios crate itself.
const CODE: [&str; 2] = ["crates", "vendor"];
const SCENARIO_CRATE: &str = "crates/temper-scenarios/";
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
            Tree::At(rev) => git_opt(root, &["ls-tree", "-r", "--name-only", rev, "--", dir]),
            Tree::Work => git_opt(
                root,
                &["ls-files", "--cached", "--others", "--exclude-standard", "--", dir],
            ),
        };
        listing.unwrap_or_default().lines().map(str::to_string).collect()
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
        let found = git_opt(root, &args).unwrap_or_default();
        found
            .lines()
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

/// `ID route` lines as a map.
fn routes_in(root: &Path, tree: &Tree) -> HashMap<String, String> {
    let lines = list_lines(&tree.read(root, "promises/routes.txt").unwrap_or_default());
    let pairs = lines.iter().filter_map(|l| l.split_once(' '));
    pairs.map(|(id, route)| (id.to_string(), route.to_string())).collect()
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
    let known: BTreeSet<&str> = ids.iter().map(String::as_str).collect();
    for id in list_lines(&tree.read(&root, "promises/must-have.txt").unwrap_or_default()) {
        if !known.contains(id.as_str()) {
            broken.push(format!("promises/must-have.txt: {id} is not a SPEC ID"));
        }
    }
    for line in list_lines(&tree.read(&root, "promises/held.txt").unwrap_or_default()) {
        let id = line.split_whitespace().next().unwrap_or_default();
        if !known.contains(id) {
            broken.push(format!("promises/held.txt: {id} is not a SPEC ID"));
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
    for file in tree.grep(&root, COVERS_LINE, &NOT_DECLARED_IN) {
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

    let route_of = routes_in(&root, &tree);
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

struct Row {
    id: String,
    route: String,
    must_have: bool,
    checks: Vec<Covering>,
    plants: Vec<PlantState>,
    met: bool,
}

/// One check that covers a row, and whether it counts.
struct Covering {
    name: String,
    route: String,
    ran: bool,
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
struct OnMain {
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

impl OnMain {
    fn load(root: &Path, state: &Path, main: &str) -> Result<OnMain> {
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
        let commits: Vec<String> = git(root, &["rev-list", main])?.lines().map(str::to_string).collect();
        let mut landings = HashMap::new();
        for record in all_records(state).into_iter().filter(|r| r.landed) {
            landings.insert(record.commit.clone(), record);
        }
        Ok(OnMain {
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
            counts: ran,
            last_pass: last_pass.cloned(),
            seeds: None,
            red: None,
            green: None,
        }
    }

    /// A scenario counts if the results at main's tip show it passing on the set number of seeds,
    /// each run twice, after a red that meets `red_before` at a commit before its green one.
    fn scenario(&self, decl: &Decl) -> Covering {
        let name = decl.check.as_str();
        let lines_at = |commit: &String| -> Vec<&DstLine> {
            let lines = self.dst.get(commit).into_iter().flatten();
            lines.filter(|l| l.scenario == name).collect()
        };
        let passed_at = |commit: &&String| {
            let lines = lines_at(commit);
            !lines.is_empty() && lines.iter().all(|l| l.clean())
        };
        let tip = self.commits.first();
        let ran = tip.is_some_and(|c| passed_at(&c));
        let at_tip = tip.map_or(Vec::new(), lines_at);
        let seeds = at_tip.iter().filter(|l| l.twice).map(|l| l.seeds).max();
        let green = self.commits.iter().rev().find(passed_at);
        let red = green.and_then(|green| self.red_before(name, &decl.file, green));
        Covering {
            name: name.to_string(),
            route: decl.route.clone(),
            ran,
            counts: ran && red.is_some() && seeds.is_some_and(|n| n >= self.seeds_needed),
            last_pass: self.commits.iter().find(passed_at).cloned(),
            seeds,
            red,
            green: green.cloned(),
        }
    }

    /// The red that makes this green count. Its `RED.md` line must already be in history before
    /// green, the simulator must have seen it fail, and between the two the scenario must be the same
    /// and the code behind it must have changed: a scenario that passes without its unit's code, or
    /// that passes because it was edited, proves nothing.
    fn red_before(&self, name: &str, file: &str, green: &str) -> Option<String> {
        let parent = git_opt(&self.root, &["rev-parse", "--verify", "--quiet", &format!("{green}^")])?;
        let lines = red_lines(&self.root, &Tree::At(parent));
        let reds = lines.iter().filter_map(|line| parse_red(line));
        let reds = reds.map(|red| red.with_full_commit(&self.root));
        let mut reds = reds.filter(|red| red.scenario == name && self.seen_failing(red));
        reds.find_map(|red| {
            let on_main = self.on_main_before(&red.commit, green)?;
            let same = self.same_file(file, &on_main, green);
            (same && self.code_changed(&on_main, green)).then(|| red.commit.clone())
        })
    }

    fn same_file(&self, file: &str, a: &str, b: &str) -> bool {
        let blob = |commit: &str| {
            git_opt(
                &self.root,
                &["rev-parse", "--verify", "--quiet", &format!("{commit}:{file}")],
            )
        };
        blob(a).is_some() && blob(a) == blob(b)
    }

    fn code_changed(&self, from: &str, to: &str) -> bool {
        let mut args = vec!["diff", "--name-only", from, to, "--"];
        args.extend(CODE);
        let changed = git_opt(&self.root, &args).unwrap_or_default();
        changed.lines().any(|path| !path.starts_with(SCENARIO_CRATE))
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

    /// The verdict for a plant at main's tip, by the check its header names now.
    fn plant(&self, plant: &plant::Plant) -> PlantState {
        let key = format!("{}/{}", plant.id, plant.name);
        let found = self
            .plants
            .iter()
            .rev()
            .find(|l| l.key == key && l.check == plant.check);
        PlantState {
            name: plant.name.clone(),
            check: plant.check.clone(),
            verdict: found.map_or("not run".to_string(), |line| line.verdict.clone()),
            commit: found.and(self.commits.first().cloned()),
        }
    }
}

pub fn compute(root: &Path, state: &Path, main: &str) -> Result<Ledger> {
    let empty = Ledger {
        rows: Vec::new(),
        must_have: (0, 0),
        apps: (0, 0, 0),
        all: (0, 0),
        tip_landed: false,
    };
    if main.is_empty() {
        return Ok(empty);
    }
    let tree = Tree::At(main.to_string());
    let Some(ids) = tree.read(root, "promises/ids.txt") else {
        return Ok(empty);
    };
    let must_have = list_lines(&tree.read(root, "promises/must-have.txt").unwrap_or_default());
    let held = list_lines(&tree.read(root, "promises/held.txt").unwrap_or_default());
    let on_main = OnMain::load(root, state, main)?;
    let route_of = routes_in(root, &tree);
    let decls = decls(root, &tree);
    let plants = plant::load(root, &tree);

    let mut rows = Vec::new();
    for id in list_lines(&ids) {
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
        // A row held open stays unmet whatever its checks say: part of its route has not landed yet.
        let is_held = held
            .iter()
            .any(|line| line.split_whitespace().next() == Some(id.as_str()));
        let met = !is_held && checks.iter().any(|c| by_route(&c)) && !plants.is_empty() && plants.iter().all(caught);
        rows.push(Row {
            must_have: must_have.contains(&id),
            route,
            id,
            checks,
            plants,
            met,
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
        println!("  1. UniKon must-have promises met: {must_met} of {must_of}");
        println!("  2. UniKon apps admitted on v2: {admitted} of {apps}, {parity} passed parity with v1");
        println!("  3. all promises met: {met} of {all}");
        if !self.tip_landed {
            println!("main's tip has no landing of its own, so no row counts until land passes");
        }
        println!("rows with a check or a plant:");
        for row in self
            .rows
            .iter()
            .filter(|r| !r.checks.is_empty() || !r.plants.is_empty())
        {
            println!(
                "  {} [{}] {}",
                row.id,
                row.route,
                if row.met { "met" } else { "not met" }
            );
            for check in &row.checks {
                let mut line = format!("    {} [{}]", check.name, check.route);
                line.push_str(if check.ran { " ran" } else { " never ran on main" });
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
            .filter(|r| r.checks.is_empty() && r.plants.is_empty())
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
                            "{{\"check\":{},\"route\":{},\"ran\":{},\"counts\":{},\"last_pass\":{},\"seeds\":{},\"red\":{},\"green\":{}}}",
                            quote(&c.name),
                            quote(&c.route),
                            c.ran,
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
                    "{{\"id\":{},\"route\":{},\"must_have\":{},\"met\":{},\"checks\":[{}],\"plants\":[{}]}}",
                    quote(&row.id),
                    quote(&row.route),
                    row.must_have,
                    row.met,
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
    for line in old.lines() {
        let Some((old_sha, what)) = line.split_once(' ') else {
            continue;
        };
        let same = new.lines().find(|l| l.split_once(' ').is_some_and(|(_, w)| w == what));
        if let Some((new_sha, _)) = same.and_then(|l| l.split_once(' ')) {
            lines.push_str(&format!("{old_sha} {new_sha}\n"));
        }
    }
    let path = state.join("rebased");
    let mut text = fs::read_to_string(&path).unwrap_or_default();
    text.push_str(&lines);
    fs::write(path, text).map_err(|e| e.to_string())
}
