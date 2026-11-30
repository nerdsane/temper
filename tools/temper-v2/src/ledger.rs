use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use crate::dst::{self, DstLine, twice_first_in};
use crate::json::quote;
use crate::plant::{self, PlantLine};
use crate::push;
use crate::scenario_code::{self, scenario_code};
use crate::source::{attributes, is_plain_name, scan, source_files};
use crate::structure;
use crate::{
    Record, Result, all_records, cargo, check_scripts, git, git_opt, git_paths, git_raw, is_ancestor, is_executable,
    kept, repo_root, stale_by, starts_otherwise, state_dir, write_part,
};

pub const ROUTES: [&str; 6] = ["proven", "runtime", "dst", "qa", "structure", "budget"];
const DECLARED_IN: [&str; 2] = ["checks", "scenarios"];
/// SPEC.md and DECISIONS.md at the root are the one canonical copy (Rita, 29 Nov 2026, on decision 218 (a)): SPEC shows
/// a covers line to say how one is written, as docs/VERIFICATION.md does, and its text is not reworded for this rule.
const MAY_MENTION_COVERS: [&str; 9] = [
    ".",
    ":(exclude)checks",
    ":(exclude)scenarios",
    ":(exclude)plants",
    ":(exclude)tools",
    ":(exclude)AGENTS.md",
    ":(exclude)docs/VERIFICATION.md",
    ":(exclude)SPEC.md",
    ":(exclude)DECISIONS.md",
];
const CODE: [&str; 2] = ["crates", "vendor"];
const SCENARIO_CRATE: &str = "crates/temper-scenarios/";
const SCENARIO_MAIN: &str = "crates/temper-scenarios/src/main.rs";
const SCENARIO_BINARY: &str = "temper-scenarios";
const COVERS_LINE: &str = r"(^|[^A-Za-z0-9_])covers[[:space:]]*=[[:space:]]*\[";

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

pub struct Decl {
    pub file: String,
    pub check: String,
    pub route: String,
    pub ids: Vec<String>,
    pub invariant: Option<String>,
    pub owner: Option<String>,
}

pub const SUITE: &str = "scenarios/suite/";

pub fn suite_scenarios(root: &Path, tree: &Tree) -> Vec<String> {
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
    fn with_full_commit(mut self, root: &Path) -> Red {
        let commit = format!("{}^{{commit}}", self.commit);
        if let Some(full) = git_opt(root, &["rev-parse", "--verify", "--quiet", &commit]) {
            self.commit = full;
        }
        self
    }
}

/// The rule of red, at the push (focus, t-v2-red-rule-at-push): a scenario outside the suite claims only by its own
/// red, a `RED.md` line or a plant (docs/VERIFICATION.md, "Red before green"), and a `RED.md` line counts only while
/// the scenario's code in its file (`scenario_code`: its function and what of that file it reaches) is what it was at
/// the red's commit (`red_before`). A scenario whose every `RED.md` line names a commit where its code was other than
/// it is now, or where its file was not, and that no plant at the tip
/// stands against, has a row that stays unmet whatever its seeds say, which until now nothing said. Each is a broken
/// rule here, naming the file, the reds' commits and the tip, so the change that moved the file records the red again
/// at a commit where the file is what it is now, or adds a plant that turns it red. A scenario none of whose IDs is
/// SPEC's by dst (`promises/routes.txt`) claims nothing whatever its red, so it is not named. What the rest of the rule
/// needs, the files it reaches the same up to its green and the plant caught, takes the ledger's results, so only the
/// ledger judges that half.
fn reds_that_count_for_nothing(root: &Path, tree: &Tree, decls: &[Decl]) -> Vec<String> {
    let mut reds: HashMap<String, Vec<Red>> = HashMap::new();
    for red in red_lines(root, tree).iter().filter_map(|line| parse_red(line)) {
        reds.entry(red.scenario.clone())
            .or_default()
            .push(red.with_full_commit(root));
    }
    let tip = git_opt(root, &["rev-parse", "--short=10", "HEAD"]).unwrap_or_else(|| "HEAD".to_string());
    let planted: BTreeSet<String> = plant::load(root, tree)
        .into_iter()
        .filter(|p| p.invariant.is_none())
        .map(|p| p.check)
        .collect();
    let route_of = routes_in(root, tree);
    let by_dst = |decl: &&Decl| decl.ids.iter().any(|id| route_of.get(id).is_some_and(|r| r == "dst"));
    let claiming: BTreeSet<&str> = decls.iter().filter(by_dst).map(|decl| decl.check.as_str()).collect();
    let mut judged = BTreeSet::new();
    let mut broken = Vec::new();
    for decl in decls
        .iter()
        .filter(|decl| decl.route == "dst" && !decl.file.starts_with(SUITE))
    {
        let Some(of_it) = reds.get(&decl.check) else {
            continue;
        };
        if !judged.insert(decl.check.clone())
            || planted.contains(&decl.check)
            || !claiming.contains(decl.check.as_str())
        {
            continue;
        }
        let code = |text: Option<String>| text.map(|text| scenario_code(&text, &decl.check));
        let now = code(tree.read(root, &decl.file));
        let as_it_is = |red: &Red| {
            let then = code(Tree::At(red.commit.clone()).read(root, &decl.file));
            then.is_some() && then == now
        };
        if of_it.iter().any(as_it_is) {
            continue;
        }
        let commits: Vec<&str> = of_it
            .iter()
            .map(|red| &red.commit[..red.commit.len().min(10)])
            .collect();
        broken.push(format!(
            "{}: no red of {} counts: its code at the tip, {tip}, the function and what of its file it reaches, is not \
             what it was at any red's commit ({}), so its row stays unmet; record its red again at a commit where {} \
             holds the tip's code of it, or add a plant that turns it red",
            decl.file,
            decl.check,
            commits.join(", "),
            decl.file
        ));
    }
    broken
}

fn red_lines(root: &Path, tree: &Tree) -> Vec<String> {
    let files = tree.grep(root, "scenario=", &[":(glob)**/RED.md"]);
    let texts = files.iter().filter_map(|f| tree.read(root, f));
    let lines = texts.flat_map(|t| t.lines().map(str::to_string).collect::<Vec<_>>());
    lines.filter(|l| l.contains("scenario=")).collect()
}

pub fn red_seeds(root: &Path) -> Vec<(String, u64)> {
    let lines = red_lines(root, &Tree::Work);
    let reds = lines.iter().filter_map(|line| parse_red(line));
    reds.map(|red| (red.scenario, red.seed)).collect()
}

fn spec_path() -> Result<PathBuf> {
    env::var_os("TEMPER_V2_SPEC")
        .map(PathBuf::from)
        .ok_or_else(|| "TEMPER_V2_SPEC does not say where SPEC.md is".to_string())
}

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

fn routes_in(root: &Path, tree: &Tree) -> HashMap<String, String> {
    let mut lines = list_lines(&tree.read(root, "promises/routes.txt").unwrap_or_default());
    lines.extend(list_lines(&tree.read(root, "promises/extra.txt").unwrap_or_default()));
    let pairs = lines.iter().filter_map(|l| l.split_once(' '));
    pairs.map(|(id, route)| (id.to_string(), route.to_string())).collect()
}

fn extra_ids(root: &Path, tree: &Tree) -> Vec<String> {
    let lines = list_lines(&tree.read(root, "promises/extra.txt").unwrap_or_default());
    let ids = lines.iter().map(|l| l.split(' ').next().unwrap_or_default());
    ids.map(str::to_string).collect()
}

fn held_rows(root: &Path, tree: &Tree) -> HashMap<String, String> {
    let lines = list_lines(&tree.read(root, "promises/held.txt").unwrap_or_default());
    let pairs = lines.iter().map(|l| l.split_once(' ').unwrap_or((l, "")));
    pairs.map(|(id, why)| (id.to_string(), why.to_string())).collect()
}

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
            if decl.file != format!("checks/{}", decl.check) {
                broken.push(format!("{at}: a script's covers line names the script itself"));
            }
            if decl.route == "dst" {
                broken.push(format!("{at}: a dst check must be a scenario, not a script"));
            }
            if decl.route == "qa" {
                broken.push(format!(
                    "{at}: qa is agents using a live v2 as users (SPEC section 0), and a script is not: name the route \
                     it runs"
                ));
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
        // No script is qa (above), so a qa row's plant stands against the script that covers its ID by the route it
        // runs: it shows that script can fail, and the row still has no check by its route to meet it.
        let by_route = |d: &Decl| Some(&d.route) == route || route.is_some_and(|r| r == "qa");
        let covering = |d: &Decl| {
            d.check == plant.check && d.invariant == plant.invariant && d.ids.contains(&plant.id) && by_route(d)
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
    broken.extend(reds_that_count_for_nothing(&root, &tree, &decls));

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
    for test in structure::compiled_unit_tests(&root)? {
        broken.push(format!("a unit test names no ID and does not land: {test}"));
    }
    let red_cases = red_cases()?;
    broken.extend(red_cases.broken.iter().cloned());
    let (answer_cases, broken_answers) = answer_cases()?;
    broken.extend(broken_answers);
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
    let (kept_cases, broken_kept) = kept::cases();
    broken.extend(broken_kept);
    broken.extend(findings_numbered_twice(&tree.read(&root, FINDINGS).unwrap_or_default()));
    let (number_cases, broken_numbers) = finding_number_cases();
    broken.extend(broken_numbers);
    let (code_cases, broken_code) = scenario_code::cases();
    broken.extend(broken_code);

    for line in &broken {
        println!("ledger-check: {line}");
    }
    if broken.is_empty() {
        println!(
            "ledger-check: ok ({} IDs, {} covers lines, {} cases of the rules of red, {answer_cases} of how answers \
             count, {sample_cases} of a sample, {suite_cases} of the suite's invariants, {plant_cases} of the plant \
             runner's, {invariant_cases} of dst's lists, {list_cases} of push's lists, {approval_cases} of push's \
             approvals, {touched_cases} of check's touched-by, {kept_cases} of a kept pass's key, {number_cases} of \
             the findings' numbers, {code_cases} of a scenario's code)",
            ids.len(),
            decls.len(),
            red_cases.ran
        );
    }
    Ok(broken.is_empty())
}

const FINDINGS: &str = "docs/DST-FINDINGS.md";

/// Two workers who each take the next number at once give two findings one number, and a reference to it then names
/// either. Every `## <number>` heading of the findings is a number taken; each is taken once.
fn findings_numbered_twice(text: &str) -> Vec<String> {
    let mut first: HashMap<&str, usize> = HashMap::new();
    let mut broken = Vec::new();
    for (at, line) in text.lines().enumerate() {
        let Some(rest) = line.strip_prefix("## ") else { continue };
        let number = &rest[..rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len()];
        if number.is_empty() {
            continue;
        }
        let earlier = *first.entry(number).or_insert(at + 1);
        if earlier != at + 1 {
            broken.push(format!(
                "{FINDINGS} has two entries numbered {number} (lines {earlier} and {}): give the later one the next \
                 free number",
                at + 1
            ));
        }
    }
    broken
}

/// The findings' numbers on texts of their own: a clash is told, and headings with no number or distinct numbers are
/// not.
fn finding_number_cases() -> (usize, Vec<String>) {
    let cases: [(&str, usize); 5] = [
        ("## 245. One\n\n## 246. Two\n", 0),
        ("## 246. One\ntext\n## 246. Two\n", 1),
        ("## 246. One\n## 24. Two\n## 2460. Three\n", 0),
        ("## Not sure\n## Not sure\n### 246. One\n## 246. Two\n", 0),
        ("## 246. One\n## 246 Two\n## 246. Three\n", 2),
    ];
    let mut broken = vec![];
    for (text, clashes) in cases {
        let told = findings_numbered_twice(text).len();
        if told != clashes {
            broken.push(format!(
                "the findings' numbers: {text:?} told {told} clashes, and it has {clashes}"
            ));
        }
    }
    (cases.len(), broken)
}

pub fn adds_only_declarations(root: &Path, path: &str, from: &str, to: &str) -> bool {
    let main = path == SCENARIO_MAIN;
    let list = path.ends_with("/mod.rs") && !push::LISTS_THAT_JUDGE.contains(&path);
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
        let above = start.checked_sub(1).and_then(|i| lines.get(i)).copied();
        let below = lines.get(start.saturating_add(count)).copied();
        let among_modules = above.is_some_and(|line| module_named(line).is_some())
            || below.is_some_and(|line| module_named(line).is_some() || line.starts_with("#[path = \""));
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

fn is_a_list(path: &str) -> bool {
    path == SCENARIO_MAIN || path.ends_with("/mod.rs")
}

fn added_run(header: &str) -> Option<(usize, usize)> {
    let later = header.split(' ').nth(1)?.strip_prefix('+')?;
    let (start, count) = later.split_once(',').unwrap_or((later, "1"));
    let (start, count): (usize, usize) = (start.parse().ok()?, count.parse().ok()?);
    Some((start.checked_sub(1)?, count))
}

fn module_named(line: &str) -> Option<&str> {
    let rest = line.strip_prefix("pub mod ").or_else(|| line.strip_prefix("mod "))?;
    let name = rest.strip_suffix(';')?;
    let plain = !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    plain.then_some(name)
}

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

fn is_a_unit(path: &str) -> bool {
    let folder = path
        .strip_prefix("../../../scenarios/")
        .and_then(|rest| rest.strip_suffix("/mod.rs"));
    folder.is_some_and(|folder| folder.split('/').count() <= 2 && folder.split('/').all(is_plain_name))
}

fn stays_in_its_folder(path: &str) -> bool {
    path.strip_suffix(".rs")
        .is_some_and(|path| path.split('/').all(is_plain_name))
}

fn chained(line: &str) -> Option<&str> {
    line.trim()
        .strip_prefix(".chain(")
        .and_then(|rest| rest.strip_suffix("::SCENARIOS)"))
}

fn chains_a_list(line: &str) -> bool {
    chained(line).is_some()
}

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

const OWN_FILE: &str = "scenarios/area/unit/it.rs";
const OWN_RED: &str = "scenarios/area/unit/RED.md";
const OWN_LIST: &str = "scenarios/area/unit/mod.rs";
const OWN_README: &str = "scenarios/area/unit/README.md";
const OWN_MANIFEST: &str = "scenarios/area/unit/Cargo.toml";
const OWN_NEIGHBOUR: &str = "scenarios/area/unit/neighbour.rs";
const SHARED: &str = "scenarios/area/unit/shared.rs";
const NAMED_LIKE_A_LIST: &str = "scenarios/area/unit/listmod.rs";
const NAMED_LIKE_MAIN: &str = "scenarios/area/unit/domain.rs";
const CRATE_MANIFEST: &str = "crates/temper-scenarios/Cargo.toml";
const CRATE_HELPER: &str = "crates/temper-scenarios/src/helper.rs";
const FRESH: &str = "crates/temper-scenarios/src/fresh.rs";
const OTHER_README: &str = "scenarios/area/other/README.md";
const OTHER_LIST: &str = "scenarios/area/other/mod.rs";
const OTHER_MANIFEST: &str = "scenarios/area/other/Cargo.toml";
const OTHER_SCENARIO: &str = "scenarios/area/other/another.rs";
const OTHER_RUST: &str = "scenarios/area/other/helper.rs";
const USED_RUST: &str = "scenarios/area/used/helper.rs";
const USED_LIST: &str = "scenarios/area/used/mod.rs";
const JUDGING_LIST: &str = "scenarios/suite/mod.rs";
const DEEPER_RUST: &str = "scenarios/area/deeper/helper.rs";
const CODE_FILE: &str = "crates/code/src/lib.rs";
const EDITED: &str = "fn scenario() { edited(); }\n";
/// The scenario `it` in its own file, with a helper it calls and a sibling it does not.
const WITH_IT: &str = "fn helper() { thing(); }\npub fn it() { helper(); }\npub fn sibling() { other(); }\n";
/// Edits of `WITH_IT` after its red, each (what, (from, to)) and whether its red still counts.
const OWN_CODE_EDITS: [(&str, (&str, &str), bool); 4] = [
    (
        "a sibling scenario in its file changes",
        ("other();", "other(1);"),
        true,
    ),
    (
        "a function is added to its file",
        ("pub fn sibling", "fn added() {}\npub fn sibling"),
        true,
    ),
    (
        "its own function's body changes",
        ("pub fn it() { helper(); }", "pub fn it() { helper(); helper(); }"),
        false,
    ),
    (
        "a helper of its file it calls changes",
        ("thing();", "thing(1);"),
        false,
    ),
];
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

struct RedCases {
    history: History,
    made: usize,
    ran: usize,
    broken: Vec<String>,
    covering: Option<Covering>,
}

impl Drop for RedCases {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.history.root).ok();
    }
}

impl RedCases {
    fn new(name: &str) -> Result<RedCases> {
        let root = env::temp_dir().join(format!("temper-v2-{name}-{}", std::process::id()));
        fs::remove_dir_all(&root).ok();
        fs::create_dir_all(&root).map_err(|e| e.to_string())?;
        git(&root, &["init", "--quiet"])?;
        Ok(RedCases {
            history: History {
                root,
                commits: Vec::new(),
                line: Vec::new(),
                records: HashMap::new(),
                dst: HashMap::new(),
                plants: HashMap::new(),
                seeds_needed: 1,
                twice_first: None,
                stale: RefCell::new(HashMap::new()),
                tip_plants: RefCell::new(None),
                codes: RefCell::new(HashMap::new()),
            },
            made: 0,
            ran: 0,
            broken: Vec::new(),
            covering: None,
        })
    }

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

    fn ran_at(&mut self, commit: &str, failed: bool) {
        let assertion = if failed { "1" } else { "" };
        let line = format!("scenario=it first=1 seeds=1 also= twice=true assertion={assertion} fresh=true");
        let lines = self.history.dst.entry(commit.to_string()).or_default();
        lines.extend(DstLine::parse(&line));
    }

    fn says_red(&mut self, commit: &str) -> Result<()> {
        let path = self.history.root.join(OWN_RED);
        let before = fs::read_to_string(path).unwrap_or_default();
        let text = format!("{before}scenario=it seed=1 commit={commit} assertion=it failed\n");
        self.commit(&[(OWN_RED, &text)]).map(|_| ())
    }

    fn red(&mut self, files: &[(&str, &str)]) -> Result<String> {
        let failed = self.commit(files)?;
        self.ran_at(&failed, true);
        self.says_red(&failed)?;
        Ok(failed)
    }

    fn builds(&mut self) -> Result<String> {
        let text = format!("pub fn code() {{ built_at({}); }}\n", self.made);
        let green = self.commit(&[(CODE_FILE, &text)])?;
        self.ran_at(&green, false);
        Ok(green)
    }

    fn passes(&mut self, files: &[(&str, &str)]) -> Result<String> {
        let green = self.commit(files)?;
        self.ran_at(&green, false);
        Ok(green)
    }

    fn at_tip(&mut self) -> Result<()> {
        let root = &self.history.root;
        let tip = git(root, &["rev-parse", "HEAD"])?;
        let commits = git(root, &["rev-list", &tip])?;
        self.history.commits = commits.lines().map(str::to_string).collect();
        let line = git(root, &["rev-list", "--first-parent", &tip])?;
        self.history.line = line.lines().map(str::to_string).collect();
        self.ran = self.ran.saturating_add(1);
        Ok(())
    }

    fn scenario_at_tip(&mut self) -> Result<Covering> {
        self.at_tip()?;
        let decl = Decl {
            file: OWN_FILE.to_string(),
            check: "it".to_string(),
            route: "dst".to_string(),
            ids: Vec::new(),
            invariant: None,
            owner: None,
        };
        Ok(self.history.scenario(&decl))
    }

    fn expect(&mut self, what: &str, counts: bool) -> Result<()> {
        let covering = self.scenario_at_tip()?;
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

    fn answered(&mut self, commit: &str, check: &str, ok: bool) {
        let time = self.history.records.values().map(Vec::len).sum::<usize>();
        let records = self.history.records.entry(commit.to_string()).or_default();
        records.push(Record {
            commit: commit.to_string(),
            time: u64::try_from(time).unwrap_or(u64::MAX),
            ok,
            checks: vec![(check.to_string(), ok, 0.0)],
        });
    }

    fn seeds_ran(&mut self, commit: &str, seeds: &str) {
        let line = format!("scenario=it first=1 {seeds}");
        let lines = self.history.dst.entry(commit.to_string()).or_default();
        lines.extend(DstLine::parse(&line));
    }

    fn verdict(&mut self, commit: &str, verdict: &str) {
        self.verdict_of(commit, "49-reads", verdict);
    }

    /// What the push rule (`reds_that_count_for_nothing`) names at the tip, of the scenario `it` in its own file and
    /// `another` beside it, each covering an ID routed by dst: whether it names each, as `wanted` says it must.
    fn expect_named(&mut self, what: &str, wanted: (bool, bool)) -> Result<()> {
        self.at_tip()?;
        let decl = |file: &str, check: &str| Decl {
            file: file.to_string(),
            check: check.to_string(),
            route: "dst".to_string(),
            ids: vec!["S-X-01".to_string()],
            invariant: None,
            owner: None,
        };
        let decls = [decl(OWN_FILE, "it"), decl(OTHER_SCENARIO, "another")];
        let broken = reds_that_count_for_nothing(&self.history.root, &Tree::Work, &decls);
        let names = |check: &str| {
            broken
                .iter()
                .any(|line| line.contains(&format!("no red of {check} counts")))
        };
        for (check, named, wanted) in [("it", names("it"), wanted.0), ("another", names("another"), wanted.1)] {
            if named != wanted {
                let verdict = if wanted {
                    "must be named, and was not"
                } else {
                    "must not be named, and was"
                };
                self.broken
                    .push(format!("the push rule: when {what}, {check} {verdict}"));
            }
        }
        Ok(())
    }

    fn verdict_of(&mut self, commit: &str, check: &str, verdict: &str) {
        let lines = self.history.plants.entry(commit.to_string()).or_default();
        lines.extend(PlantLine::parse(&format!("S-X-01/a-bug {check} {verdict} 0 0")));
    }

    fn expect_answer(&mut self, what: &str, (counts, stale): (bool, bool), wanted: (bool, bool)) {
        if (counts, stale) != wanted {
            self.broken.push(format!(
                "how answers count: when {what}, it counts: {counts}, and is stale: {stale}; it must be {wanted:?}"
            ));
        }
    }

    fn expect_check(&mut self, what: &str, name: &str, counts: bool, stale: bool) -> Result<()> {
        self.at_tip()?;
        let decl = Decl {
            file: format!("checks/{name}"),
            check: name.to_string(),
            route: "structure".to_string(),
            ids: Vec::new(),
            invariant: None,
            owner: None,
        };
        let covering = self.history.script(&decl);
        self.expect_answer(what, (covering.counts, covering.stale), (counts, stale));
        Ok(())
    }

    fn expect_scenario(&mut self, what: &str, counts: bool, stale: bool) -> Result<()> {
        let covering = self.scenario_at_tip()?;
        self.expect_answer(what, (covering.counts, covering.stale), (counts, stale));
        Ok(())
    }

    /// A suite invariant of the scenario `it`, as its covers line declares one, counts as the rules say.
    fn expect_invariant(&mut self, what: &str, counts: bool) -> Result<()> {
        self.at_tip()?;
        let decl = Decl {
            file: OWN_FILE.to_string(),
            check: "it".to_string(),
            route: "dst".to_string(),
            ids: vec!["S-X-01".to_string()],
            invariant: Some("it_judges".to_string()),
            owner: Some("t2".to_string()),
        };
        let covering = self.history.scenario(&decl);
        self.expect_answer(what, (covering.counts, covering.stale), (counts, false));
        Ok(())
    }

    fn expect_plant(&mut self, what: &str, caught: bool, stale: bool) -> Result<()> {
        self.expect_plant_of(what, Some("its line"), (caught, stale))
    }

    fn expect_plant_of(&mut self, what: &str, line: Option<&str>, (caught, stale): (bool, bool)) -> Result<()> {
        self.at_tip()?;
        let plant = plant::Plant {
            id: "S-X-01".to_string(),
            name: "a-bug".to_string(),
            file: "plants/S-X-01/a-bug.patch".to_string(),
            check: "49-reads".to_string(),
            invariant: None,
            line: line.map(str::to_string),
            by: None,
            seeds: None,
        };
        let found = self.history.plant(&plant);
        self.expect_answer(what, (found.caught(), found.stale), (caught, stale));
        Ok(())
    }
}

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

const READ: &str = "docs/read.md";
const DST_RS: &str = "tools/temper-v2/src/dst.rs";
const UNREAD: &str = "docs/unread.md";
const READS_ONE: &str = "#!/bin/sh\n# reads = [\"docs/read.md\"]\ntest -f docs/read.md\n";
const NO_READS: &str = "#!/bin/sh\ntrue\n";
const STARTED: &str = "pub(crate) const RUNNER: &str = \"1\";\npub(crate) const INHERITED: [&str; 0] = [];\n";
const ANSWER_TREE: [(&str, &str); 7] = [
    ("tools/temper-v2/src/main.rs", STARTED),
    ("checks/49-reads", READS_ONE),
    ("checks/49-no-reads", NO_READS),
    ("checks/60-dst", NO_READS),
    ("checks/70-plants", NO_READS),
    (READ, WORDS),
    (UNREAD, WORDS),
];

/// On a small history of its own: a newer answer replaces an older one, and an older pass counts only while nothing it
/// reads has changed since.
fn answer_cases() -> Result<(usize, Vec<String>)> {
    let mut cases = RedCases::new("answer-cases")?;
    cases.red(&FIRST_TREE)?;
    cases.commit(&ANSWER_TREE)?;
    let base = cases.builds()?;
    cases.answered(&base, "49-reads", true);
    cases.answered(&base, "49-no-reads", true);
    cases.verdict(&base, "caught");
    cases.expect_check("a check passed at main's tip", "49-reads", true, false)?;
    cases.expect_scenario("a scenario passed at main's tip", true, false)?;
    cases.expect_plant("a plant was caught at main's tip", true, false)?;
    cases.expect_plant_of("a record says caught of a plant with no line", None, (false, false))?;

    let unread = cases.commit(&[(UNREAD, EDITED)])?;
    cases.expect_check("nothing a check reads changed since its pass", "49-reads", true, false)?;
    cases.expect_scenario("nothing the scenarios are built from changed since a pass", true, false)?;
    cases.expect_check(
        "a check with no reads line passed before a change",
        "49-no-reads",
        false,
        true,
    )?;
    cases.expect_plant(
        "anything changed since a catch, and 70-plants has no reads line",
        false,
        true,
    )?;
    cases.answered(&unread, "49-reads", false);
    cases.ran_at(&unread, true);
    cases.verdict(&unread, "missed");
    cases.expect_check("a newer red replaces an older pass", "49-reads", false, false)?;
    cases.expect_scenario("a scenario's newer red replaces an older pass", false, false)?;
    cases.expect_plant("a newer miss replaces an older catch", false, false)?;
    let fixed = cases.commit(&[(UNREAD, EDITED_AGAIN)])?;
    cases.answered(&fixed, "49-reads", true);
    cases.expect_check("a newer pass replaces an older red", "49-reads", true, false)?;
    cases.answered(&fixed, "49-reads", false);
    cases.expect_check(
        "a newer record at one commit replaces an older one",
        "49-reads",
        false,
        false,
    )?;

    let started = STARTED.replace("\"1\"", "\"2\"");
    let check_edited = READS_ONE.replace("-f", "-s");
    let since = [
        ("what a check reads changed since its pass", READ, EDITED),
        (
            "the check itself changed since its pass",
            "checks/49-reads",
            check_edited.as_str(),
        ),
        (
            "how a check is started changed since its pass",
            "tools/temper-v2/src/main.rs",
            started.as_str(),
        ),
    ];
    for (what, path, text) in since {
        cases.back_to(&base)?;
        cases.commit(&[(path, text)])?;
        cases.expect_check(what, "49-reads", false, true)?;
    }
    for (what, path, text) in [
        (
            "what the scenarios are built from changed since a pass",
            CODE_FILE,
            EDITED,
        ),
        ("checks/60-dst changed since a pass", "checks/60-dst", WORDS),
        ("the tool 60-dst runs changed since a pass", DST_RS, WORDS),
    ] {
        cases.back_to(&base)?;
        cases.commit(&[(path, text)])?;
        cases.expect_scenario(what, false, true)?;
    }

    let reads_unread = READS_ONE.replace(READ, UNREAD);
    for (what, path, counts) in [
        ("the tip's reads line names the change, the file not", READ, false),
        ("the file's reads line names the change, the tip not", UNREAD, true),
    ] {
        cases.back_to(&base)?;
        cases.commit(&[(path, EDITED)])?;
        let script = cases.history.root.join("checks/49-reads");
        fs::write(script, &reads_unread).map_err(|e| e.to_string())?;
        cases.expect_check(what, "49-reads", counts, !counts)?;
    }

    cases.back_to(&base)?;
    let further = cases.commit(&[(UNREAD, "further\n")])?;
    cases.seeds_ran(&further, "seeds=200 also= twice=true assertion=150 fresh=true");
    let few = cases.commit(&[(UNREAD, "few\n")])?;
    cases.seeds_ran(&few, "seeds=3 also= twice=true fresh=true");
    cases.expect_scenario("a 3-seed pass ran none of an older red's seeds", false, false)?;
    let again = cases.commit(&[(UNREAD, "again\n")])?;
    cases.seeds_ran(&again, "seeds=3 also=150 twice=true fresh=true");
    cases.expect_scenario("that further seed passes at a newer commit", true, false)?;

    // A suite invariant's seeds count for its covers only where it said it judged one or more events.
    for (what, judged, counts) in [
        (
            "a suite invariant judged on each of its seeds",
            " judged=it_judges:1,2,3",
            true,
        ),
        ("a suite invariant judged on one of them", " judged=it_judges:2", true),
        (
            "a suite invariant judged nothing on its seeds",
            " judged=it_judges:",
            false,
        ),
        ("a suite invariant said nothing of what it judged", "", false),
        (
            "only another invariant judged on its seeds",
            " judged=another:1,2,3",
            false,
        ),
        (
            "a suite invariant judged only on a seed not its line's own",
            " judged=it_judges:7",
            false,
        ),
        (
            "a suite invariant judged only on a seed that failed",
            " judged=it_judges:2 assertion=2",
            false,
        ),
    ] {
        cases.back_to(&base)?;
        let ran = cases.commit(&[(UNREAD, "judged\n")])?;
        cases.seeds_ran(&ran, &format!("seeds=3 also= twice=true fresh=true{judged}"));
        cases.expect_invariant(what, counts)?;
    }
    // Where 60-dst asks for three seeds, each of the three must be judged on, each once however often it is named.
    let needed = cases.history.seeds_needed;
    cases.history.seeds_needed = 3;
    for (what, judged, counts) in [
        (
            "a suite invariant judged on 1 of 3 seeds needed",
            " judged=it_judges:2",
            false,
        ),
        (
            "a suite invariant judged on 1 of 3 seeds needed, named thrice",
            " judged=it_judges:2,2,2",
            false,
        ),
        (
            "a suite invariant judged on 3 of 3 seeds needed",
            " judged=it_judges:1,2,3",
            true,
        ),
    ] {
        cases.back_to(&base)?;
        let ran = cases.commit(&[(UNREAD, "judged of three\n")])?;
        cases.seeds_ran(&ran, &format!("seeds=3 also= twice=true fresh=true{judged}"));
        cases.expect_invariant(what, counts)?;
    }
    cases.history.seeds_needed = needed;

    cases.history.twice_first = Some(1);
    cases.back_to(&base)?;
    let mismatched = cases.commit(&[(UNREAD, "mismatched\n")])?;
    cases.seeds_ran(&mismatched, "seeds=200 twice=true mismatch=2 fresh=true");
    let once = cases.commit(&[(UNREAD, "once\n")])?;
    cases.seeds_ran(&once, "seeds=3 twice=false repeated=1 twice_on=1 fresh=true");
    cases.expect_scenario("a newer line ran a mismatched seed once", false, false)?;
    let compared = cases.commit(&[(UNREAD, "compared\n")])?;
    cases.seeds_ran(&compared, "seeds=3 twice=false repeated=2 twice_on=1,2 fresh=true");
    cases.expect_scenario("a newer line ran it twice and compared", true, false)?;
    cases.history.twice_first = None;
    for (what, marked) in [("kept from before", " fresh=false"), ("not marked fresh", "")] {
        cases.back_to(&base)?;
        let red = cases.commit(&[(UNREAD, "red\n")])?;
        cases.seeds_ran(&red, "seeds=3 twice=true assertion=2 fresh=true");
        let after = cases.commit(&[(UNREAD, "after\n")])?;
        cases.seeds_ran(&after, &format!("seeds=3 twice=true{marked}"));
        cases.expect_scenario(&format!("a red seed's newer pass is {what}"), false, false)?;
    }

    cases.back_to(&base)?;
    let tracked = "#!/bin/sh\n# reads = [\"tracked:*.qnt\"]\ntrue\n";
    let with_one = cases.commit(&[("checks/49-tracked", tracked), ("models/a.qnt", WORDS)])?;
    cases.answered(&with_one, "49-tracked", true);
    cases.commit(&[("models/b.qnt", WORDS)])?;
    git(&cases.history.root, &["rm", "--cached", "--quiet", "models/b.qnt"])?;
    cases.expect_check("a file the tip's tracked: read adds", "49-tracked", false, true)?;
    let added = cases.history.root.join("models/b.qnt");
    fs::remove_file(added).map_err(|e| e.to_string())?;

    cases.back_to(&base)?;
    let parted = cases.commit(&[(UNREAD, "parted\n")])?;
    let state = state_dir(&cases.history.root)?;
    let part = |commit: &str, check: &str, ok: bool, time: u64| Record {
        commit: commit.to_string(),
        time,
        ok,
        checks: vec![(check.to_string(), ok, 0.0)],
    };
    write_part(&state, &base, &part(&base, "49-reads", true, 1), "only:it")?;
    write_part(&state, &parted, &part(&parted, "49-reads", false, 2), "only:it")?;
    write_part(&state, &parted, &part(&parted, "49-no-reads", true, 3), "only:it")?;
    cases.history.records = records_by_commit(&state);
    cases.expect_check("a later part run at it ran other checks", "49-reads", false, false)?;
    write_part(&state, &parted, &part(&parted, "49-reads", true, 2), "only:it")?;
    cases.history.records = records_by_commit(&state);
    cases.expect_check("a part passes in the second one failed", "49-reads", false, false)?;
    write_part(&state, &parted, &part(&parted, "49-reads", true, 4), "only:it")?;
    cases.history.records = records_by_commit(&state);
    cases.expect_check("a part passes after one failed", "49-reads", true, false)?;
    Ok((cases.ran, cases.broken.clone()))
}

fn red_cases() -> Result<RedCases> {
    let mut cases = RedCases::new("red-cases")?;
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

    cases.back_to(&said_red)?;
    cases.red(&[(SCENARIO_MAIN, &format!("{MAIN}pub use area_used::helper;\n"))])?;
    cases.edits(USED_RUST, Edit::Changes)?;
    cases.builds()?;
    cases.expect("main.rs shares a unit whose Rust changes", false)?;

    cases.back_to(&said_red)?;
    cases.commit(&[("scenarios/area/unit/new.rs", first)])?;
    cases.edits(USED_RUST, Edit::Changes)?;
    cases.builds()?;
    cases.expect("a new file starts to use Rust across folders, which changes", false)?;

    cases.back_to(&said_red)?;
    let link = cases.history.root.join("scenarios/area/unit/linked.rs");
    std::os::unix::fs::symlink("../used/helper.rs", link).map_err(|e| e.to_string())?;
    cases.red(&[])?;
    cases.edits(USED_RUST, Edit::Changes)?;
    cases.builds()?;
    cases.expect("a symlink in its own folder points at Rust that changes", false)?;

    cases.back_to(&said_red)?;
    cases.commit(&[(OWN_FILE, EDITED)])?;
    cases.builds()?;
    cases.expect("the scenario is edited between its red and its first pass", false)?;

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

    // The rule's second form (`History::plant_red`): with no RED.md line, a plant at the tip caught against the
    // scenario at a commit where its code is the tip's is its red; a miss, or a catch on another form of its code, is
    // none.
    cases.back_to(&said_red)?;
    let plant = "check: it\nline: it failed\n\ndiff --git a/x b/x\n";
    cases.commit(&[(OWN_RED, ""), ("plants/S-X-01/a-bug.patch", plant)])?;
    let green = cases.builds()?;
    cases.verdict_of(&green, "it", "missed");
    cases.expect("no RED.md line, and its plant at the tip missed", false)?;
    cases.verdict_of(&green, "it", "caught");
    cases.expect("no RED.md line, and its plant at the tip was caught", true)?;
    cases.passes(&[(OWN_FILE, EDITED)])?;
    cases.expect(
        "no RED.md line, and its plant was caught before its file changed",
        false,
    )?;

    // The push rule (`reds_that_count_for_nothing`): a scenario whose every RED.md line names a commit where its file
    // was other than at the tip is named, and only that one; a file that ends in a newline, unchanged since its red, is
    // not (a read at a commit comes trimmed and the work tree's does not); a plant at the tip against it keeps it
    // unnamed until the plant goes.
    cases.back_to(&said_red)?;
    let other_red = "scenarios/area/other/RED.md";
    let another = cases.commit(&[
        (OTHER_SCENARIO, "fn another() {}\n"),
        ("promises/routes.txt", "S-X-01 dst\n"),
    ])?;
    let line = format!("scenario=another seed=1 commit={another} assertion=it failed\n");
    cases.commit(&[(other_red, &line)])?;
    cases.expect_named(
        "each file, ending in a newline, is what it was at its red",
        (false, false),
    )?;
    cases.passes(&[(OWN_FILE, EDITED)])?;
    cases.expect_named("its file changed after its red", (true, false))?;
    let plant = "check: it\nline: it failed\n\ndiff --git a/x b/x\n";
    cases.commit(&[("plants/S-X-01/a-bug.patch", plant)])?;
    cases.expect_named(
        "its file changed after its red, and a plant at the tip stands against it",
        (false, false),
    )?;
    git(&cases.history.root, &["rm", "--quiet", "plants/S-X-01/a-bug.patch"])?;
    cases.commit(&[])?;
    cases.expect_named(
        "its file changed after its red, and its plant was deleted",
        (true, false),
    )?;

    // A scenario is judged by its code in its file (`scenario_code`, W-ledger-file-granularity), not the whole file:
    // with `fn it` in it, a change to a sibling scenario keeps its red counting and unnamed by the push rule, and a
    // change to its own body, or to a helper of its file it calls, voids its red as a change to the file did.
    for (what, edit, counts) in OWN_CODE_EDITS {
        cases.back_to(&said_red)?;
        cases.commit(&[("promises/routes.txt", "S-X-01 dst\n")])?;
        cases.red(&[(OWN_FILE, WITH_IT)])?;
        cases.builds()?;
        cases.expect("its function is in its file and nothing changes", true)?;
        cases.passes(&[(OWN_FILE, &WITH_IT.replacen(edit.0, edit.1, 1))])?;
        cases.expect(what, counts)?;
        cases.expect_named(what, (!counts, false))?;
    }

    cases.history.seeds_needed = 200;
    for (what, asked, ran, counts, twice_only_on) in SAMPLE_AT_GREEN {
        cases.back_to(&said_red)?;
        let green = cases.commit(&[(CODE_FILE, &format!("pub fn code() {{ sampled({}); }}\n", cases.made))])?;
        let line = format!("scenario=it first=1 {ran} fresh=true");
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

fn declares_unit_test(tokens: &[String]) -> bool {
    attributes(tokens)
        .iter()
        .any(|attribute| attribute.iter().any(|t| t == "test"))
}

/// The rows at main's tip. Each check counts by its answer, its newest result, a whole run's or a part's, at a commit
/// on main's line at or before the tip, and a pass there only while nothing it reads has changed since (decision 197).
pub struct Ledger {
    rows: Vec<Row>,
    must_have: (usize, usize),
    apps: (usize, usize, usize),
    all: (usize, usize),
    main: bool,
}

impl Ledger {
    fn no_rows(main: bool) -> Ledger {
        Ledger {
            rows: Vec::new(),
            must_have: (0, 0),
            apps: (0, 0, 0),
            all: (0, 0),
            main,
        }
    }
}

struct Row {
    id: String,
    route: String,
    must_have: bool,
    held: Option<String>,
    checks: Vec<Covering>,
    plants: Vec<PlantState>,
    met: bool,
}

struct Covering {
    name: String,
    invariant: Option<String>,
    owner: Option<String>,
    route: String,
    ran: bool,
    failing: bool,
    counts: bool,
    last_pass: Option<String>,
    answer: Option<String>,
    stale: bool,
    seed_red: Option<(u64, String)>,
    seeds: Option<u64>,
    /// For a suite invariant, how many of its answer's seeds passed with it saying it judged one or more events: only
    /// those count for its covers (`DstLine::judged_on`).
    judged_on: Option<u64>,
    twice_only_on: Option<u64>,
    red: Option<String>,
    /// A plant in `plants/` at the tip, caught against this scenario on its line, that stands as its red when no
    /// `RED.md` line counts (`History::plant_red`).
    red_plant: Option<String>,
    green: Option<String>,
}

struct PlantState {
    name: String,
    check: String,
    invariant: Option<String>,
    by: Option<String>,
    verdict: String,
    commit: Option<String>,
    stale: bool,
}

impl PlantState {
    fn caught(&self) -> bool {
        self.verdict == "caught" && !self.stale
    }
}

struct History {
    root: PathBuf,
    commits: Vec<String>,
    line: Vec<String>,
    records: HashMap<String, Vec<Record>>,
    dst: HashMap<String, Vec<DstLine>>,
    plants: HashMap<String, Vec<PlantLine>>,
    seeds_needed: u64,
    twice_first: Option<u64>,
    stale: RefCell<HashMap<String, bool>>,
    /// The plants in `plants/` at the tip they were read at, for `plant_red`.
    tip_plants: RefCell<Option<(String, Vec<plant::Plant>)>>,
    /// Each scenario's code (`scenario_code`) by its name and the blob of its file it was read from, for `same_code`.
    codes: RefCell<HashMap<(String, String), String>>,
}

fn records_by_commit(state: &Path) -> HashMap<String, Vec<Record>> {
    let mut records: HashMap<String, Vec<Record>> = HashMap::new();
    for record in all_records(state) {
        records.entry(record.commit.clone()).or_default().push(record);
    }
    records
}

fn failed(line: &DstLine, seed: u64) -> bool {
    line.assertion.contains(&seed) || line.crash.contains(&seed) || line.mismatch.contains(&seed)
}

fn read_lines<T>(path: &Path, parse: impl Fn(&str) -> Option<T>) -> Vec<T> {
    let text = fs::read_to_string(path).unwrap_or_default();
    text.lines().filter_map(parse).collect()
}

fn unit_folder(path: &str) -> String {
    let dir = path.rsplit_once('/').map_or("", |(dir, _)| dir);
    dir.split('/').take(3).collect::<Vec<_>>().join("/")
}

fn in_folder(path: &str, folder: &str) -> bool {
    path.strip_prefix(folder).is_some_and(|rest| rest.starts_with('/'))
}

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

fn main_shares(tokens: &[String], unit: &str) -> bool {
    let word = |i: usize| tokens.get(i).map_or("", String::as_str);
    (0..tokens.len()).any(|i| {
        let declares = i.checked_sub(1).is_some_and(|before| word(before) == "mod");
        let lists = word(i.saturating_add(1)) == "::"
            && matches!(word(i.saturating_add(2)), "SCENARIOS" | "KNOWN_FAILING" | "INVARIANTS");
        word(i) == unit && !declares && !lists
    })
}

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

/// Each commit's lines of one kind of answer, by commit. A state directory keeps them as `<kind>/<commit>`; the line's
/// per-run result files, as R2 keeps them under `line/dst/`, as `<commit>/<kind>`. The lines are the same either way:
/// what `dst` and `plant` write.
fn by_commit<T>(
    state: &Path,
    results: Option<&Path>,
    kind: &str,
    parse: impl Fn(&str) -> Option<T>,
) -> HashMap<String, Vec<T>> {
    let dir = results.map_or_else(|| state.join(kind), Path::to_path_buf);
    let mut found = HashMap::new();
    for entry in fs::read_dir(dir).into_iter().flatten().filter_map(|e| e.ok()) {
        let commit = entry.file_name().to_string_lossy().to_string();
        let file = if results.is_some() {
            entry.path().join(kind)
        } else {
            entry.path()
        };
        if file.is_file() {
            found.insert(commit, read_lines(&file, &parse));
        }
    }
    found
}

impl History {
    fn at(root: &Path, state: &Path, results: Option<&Path>, main: &str) -> Result<History> {
        let at_main = Tree::At(main.to_string());
        let dst = by_commit(state, results, "dst", DstLine::parse);
        let plants = by_commit(state, results, "plants", PlantLine::parse);
        let behind = |args: &[&str]| -> Result<Vec<String>> {
            if main.is_empty() {
                return Ok(Vec::new());
            }
            Ok(git(root, args)?.lines().map(str::to_string).collect())
        };
        Ok(History {
            root: root.to_path_buf(),
            commits: behind(&["rev-list", main])?,
            line: behind(&["rev-list", "--first-parent", main])?,
            records: records_by_commit(state),
            dst,
            plants,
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
            stale: RefCell::new(HashMap::new()),
            tip_plants: RefCell::new(None),
            codes: RefCell::new(HashMap::new()),
        })
    }

    /// A check's answer: the commit of its newest result on main's line at or before the tip, and whether it passed.
    /// Of two results at one commit the later one is the answer, and of two in one second the red one.
    fn answer(&self, name: &str) -> Option<(&String, bool)> {
        let said = |r: &Record| r.checks.iter().find(|c| c.0 == name).map(|c| (r.time, !c.1));
        let mut line = self.line.iter();
        line.find_map(|commit| Some((commit, !self.records.get(commit)?.iter().filter_map(said).max()?.1)))
    }

    fn counts(&self, name: &str) -> bool {
        let answer = self.answer(name);
        answer.is_some_and(|(at, ok)| ok && !self.stale_since(name, at))
    }

    /// Whether what this check reads, as `check --touched-by` judges it at the tip, changed from `since` to the tip.
    fn stale_since(&self, name: &str, since: &str) -> bool {
        let Some(tip) = self.line.first().filter(|tip| *tip != since) else {
            return false;
        };
        let key = format!("{name} {since} {tip}");
        if let Some(stale) = self.stale.borrow().get(&key) {
            return *stale;
        }
        let stale = match git_paths(&self.root, &["diff", "--name-only", "--no-renames", since, tip]) {
            Ok(changed) if changed.is_empty() => false,
            Ok(changed) => {
                let inputs = kept::inputs_at(&self.root, tip, name);
                let everything = starts_otherwise(&self.root, since, tip, &changed);
                stale_by(name, &inputs, &changed, everything)
            }
            Err(_) => true,
        };
        self.stale.borrow_mut().insert(key, stale);
        stale
    }

    fn script(&self, decl: &Decl) -> Covering {
        let passed = |record: &Record| record.checks.iter().any(|c| c.0 == decl.check && c.1);
        let answer = self.answer(&decl.check);
        let ran = answer.is_some_and(|(_, ok)| ok);
        let stale = answer.is_some_and(|(at, _)| self.stale_since(&decl.check, at));
        let last_pass = self
            .line
            .iter()
            .find(|c| self.records.get(*c).is_some_and(|rs| rs.iter().any(passed)));
        Covering {
            name: decl.check.clone(),
            invariant: None,
            owner: None,
            route: decl.route.clone(),
            ran,
            failing: answer.is_some_and(|(_, ok)| !ok),
            counts: ran && !stale,
            last_pass: last_pass.cloned(),
            answer: answer.map(|(at, _)| at.clone()),
            stale,
            seed_red: None,
            seeds: None,
            judged_on: None,
            twice_only_on: None,
            red: None,
            red_plant: None,
            green: None,
        }
    }

    fn passed_at(&self, name: &str, commit: &str) -> bool {
        let lines = self.dst.get(commit).into_iter().flatten();
        let mut lines = lines.filter(|l| l.scenario == name).peekable();
        lines.peek().is_some() && lines.all(DstLine::clean)
    }

    fn scenario(&self, decl: &Decl) -> Covering {
        let name = decl.check.as_str();
        let along: Vec<(&String, Vec<&DstLine>)> = self
            .line
            .iter()
            .filter_map(|commit| {
                let lines = self.dst.get(commit)?.iter().filter(|l| l.scenario == name);
                let lines: Vec<&DstLine> = lines.collect();
                (!lines.is_empty()).then_some((commit, lines))
            })
            .collect();
        // A seed's answer is its own newest. A red one stays until a newer line clears it: one whose seeds ran for it,
        // not kept from an older pass, and for a mismatch one that ran that seed twice and compared.
        let seed_answer = |seed: u64| {
            let (mut passed, mut fresh, mut compared) = (None, false, false);
            for (at, lines) in &along {
                let ran: Vec<&&DstLine> = lines.iter().filter(|l| l.ran(seed) || failed(l, seed)).collect();
                if ran.iter().any(|l| failed(l, seed)) {
                    let mismatch = ran.iter().any(|l| l.mismatch.contains(&seed));
                    let other = ran
                        .iter()
                        .any(|l| l.assertion.contains(&seed) || l.crash.contains(&seed));
                    if (mismatch && !compared) || (other && !fresh) {
                        return Some((*at, false));
                    }
                } else if !ran.is_empty() {
                    passed = passed.or(Some(*at));
                    fresh |= ran.iter().any(|l| l.fresh);
                    compared |= ran.iter().any(|l| l.fresh && l.compared(seed));
                }
            }
            passed.map(|at| (at, true))
        };
        let lines_along = along.iter().flat_map(|(_, lines)| lines.iter());
        let mut failed_seeds = lines_along.flat_map(|l| l.assertion.iter().chain(&l.crash).chain(&l.mismatch));
        let seed_red = failed_seeds.find_map(|&seed| match seed_answer(seed) {
            Some((at, false)) => Some((seed, at.clone())),
            _ => None,
        });
        let (answer, at_answer) = along.first().cloned().unzip();
        let at_answer = at_answer.unwrap_or_default();
        let stale = answer.is_some_and(|at| self.stale_since("60-dst", at));
        let ran = !at_answer.is_empty() && seed_red.is_none();
        let repeated = at_answer.iter().filter(|l| l.repeated_enough(self.twice_first));
        let answers = repeated.max_by_key(|l| (l.seeds, l.twice));
        let seeds = answers.map(|l| l.seeds);
        let as_it_stands = |c: &String| {
            self.commits
                .first()
                .is_some_and(|tip| self.same_code(name, &decl.file, c, tip))
        };
        let mut passes = self.commits.iter().rev().filter(|c| self.passed_at(name, c));
        let green = passes.find(|c| as_it_stands(c));
        let fresh_pass = |(at, ok): (&String, bool)| ok && !self.stale_since("60-dst", at);
        let passes_now = |seed: u64| seed_answer(seed).is_some_and(fresh_pass);
        let red = green.and_then(|green| self.red_before(name, &decl.file, green, passes_now));
        let red_plant = green
            .filter(|_| red.is_none())
            .and_then(|_| self.plant_red(name, &decl.file));
        let shown = decl.invariant.is_some() || red.is_some() || red_plant.is_some();
        // A suite invariant counts for its covers only on the seeds where it said it judged one or more events: a pass
        // on which it judged nothing is no evidence of what it covers.
        let judged_on = decl
            .invariant
            .as_ref()
            .map(|invariant| answers.map_or(0, |l| l.judged_on(invariant)));
        let enough = |n: u64| n >= self.seeds_needed;
        Covering {
            name: name.to_string(),
            invariant: decl.invariant.clone(),
            owner: decl.owner.clone(),
            route: decl.route.clone(),
            ran,
            failing: seed_red.is_some(),
            counts: ran && !stale && shown && seeds.is_some_and(enough) && judged_on.is_none_or(enough),
            last_pass: self.commits.iter().find(|c| self.passed_at(name, c)).cloned(),
            answer: answer.cloned(),
            stale,
            seed_red,
            seeds,
            judged_on,
            twice_only_on: answers.filter(|l| !l.twice).map(|l| l.repeated),
            red,
            red_plant,
            green: green.cloned(),
        }
    }

    fn red_before(&self, name: &str, file: &str, green: &str, passes_now: impl Fn(u64) -> bool) -> Option<String> {
        let tip = self.commits.first()?;
        let parent = git_opt(&self.root, &["rev-parse", "--verify", "--quiet", &format!("{green}^")])?;
        let lines = red_lines(&self.root, &Tree::At(parent));
        let reds = lines.iter().filter_map(|line| parse_red(line));
        let reds = reds.map(|red| red.with_full_commit(&self.root));
        let mut reds = reds.filter(|red| red.scenario == name && self.seen_failing(red) && passes_now(red.seed));
        reds.find_map(|red| {
            let before = red.commit != green && is_ancestor(&self.root, &red.commit, green);
            let same = before
                && self.same_scenario(name, file, &red.commit, green)
                && self.same_code(name, file, &red.commit, tip);
            (same && self.code_changed(&red.commit, green)).then(|| red.commit.clone())
        })
    }

    fn same_scenario(&self, name: &str, file: &str, from: &str, to: &str) -> bool {
        if !self.same_code(name, file, from, to) {
            return false;
        }
        let args = ["diff", "--name-status", "--no-renames", from, to, "--"];
        let args: Vec<&str> = args.into_iter().chain(["scenarios", SCENARIO_CRATE]).collect();
        let Ok(changed) = git_paths(&self.root, &args) else {
            return false;
        };
        let own = unit_folder(file);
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
            if path == file {
                return true;
            }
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

    /// Whether the scenario `name`'s code in its file (`scenario_code`) is the same at `from` and `to`, the file being
    /// at both: the rule of red's test of a scenario unchanged (W-ledger-file-granularity).
    fn same_code(&self, name: &str, file: &str, from: &str, to: &str) -> bool {
        let blob = |commit: &str| {
            git_opt(
                &self.root,
                &["rev-parse", "--verify", "--quiet", &format!("{commit}:{file}")],
            )
        };
        let (Some(at_from), Some(at_to)) = (blob(from), blob(to)) else {
            return false;
        };
        if at_from == at_to {
            return true;
        }
        let (Some(code_from), Some(code_to)) = (self.code(name, &at_from), self.code(name, &at_to)) else {
            return false;
        };
        code_from == code_to
    }

    /// The scenario `name`'s code in the file blob `blob`, read once.
    fn code(&self, name: &str, blob: &str) -> Option<String> {
        let key = (name.to_string(), blob.to_string());
        if let Some(code) = self.codes.borrow().get(&key) {
            return Some(code.clone());
        }
        let text = git_raw(&self.root, &["cat-file", "blob", blob]).ok()?;
        let code = scenario_code(&text, name);
        self.codes.borrow_mut().insert(key, code.clone());
        Some(code)
    }

    fn speaks_for_another(&self, name: &str, path: &str, commit: &str) -> bool {
        let text = Tree::At(commit.to_string()).read(&self.root, path).unwrap_or_default();
        let found = parse_decls(path, &text);
        !found.is_empty() && found.iter().all(|decl| decl.check != name)
    }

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

    fn seen_failing(&self, red: &Red) -> bool {
        let lines = self.dst.get(&red.commit).into_iter().flatten();
        lines
            .filter(|l| l.scenario == red.scenario)
            .any(|l| l.assertion.contains(&red.seed))
    }

    /// A scenario's red as a plant (the rule of red's second form, docs/VERIFICATION.md "Red before green"): a plant
    /// in `plants/` at the tip whose check is the scenario, caught on its line by a run nothing it reads has changed
    /// since, at a commit where the scenario's code (`scenario_code`) is the tip's. It shows the scenario fails on the
    /// bug it is there to catch, on the code as it stands, which is what a `RED.md` line shows of the code before it.
    fn plant_red(&self, name: &str, file: &str) -> Option<String> {
        let tip = self.commits.first()?;
        if self.tip_plants.borrow().as_ref().is_none_or(|(at, _)| at != tip) {
            let read = plant::load(&self.root, &Tree::At(tip.clone()));
            *self.tip_plants.borrow_mut() = Some((tip.clone(), read));
        }
        let held = self.tip_plants.borrow();
        let (_, plants) = held.as_ref()?;
        let mut of_it = plants.iter().filter(|p| p.check == name && p.invariant.is_none());
        of_it.find_map(|p| {
            let state = self.plant(p);
            let at = state.commit.as_deref().filter(|_| state.caught())?;
            self.same_code(name, file, at, tip)
                .then(|| format!("plants/{}/{}", p.id, p.name))
        })
    }

    fn plant(&self, plant: &plant::Plant) -> PlantState {
        let key = format!("{}/{}", plant.id, plant.name);
        let is_it = |l: &&PlantLine| l.key == key && l.check == plant.check;
        let mut line = self.line.iter();
        let found = line.find_map(|commit| Some((commit, self.plants.get(commit)?.iter().rev().find(is_it)?)));
        // A record from before UNCONFIRMED said "caught" of such a plant on any exit 1.
        let unconfirmed = plant.line.is_none() && plant.invariant.is_none();
        let said = |line: &PlantLine| match line.verdict.as_str() {
            "caught" if unconfirmed => plant::UNCONFIRMED.to_string(),
            verdict => verdict.to_string(),
        };
        PlantState {
            name: plant.name.clone(),
            check: plant.check.clone(),
            invariant: plant.invariant.clone(),
            by: plant.by.clone(),
            verdict: found.map_or("not run".to_string(), |(_, line)| said(line)),
            commit: found.map(|(commit, _)| commit.clone()),
            stale: found.is_some_and(|(commit, _)| self.stale_since("70-plants", commit)),
        }
    }
}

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
        answer: None,
        stale: false,
        seed_red: None,
        seeds: None,
        judged_on: None,
        twice_only_on: None,
        red: None,
        red_plant: None,
        green: None,
    };
    let plant = |invariant: Option<&str>, verdict: &str, by: Option<&str>| PlantState {
        name: "a-bug".to_string(),
        check: "a_storm_holds_every_invariant".to_string(),
        invariant: invariant.map(str::to_string),
        by: by.map(str::to_string),
        verdict: verdict.to_string(),
        commit: None,
        stale: false,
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

fn counts_for(check: &Covering, plants: &[PlantState]) -> bool {
    let against = |p: &&PlantState| {
        p.check == check.name
            && p.invariant == check.invariant
            && p.by.is_some()
            && check.owner.is_some()
            && p.by != check.owner
    };
    check.counts && (check.invariant.is_none() || plants.iter().filter(against).any(PlantState::caught))
}

/// The ledger at `main`. Its dst and plant answers come from `results`, a copy of the line's per-run result files, when
/// given, and else from the state directory.
pub fn compute(root: &Path, state: &Path, results: Option<&Path>, main: &str) -> Result<Ledger> {
    if main.is_empty() {
        return Ok(Ledger::no_rows(false));
    }
    let on_main = History::at(root, state, results, main)?;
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
        let route = route_of.get(&id).cloned().unwrap_or_default();
        let counted: Vec<bool> = checks.iter().map(|c| counts_for(c, &plants)).collect();
        let mut checks = checks;
        for (check, counts) in checks.iter_mut().zip(counted) {
            check.counts = counts;
        }
        let by_route = |c: &&Covering| c.route == route && c.counts;
        let caught = |p: &PlantState| {
            p.caught()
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
    let passed = |prefix: &str, app: &String| on_main.counts(&format!("{prefix}-{app}"));
    let admitted = apps.iter().filter(|app| passed("admit", app)).count();
    let parity = apps.iter().filter(|app| passed("parity", app)).count();
    let must_met = rows.iter().filter(|r| r.must_have && r.met).count();
    let met = rows.iter().filter(|r| r.met).count();
    Ok(Ledger {
        must_have: (must_met, must_have.len()),
        apps: (admitted, parity, apps.len()),
        all: (met, rows.len()),
        main: true,
        rows,
    })
}

fn short(commit: &str) -> &str {
    commit.get(..12).unwrap_or(commit)
}

fn red_seed(red: Option<&(u64, String)>) -> String {
    match red {
        Some((seed, at)) => format!("{{\"seed\":{seed},\"at\":{}}}", quote(at)),
        None => "null".to_string(),
    }
}

fn answered(commit: Option<&str>, stale: bool) -> String {
    match commit {
        Some(commit) if stale => format!(", stale since {}", short(commit)),
        Some(commit) => format!(" at {}", short(commit)),
        None => String::new(),
    }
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
            println!("  in these answers each dst seed ran once and only a sample ran twice, not every seed twice");
        }
        if !self.main {
            println!("there is no main yet, so no row counts");
        } else if self.rows.is_empty() {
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
                let of = check
                    .invariant
                    .as_ref()
                    .map_or_else(String::new, |i| format!(", invariant {i}"));
                let mut line = format!("    {}{of} [{}]", check.name, check.route);
                line.push_str(match (check.ran, check.failing) {
                    (true, _) => " ran",
                    (_, true) => " red",
                    _ => " no answer",
                });
                line.push_str(&answered(check.answer.as_deref(), check.stale));
                if let Some((seed, at)) = &check.seed_red {
                    line.push_str(&format!(", seed {seed} red at {}", short(at)));
                }
                if let Some(commit) = &check.last_pass {
                    line.push_str(&format!(", last pass {}", short(commit)));
                }
                if let Some(seeds) = check.seeds {
                    line.push_str(&format!(" on {seeds} seeds"));
                }
                if let Some(judged) = check.judged_on {
                    line.push_str(&format!(", judging one or more events on {judged} of them"));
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
                    match (&check.red, &check.red_plant, &check.green) {
                        (Some(red), _, Some(green)) => {
                            line.push_str(&format!(", red {} before green {}", short(red), short(green)));
                        }
                        (None, Some(plant), Some(green)) => {
                            line.push_str(&format!(", red by its plant {plant}, green {}", short(green)));
                        }
                        _ => line.push_str(", no red before green"),
                    }
                }
                println!("{line}");
            }
            for plant in &row.plants {
                let at = answered(plant.commit.as_deref(), plant.stale);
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
                            "{{\"check\":{},\"invariant\":{},\"route\":{},\"ran\":{},\"failing\":{},\"counts\":{},\"answer\":{},\"stale\":{},\"red_seed\":{},\"last_pass\":{},\"seeds\":{},\"judged_on\":{},\"twice_only_on\":{},\"red\":{},\"red_plant\":{},\"green\":{}}}",
                            quote(&c.name),
                            or_null(&c.invariant),
                            quote(&c.route),
                            c.ran,
                            c.failing,
                            c.counts,
                            or_null(&c.answer),
                            c.stale,
                            red_seed(c.seed_red.as_ref()),
                            or_null(&c.last_pass),
                            c.seeds.map_or("null".to_string(), |n| n.to_string()),
                            c.judged_on.map_or("null".to_string(), |n| n.to_string()),
                            c.twice_only_on.map_or("null".to_string(), |n| n.to_string()),
                            or_null(&c.red),
                            or_null(&c.red_plant),
                            or_null(&c.green),
                        )
                    })
                    .collect();
                let plants: Vec<String> = row
                    .plants
                    .iter()
                    .map(|p| {
                        format!(
                            "{{\"plant\":{},\"check\":{},\"invariant\":{},\"verdict\":{},\"caught\":{},\"commit\":{},\"stale\":{}}}",
                            quote(&p.name),
                            quote(&p.check),
                            or_null(&p.invariant),
                            quote(&p.verdict),
                            p.caught(),
                            or_null(&p.commit),
                            p.stale,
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
            "\"numbers\":{{\"must_have\":{{\"met\":{must_met},\"of\":{must_of}}},\"apps\":{{\"admitted\":{admitted},\"parity\":{parity},\"of\":{apps}}},\"all\":{{\"met\":{met},\"of\":{all}}}}},\"rows\":[{}]",
            rows.join(",")
        )
    }
}

pub fn only_adds_lines(root: &Path, path: &str, from: &str, to: &str) -> bool {
    let literal = format!(":(literal){path}");
    let numbers = git(root, &["diff", "--numstat", "--no-renames", from, to, "--", &literal]);
    numbers.is_ok_and(|text| text.split_whitespace().nth(1) == Some("0"))
}
