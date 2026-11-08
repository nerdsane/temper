//! The structure checks: can the wrong thing even compile?
//!
//! `core-build` (C-02), `crate-graph` (C-06) and `no-escapes` (C-16). `checks/crates.txt` is the
//! one file that classifies crates. Exit 1 means a rule is broken; exit 2 means the check could
//! not run. Both fail a landing, but only exit 1 catches a plant.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::json::Json;
use crate::source::{rust_files, scan, std_paths};
use crate::{Result, repo_root};

/// The target with no operating system that core crates build for (C-02).
const NO_OS_TARGET: &str = "x86_64-unknown-none";
/// What the compiler says when code on that target reaches std.
const REACHES_STD: [&str; 2] = [
    "can't find crate for `std`",
    "unresolved module or unlinked crate `std`",
];
/// Standard library modules only an `os` crate may name.
const OS_MODULES: [&str; 6] = ["fs", "env", "process", "net", "os", "thread"];
/// The lints kernel crates inherit, every one at forbid level (C-16).
const FORBIDDEN_LINTS: [&str; 8] = [
    "unsafe_code",
    "allow_attributes",
    "dbg_macro",
    "expect_used",
    "panic",
    "todo",
    "unimplemented",
    "unwrap_used",
];
/// Verus trust escapes, wherever they appear in kernel code.
const TRUST_ESCAPES: [&str; 5] = [
    "external_body",
    "external_fn_specification",
    "external_type_specification",
    "external_trait_specification",
    "assume_specification",
];

// ---- the classification ----

struct Classes {
    crates: BTreeMap<String, (String, Vec<String>)>,
    groups: BTreeMap<String, BTreeSet<String>>,
}

impl Classes {
    fn load(root: &Path) -> Result<Classes> {
        let path = root.join("checks/crates.txt");
        let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut classes = Classes {
            crates: BTreeMap::new(),
            groups: BTreeMap::new(),
        };
        for line in text.lines().map(str::trim).filter(|l| !l.starts_with('#')) {
            let words: Vec<&str> = line.split_whitespace().collect();
            match words[..] {
                [] => {}
                ["crate", name, class, ref may @ ..] => {
                    let may = may.iter().map(|m| m.to_string()).collect();
                    classes.crates.insert(name.to_string(), (class.to_string(), may));
                }
                ["group", name, ref members @ ..] => {
                    let members = members.iter().map(|m| m.to_string()).collect();
                    classes.groups.insert(name.to_string(), members);
                }
                _ => return Err(format!("{}: can't read line: {line}", path.display())),
            }
        }
        Ok(classes)
    }

    fn class(&self, name: &str) -> Option<&str> {
        self.crates.get(name).map(|(class, _)| class.as_str())
    }

    fn may(&self, name: &str, what: &str) -> bool {
        self.crates
            .get(name)
            .is_some_and(|(_, may)| may.iter().any(|m| m == what))
    }

    fn is_kernel(&self, name: &str) -> bool {
        matches!(self.class(name), Some("core" | "kernel"))
    }

    fn in_group(&self, group: &str, name: &str) -> bool {
        self.groups.get(group).is_some_and(|members| members.contains(name))
    }
}

// ---- cargo metadata ----

pub struct Member {
    pub name: String,
    dir: PathBuf,
    features: Vec<String>,
    deps: Vec<Dep>,
    target_kinds: Vec<String>,
}

struct Dep {
    name: String,
    from_registry: bool,
    path: Option<PathBuf>,
}

/// A failed query is an error and never an empty answer: v1's dependency check passed when its
/// query failed.
fn cargo_metadata(root: &Path, extra: &[&str]) -> Result<Json> {
    let out = Command::new("cargo")
        .args(["metadata", "--format-version", "1"])
        .args(extra)
        .current_dir(root)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cargo metadata: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "cargo metadata: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Json::parse(&String::from_utf8_lossy(&out.stdout)).map_err(|e| format!("cargo metadata: {e}"))
}

/// The workspace's crates as their manifests declare them, and where it builds. This needs no
/// dependency resolved, so a rule still reads a manifest whose new dependency can't be fetched.
pub fn members(root: &Path) -> Result<(Vec<Member>, PathBuf)> {
    let metadata = cargo_metadata(root, &["--no-deps"])?;
    let mut members = Vec::new();
    for package in metadata.get("packages").arr() {
        let dir = PathBuf::from(package.get("manifest_path").str().unwrap_or_default());
        let deps = package.get("dependencies").arr().iter().map(|dep| Dep {
            name: dep.get("name").str().unwrap_or_default().to_string(),
            from_registry: dep.get("source").str().is_some(),
            path: dep.get("path").str().map(PathBuf::from),
        });
        let target_kinds = package.get("targets").arr().iter().flat_map(|t| t.get("kind").arr());
        members.push(Member {
            name: package.get("name").str().unwrap_or_default().to_string(),
            dir: dir.parent().map(Path::to_path_buf).unwrap_or_default(),
            features: package.get("features").keys().iter().map(|k| k.to_string()).collect(),
            deps: deps.collect(),
            target_kinds: target_kinds.filter_map(|k| k.str().map(str::to_string)).collect(),
        });
    }
    let target = metadata.get("target_directory").str().unwrap_or("target");
    Ok((members, PathBuf::from(target)))
}

/// Reports each broken rule; exit 1 when there is any.
fn verdict(check: &str, broken: &[String]) -> Result<bool> {
    for line in broken {
        println!("{check}: {line}");
    }
    if broken.is_empty() {
        println!("{check}: ok");
    }
    Ok(broken.is_empty())
}

/// The files of a crate as path and scan, read from disk.
fn scans(root: &Path, dir: &Path) -> Vec<(String, crate::source::Scan)> {
    let mut out = Vec::new();
    for path in rust_files(dir) {
        if let Ok(text) = fs::read_to_string(&path) {
            let shown = path.strip_prefix(root).unwrap_or(&path).display().to_string();
            out.push((shown, scan(&text)));
        }
    }
    out
}

// ---- core-build ----

pub fn core_build_cmd() -> Result<bool> {
    let root = repo_root()?;
    let classes = Classes::load(&root)?;
    let (members, _) = members(&root)?;
    // A core crate not built yet has nothing to check, so only those in the workspace count.
    let core_members: Vec<&Member> = members
        .iter()
        .filter(|m| classes.class(&m.name) == Some("core"))
        .collect();
    let core: BTreeSet<&str> = core_members.iter().map(|m| m.name.as_str()).collect();
    if core.is_empty() {
        return Err("no core crate is in the workspace, so there is nothing to build".to_string());
    }
    let mut broken = Vec::new();
    for member in core_members {
        let name = member.name.as_str();
        for feature in &member.features {
            broken.push(format!("{name} declares the feature {feature}"));
        }
        for dep in &member.deps {
            if !core.contains(dep.name.as_str()) || dep.from_registry {
                broken.push(format!("{name} depends on {}, outside the core", dep.name));
            }
        }
        for kind in member.target_kinds.iter().filter(|k| *k != "lib") {
            broken.push(format!("{name} has a {kind} target; a core crate is one library"));
        }
        for (file, scanned) in scans(&root, &member.dir) {
            for path in std_paths(&scanned.tokens) {
                broken.push(format!("{file} reaches std ({path})"));
            }
        }
    }
    // The manifests come first: a planted dependency may not even resolve.
    if broken.is_empty() {
        broken = build_with_no_os(&root, &core)?;
    }
    verdict("core-build", &broken)
}

/// Builds the core for the target with no operating system. Failing because the code reached std
/// breaks the rule. Failing any other way is not an answer, so it is an error.
fn build_with_no_os(root: &Path, core: &BTreeSet<&str>) -> Result<Vec<String>> {
    let mut command = Command::new("cargo");
    command.args(["build", "--locked", "--message-format=short", "--target", NO_OS_TARGET]);
    for name in core {
        command.args(["-p", name]);
    }
    let out = command
        .current_dir(root)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cargo build: {e}"))?;
    if out.status.success() {
        return Ok(Vec::new());
    }
    let stderr = String::from_utf8_lossy(&out.stderr);
    let reached: Vec<String> = stderr
        .lines()
        .filter(|line| REACHES_STD.iter().any(|words| line.contains(words)))
        .map(str::to_string)
        .collect();
    if reached.is_empty() {
        return Err(format!("the core did not build for {NO_OS_TARGET}:\n{stderr}"));
    }
    Ok(reached)
}

// ---- crate-graph ----

pub fn crate_graph_cmd() -> Result<bool> {
    let root = repo_root()?;
    let classes = Classes::load(&root)?;
    let (members, _) = members(&root)?;
    let vendor = root.join("vendor");
    let mut broken = Vec::new();

    let crates_dir = root.join("crates");
    for entry in fs::read_dir(&crates_dir).map_err(|e| format!("{}: {e}", crates_dir.display()))? {
        let dir = entry.map_err(|e| e.to_string())?.path();
        if dir.join("Cargo.toml").is_file() && !members.iter().any(|m| m.dir == dir) {
            broken.push(format!("{} is under crates/ but not in the workspace", dir.display()));
        }
    }
    for member in &members {
        let name = member.name.as_str();
        let Some(class) = classes.class(name) else {
            broken.push(format!("{name} is not listed in checks/crates.txt"));
            continue;
        };
        for dep in &member.deps {
            let dep_name = dep.name.as_str();
            if class == "tool" {
                broken.push(format!("{name} is std-only but depends on {dep_name}"));
            }
            if classes.in_group("os-crate", dep_name) && !classes.may(name, "os") {
                broken.push(format!("{name} depends on {dep_name}, which touches the OS"));
            }
            let in_vendor = dep.path.as_ref().is_some_and(|p| p.starts_with(&vendor));
            if in_vendor && !classes.may(name, "runtime") {
                broken.push(format!("{name} depends on the pinned runtime ({dep_name})"));
            }
        }
        let direct: BTreeSet<&str> = member.deps.iter().map(|d| d.name.as_str()).collect();
        broken.extend(link_rules(&classes, name, &direct));
        if class != "tool" && !classes.may(name, "os") {
            for (file, scanned) in scans(&root, &member.dir) {
                for path in std_paths(&scanned.tokens) {
                    if reaches_os(&path) {
                        broken.push(format!("{file} calls std::{path}; only the I/O crate may"));
                    }
                }
            }
        }
    }

    // Then what is really linked, through every dependency. If the rules above are already broken,
    // the graph may not resolve, and it has nothing to add.
    match cargo_metadata(&root, &["--locked"]) {
        Ok(full) => {
            let graph = Graph::new(&full, &vendor);
            for member in &members {
                let name = member.name.as_str();
                let linked = graph.linked(name);
                let linked: BTreeSet<&str> = linked.iter().map(String::as_str).collect();
                for line in link_rules(&classes, name, &linked) {
                    if !broken.contains(&line) {
                        broken.push(line);
                    }
                }
            }
        }
        Err(error) if broken.is_empty() => return Err(error),
        Err(_) => {}
    }
    verdict("crate-graph", &broken)
}

/// The rules about what a crate links, for its direct dependencies or for all of them.
fn link_rules(classes: &Classes, name: &str, linked: &BTreeSet<&str>) -> Vec<String> {
    let mut broken = Vec::new();
    for dep in linked {
        if classes.in_group("http-client", dep) && !classes.may(name, "http") {
            broken.push(format!("{name} links the HTTP client {dep}; only the door may"));
        }
        if name == "temper-serve" && classes.in_group("no-serve", dep) {
            broken.push(format!("temper-serve links {dep}; serving links no solver or verifier"));
        }
        if name == "temper-check" && classes.class(dep) != Some("core") {
            broken.push(format!(
                "temper-check links {dep}; the checking library links no runtime"
            ));
        }
        if classes.is_kernel(name) && classes.in_group("gate-only", dep) {
            broken.push(format!("{name} links {dep}, which only the gate may"));
        }
    }
    broken
}

fn reaches_os(path: &str) -> bool {
    if path == "as" || path.starts_with('*') {
        return true;
    }
    // `std::time::Duration` is plain data; the clocks are not.
    if let Some(rest) = path.strip_prefix("time::") {
        return !rest.starts_with("Duration");
    }
    path == "time"
        || OS_MODULES
            .iter()
            .any(|m| path == *m || path.starts_with(&format!("{m}::")))
}

/// The resolved dependency graph. Walks stop at the pinned runtime: what it links for itself, its
/// own bucket client included, is its own business.
struct Graph {
    names: HashMap<String, String>,
    edges: HashMap<String, Vec<String>>,
    pinned: BTreeSet<String>,
}

impl Graph {
    fn new(metadata: &Json, vendor: &Path) -> Graph {
        let mut graph = Graph {
            names: HashMap::new(),
            edges: HashMap::new(),
            pinned: BTreeSet::new(),
        };
        for package in metadata.get("packages").arr() {
            let id = package.get("id").str().unwrap_or_default().to_string();
            let manifest = package.get("manifest_path").str().unwrap_or_default();
            if Path::new(manifest).starts_with(vendor) {
                graph.pinned.insert(id.clone());
            }
            graph
                .names
                .insert(id, package.get("name").str().unwrap_or_default().to_string());
        }
        for node in metadata.get("resolve").get("nodes").arr() {
            let id = node.get("id").str().unwrap_or_default().to_string();
            let linked = node.get("deps").arr().iter().filter(|dep| {
                // A dev dependency links only into tests, which do not land.
                dep.get("dep_kinds")
                    .arr()
                    .iter()
                    .any(|k| k.get("kind").str() != Some("dev"))
            });
            let linked = linked.filter_map(|dep| dep.get("pkg").str().map(str::to_string));
            graph.edges.insert(id, linked.collect());
        }
        graph
    }

    /// The names of everything `name` links, itself excluded.
    fn linked(&self, name: &str) -> BTreeSet<String> {
        let mut seen = BTreeSet::new();
        let mut pending: Vec<&String> = self
            .names
            .iter()
            .filter(|(_, n)| *n == name)
            .map(|(id, _)| id)
            .collect();
        let starts: Vec<String> = pending.iter().map(|id| id.to_string()).collect();
        while let Some(id) = pending.pop() {
            if !seen.insert(id.clone()) || self.pinned.contains(id) {
                continue;
            }
            pending.extend(self.edges.get(id).into_iter().flatten());
        }
        seen.iter()
            .filter(|id| !starts.contains(id))
            .filter_map(|id| self.names.get(id).cloned())
            .collect()
    }
}

// ---- no-escapes ----

pub fn no_escapes_cmd() -> Result<bool> {
    let root = repo_root()?;
    let classes = Classes::load(&root)?;
    let (members, _) = members(&root)?;
    let mut broken = Vec::new();

    let manifest = root.join("Cargo.toml");
    let manifest = fs::read_to_string(&manifest).map_err(|e| format!("{}: {e}", manifest.display()))?;
    broken.extend(loose_lints(&manifest));

    for member in members.iter().filter(|m| classes.is_kernel(&m.name)) {
        let path = member.dir.join("Cargo.toml");
        let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        if !inherits_workspace_lints(&text) {
            broken.push(format!("{} does not set [lints] workspace = true", member.name));
        }
        for (file, scanned) in scans(&root, &member.dir) {
            for escape in escapes(&scanned.tokens) {
                broken.push(format!("{file}: {escape}"));
            }
            for comment in &scanned.comments {
                let is_escape = |word: &str| word.trim_matches(|c: char| !c.is_alphanumeric()).ends_with("-ok");
                if comment.split_whitespace().any(is_escape) {
                    broken.push(format!("{file}: escape comment: {}", comment.trim()));
                }
            }
        }
    }
    verdict("no-escapes", &broken)
}

/// Every workspace lint must be at forbid level, and none of the required ones may be missing.
fn loose_lints(manifest: &str) -> Vec<String> {
    let mut broken = Vec::new();
    let mut seen = BTreeSet::new();
    let mut in_lints = false;
    for line in manifest.lines().map(str::trim) {
        if line.starts_with('[') {
            in_lints = line.starts_with("[workspace.lints.");
        } else if in_lints && let Some((lint, level)) = line.split_once('=') {
            seen.insert(lint.trim().to_string());
            if !level.contains("forbid") {
                broken.push(format!("workspace lint {} is not at forbid level", lint.trim()));
            }
        }
    }
    for lint in FORBIDDEN_LINTS.iter().filter(|lint| !seen.contains(**lint)) {
        broken.push(format!("workspace lint {lint} is missing"));
    }
    broken
}

fn inherits_workspace_lints(manifest: &str) -> bool {
    let mut in_lints = false;
    for line in manifest.lines().map(str::trim) {
        if line.starts_with('[') {
            in_lints = line == "[lints]";
        } else if in_lints && line.replace(' ', "") == "workspace=true" {
            return true;
        }
    }
    false
}

/// Lint suppressions, expect attributes, Verus trust escapes and mutation-skip markers (C-16).
fn escapes(tokens: &[String]) -> Vec<String> {
    let word = |i: usize| tokens.get(i).map_or("", String::as_str);
    let mut found = Vec::new();
    for i in 0..tokens.len() {
        if word(i) == "#" {
            let open = if word(i + 1) == "!" { i + 2 } else { i + 1 };
            if word(open) == "[" && matches!(word(open + 1), "allow" | "expect" | "warn") {
                found.push(format!("lint suppression #[{}]", word(open + 1)));
            }
            if word(open) == "[" && word(open + 1) == "cfg_attr" {
                let end = (open..tokens.len()).find(|&j| word(j) == "]").unwrap_or(tokens.len());
                if tokens[open..end]
                    .iter()
                    .any(|t| matches!(t.as_str(), "allow" | "expect" | "warn"))
                {
                    found.push("lint suppression under cfg_attr".to_string());
                }
            }
        }
        if TRUST_ESCAPES.contains(&word(i)) {
            found.push(format!("Verus trust escape {}", word(i)));
        }
        if matches!(word(i), "assume" | "admit") && word(i + 1) == "(" {
            found.push(format!("Verus trust escape {}()", word(i)));
        }
        if word(i) == "verifier" && word(i + 1) == "::" && word(i + 2).starts_with("external") {
            found.push(format!("Verus trust escape verifier::{}", word(i + 2)));
        }
        if word(i) == "mutants" && word(i + 1) == "::" {
            found.push(format!("mutation-skip marker mutants::{}", word(i + 2)));
        }
    }
    found
}
