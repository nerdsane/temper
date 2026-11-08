//! The promise ledger: one row per SPEC ID, computed from git and the check results on main.
//!
//! A row counts as met only under docs/VERIFICATION.md's rule. Nothing here reads an agent's
//! report: a check that names an ID but never ran counts for nothing, and so does a `RED.md` whose
//! commit the simulator was never seen failing at, or which is not an ancestor of the green commit.

use std::collections::{BTreeSet, HashMap};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use crate::dst::DstLine;
use crate::json::quote;
use crate::plant::{self, PlantLine};
use crate::source::{rust_files, scan};
use crate::{Record, Result, all_records, git, git_opt, is_ancestor, is_executable, repo_root, state_dir};

pub const ROUTES: [&str; 6] = ["proven", "runtime", "dst", "qa", "structure", "budget"];
/// Where a check may declare what it covers.
const DECLARED_IN: [&str; 4] = ["checks", "scenarios", "models", "crates"];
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

fn spec_path() -> PathBuf {
    if let Some(path) = env::var_os("TEMPER_V2_SPEC") {
        return PathBuf::from(path);
    }
    let home = env::var_os("HOME").unwrap_or_default();
    PathBuf::from(home).join("dd/temper-v2-records/temper-v2-research/prep/SPEC.md")
}

/// The IDs in SPEC's `### <ID> <title>` headings, in SPEC's order.
fn spec_ids(path: &Path) -> Result<Vec<String>> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let is_id = |word: &&str| {
        let digits = word.rsplit('-').next().unwrap_or_default();
        !digits.is_empty()
            && digits.chars().all(|c| c.is_ascii_digit())
            && word.starts_with(|c: char| c.is_ascii_uppercase())
            && word.contains('-')
    };
    let headings = text.lines().filter_map(|line| line.strip_prefix("### "));
    let ids = headings.filter_map(|heading| heading.split_whitespace().next().filter(is_id));
    Ok(ids.map(str::to_string).collect())
}

fn list_lines(text: &str) -> Vec<String> {
    let lines = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'));
    lines.map(str::to_string).collect()
}

/// `temper-v2 ids [SPEC.md]`: prints the ID list, to regenerate `promises/ids.txt`.
pub fn ids_cmd(args: &[String]) -> Result<bool> {
    let path = args.first().map_or_else(spec_path, PathBuf::from);
    for id in spec_ids(&path)? {
        println!("{id}");
    }
    Ok(true)
}

// ---- ledger-check: the tree's lists agree with each other and with SPEC ----

pub fn check_cmd() -> Result<bool> {
    let root = repo_root()?;
    let tree = Tree::Work;
    let mut broken = Vec::new();
    let ids = list_lines(&tree.read(&root, "promises/ids.txt").unwrap_or_default());
    if ids != spec_ids(&spec_path())? {
        broken.push("promises/ids.txt differs from SPEC's headings: regenerate it with temper-v2 ids".to_string());
    }
    let known: BTreeSet<&str> = ids.iter().map(String::as_str).collect();
    for id in list_lines(&tree.read(&root, "promises/must-have.txt").unwrap_or_default()) {
        if !known.contains(id.as_str()) {
            broken.push(format!("promises/must-have.txt: {id} is not a SPEC ID"));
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
        // A dst check is a scenario, which `dst` holds to its list. Anything else is a script.
        let is_script = is_executable(&root.join("checks").join(&decl.check));
        if decl.route == "dst" && is_script {
            broken.push(format!("{at}: a dst check must be a scenario, not a script"));
        }
        if decl.route != "dst" && !is_script {
            broken.push(format!("{at}: no executable checks/{} runs it", decl.check));
        }
    }

    for plant in plant::load(&root, &tree) {
        let at = format!("plants/{}/{}", plant.id, plant.name);
        if !known.contains(plant.id.as_str()) {
            broken.push(format!("{at}: {} is not a SPEC ID", plant.id));
        }
        let covering = |d: &Decl| d.check == plant.check && d.ids.contains(&plant.id);
        if !decls.iter().any(covering) {
            broken.push(format!("{at}: its check {:?} does not cover {}", plant.check, plant.id));
        }
    }

    for line in red_lines(&root, &tree) {
        if parse_red(&line).is_none() {
            broken.push(format!("a RED.md line needs scenario=, seed= and commit=: {line}"));
        }
    }

    for dir in ["crates", "tools"] {
        for path in rust_files(&root.join(dir)) {
            let tokens = scan(&fs::read_to_string(&path).unwrap_or_default()).tokens;
            if declares_unit_test(&tokens) {
                let shown = path.strip_prefix(&root).unwrap_or(&path).display().to_string();
                broken.push(format!("{shown}: a unit test names no ID and does not land"));
            }
        }
    }

    for line in &broken {
        println!("ledger-check: {line}");
    }
    if broken.is_empty() {
        println!("ledger-check: ok ({} IDs, {} covers lines)", ids.len(), decls.len());
    }
    Ok(broken.is_empty())
}

/// `#[test]`, `#[cfg(test)]` or `#[some::test]`.
fn declares_unit_test(tokens: &[String]) -> bool {
    let word = |i: usize| tokens.get(i).map_or("", String::as_str);
    (0..tokens.len()).any(|i| word(i) == "#" && word(i + 1) == "[" && (word(i + 2) == "test" || word(i + 4) == "test"))
}

// ---- status ----

pub struct Ledger {
    rows: Vec<Row>,
    must_have: (usize, usize),
    apps: (usize, usize, usize),
    all: (usize, usize),
}

struct Row {
    id: String,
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
    records: HashMap<String, Record>,
    dst: HashMap<String, Vec<DstLine>>,
    plants: HashMap<String, Vec<PlantLine>>,
    /// Every commit `land` rebased, and what it became.
    rebased: Vec<(String, String)>,
    reds: Vec<Red>,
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
        let mut plants = HashMap::new();
        for commit in &commits {
            let path = state.join("plants").join(commit);
            if path.is_file() {
                plants.insert(commit.clone(), read_lines(&path, PlantLine::parse));
            }
        }
        let mut records = HashMap::new();
        for record in all_records(state) {
            records.insert(record.commit.clone(), record);
        }
        Ok(OnMain {
            root: root.to_path_buf(),
            commits,
            records,
            dst,
            plants,
            rebased: read_lines(&state.join("rebased"), |line| {
                let (old, new) = line.split_once(' ')?;
                Some((old.to_string(), new.to_string()))
            }),
            reds: red_lines(root, &at_main)
                .iter()
                .filter_map(|line| parse_red(line))
                .map(|red| red.with_full_commit(root))
                .collect(),
            seeds_needed: at_main
                .read(root, "checks/dst-seeds")
                .and_then(|text| text.trim().parse().ok())
                .unwrap_or(u64::MAX),
        })
    }

    fn tip_record(&self) -> Option<&Record> {
        self.commits.iter().find_map(|commit| self.records.get(commit))
    }

    /// A script counts only if main's latest record shows it passed.
    fn script(&self, decl: &Decl) -> Covering {
        let passed = |record: &Record| record.checks.iter().any(|c| c.0 == decl.check && c.1);
        let ran = self.tip_record().is_some_and(passed);
        let last_pass = self.commits.iter().find(|c| self.records.get(*c).is_some_and(passed));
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

    /// A scenario counts if main's latest simulator results show it passing on the set number of
    /// seeds, each run twice, after the simulator was seen failing it on an assertion at a commit
    /// before its green one.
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
        let latest_run = self.commits.iter().find(|c| self.dst.contains_key(*c));
        let ran = latest_run.is_some_and(|c| passed_at(&c));
        let twice = latest_run.map_or(Vec::new(), lines_at);
        let seeds = twice.iter().filter(|l| l.twice).map(|l| l.seeds).max();
        let green = self.commits.iter().rev().find(passed_at);
        let red = green.and_then(|green| {
            let reds = self.reds.iter().filter(|r| r.scenario == name && self.seen_failing(r));
            reds.map(|r| r.commit.clone())
                .find(|commit| self.came_before(commit, green))
        });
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

    /// A `RED.md` line alone is only text: the simulator must have failed this seed at this commit.
    fn seen_failing(&self, red: &Red) -> bool {
        let lines = self.dst.get(&red.commit).into_iter().flatten();
        lines
            .filter(|l| l.scenario == red.scenario)
            .any(|l| l.assertion.contains(&red.seed))
    }

    /// Is this commit, or what `land` rebased it into, an ancestor of green?
    fn came_before(&self, commit: &str, green: &str) -> bool {
        let rebased = self
            .rebased
            .iter()
            .filter(|(old, _)| old == commit)
            .map(|(_, new)| new.as_str());
        let mut forms = std::iter::once(commit).chain(rebased);
        forms.any(|form| form != green && is_ancestor(&self.root, form, green))
    }

    /// The newest verdict for a plant at any commit on main, by the check its header names now.
    fn plant(&self, plant: &plant::Plant) -> PlantState {
        let key = format!("{}/{}", plant.id, plant.name);
        let found = self.commits.iter().find_map(|commit| {
            let lines = self.plants.get(commit)?;
            lines
                .iter()
                .rev()
                .find(|l| l.key == key && l.check == plant.check)
                .map(|l| (l, commit))
        });
        PlantState {
            name: plant.name.clone(),
            check: plant.check.clone(),
            verdict: found.map_or("not run".to_string(), |(line, _)| line.verdict.clone()),
            commit: found.map(|(_, commit)| commit.clone()),
        }
    }
}

pub fn compute(root: &Path, state: &Path, main: &str) -> Result<Ledger> {
    let empty = Ledger {
        rows: Vec::new(),
        must_have: (0, 0),
        apps: (0, 0, 0),
        all: (0, 0),
    };
    if main.is_empty() {
        return Ok(empty);
    }
    let tree = Tree::At(main.to_string());
    let Some(ids) = tree.read(root, "promises/ids.txt") else {
        return Ok(empty);
    };
    let must_have = list_lines(&tree.read(root, "promises/must-have.txt").unwrap_or_default());
    let on_main = OnMain::load(root, state, main)?;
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
        // Met: a check that counts, and every planted bug caught by a check that counts.
        let caught = |p: &PlantState| p.verdict == "caught" && checks.iter().any(|c| c.counts && c.name == p.check);
        let met = checks.iter().any(|c| c.counts) && !plants.is_empty() && plants.iter().all(caught);
        rows.push(Row {
            must_have: must_have.contains(&id),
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
            .tip_record()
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
        println!("rows with a check or a plant:");
        for row in self
            .rows
            .iter()
            .filter(|r| !r.checks.is_empty() || !r.plants.is_empty())
        {
            println!("  {} {}", row.id, if row.met { "met" } else { "not met" });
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
                    "{{\"id\":{},\"must_have\":{},\"met\":{},\"checks\":[{}],\"plants\":[{}]}}",
                    quote(&row.id),
                    row.must_have,
                    row.met,
                    checks.join(","),
                    plants.join(",")
                )
            })
            .collect();
        format!(
            "\"numbers\":{{\"must_have\":{{\"met\":{must_met},\"of\":{must_of}}},\"apps\":{{\"admitted\":{admitted},\"parity\":{parity},\"of\":{apps}}},\"all\":{{\"met\":{met},\"of\":{all}}}}},\"rows\":[{}]",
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
