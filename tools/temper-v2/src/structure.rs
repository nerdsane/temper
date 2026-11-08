//! The structure checks: can the wrong thing even compile?
//!
//! `core-build` (C-02), `crate-graph` (C-06) and `no-escapes` (C-16). `checks/crates.txt` is the
//! one file that classifies crates. Exit 1 means a rule is broken; exit 2 means the check could
//! not run. Both fail a landing, but only exit 1 catches a plant.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use crate::json::Json;
use crate::source::{all_files, attributes, has_no_std, scan, source_files, std_uses};
use crate::{Result, cargo, repo_root, toml};

/// The target with no operating system that core crates build for (C-02).
const NO_OS_TARGET: &str = "x86_64-unknown-none";
/// The pinned runtime. Nothing else under `vendor/` counts as it.
const PINNED: &str = "vendor/temperd";
/// Where a workspace crate may live, so that a scan reaches it.
const MEMBER_DIRS: [&str; 3] = ["crates", "tools", "scenarios"];
/// What `std` holds that reaches no clock, file, socket, process, thread or environment. Only an
/// `os` crate may use the rest. `time` and `io` are named item by item below.
const PURE_STD: [&str; 49] = [
    "alloc",
    "any",
    "array",
    "ascii",
    "assert",
    "assert_eq",
    "assert_ne",
    "borrow",
    "boxed",
    "cell",
    "char",
    "clone",
    "cmp",
    "collections",
    "convert",
    "debug_assert",
    "default",
    "error",
    "f32",
    "f64",
    "fmt",
    "format",
    "future",
    "hash",
    "hint",
    "iter",
    "marker",
    "matches",
    "mem",
    "num",
    "ops",
    "option",
    "panic",
    "pin",
    "prelude",
    "primitive",
    "ptr",
    "rc",
    "result",
    "slice",
    "str",
    "string",
    "sync",
    "task",
    "unreachable",
    "vec",
    "write",
    "writeln",
    "macros",
];
const PURE_STD_ITEMS: [&str; 10] = [
    "time::Duration",
    "io::Error",
    "io::ErrorKind",
    "io::Result",
    "io::Read",
    "io::Write",
    "io::Seek",
    "io::SeekFrom",
    "io::BufRead",
    "io::Cursor",
];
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
    uses: BTreeMap<String, BTreeSet<String>>,
}

impl Classes {
    fn load(root: &Path) -> Result<Classes> {
        let path = root.join("checks/crates.txt");
        let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut classes = Classes {
            crates: BTreeMap::new(),
            groups: BTreeMap::new(),
            uses: BTreeMap::new(),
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
                ["uses", name, ref deps @ ..] => {
                    let deps = deps.iter().map(|d| d.to_string()).collect();
                    classes.uses.insert(name.to_string(), deps);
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

    fn uses(&self, name: &str, dep: &str) -> bool {
        self.uses.get(name).is_some_and(|deps| deps.contains(dep))
    }
}

// ---- cargo metadata ----

pub struct Member {
    pub name: String,
    pub target_kinds: Vec<String>,
    dir: PathBuf,
    features: Vec<String>,
    deps: Vec<Dep>,
    sources: Vec<PathBuf>,
}

struct Dep {
    name: String,
    from_registry: bool,
    path: Option<PathBuf>,
}

/// A path with its symlinks resolved, or as written if it does not exist.
pub fn real_path(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

/// A failed query is an error and never an empty answer: v1's dependency check passed when its
/// query failed.
fn cargo_metadata(root: &Path, extra: &[&str]) -> Result<Json> {
    let out = cargo()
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
        let manifest = PathBuf::from(package.get("manifest_path").str().unwrap_or_default());
        let deps = package.get("dependencies").arr().iter().map(|dep| Dep {
            name: dep.get("name").str().unwrap_or_default().to_string(),
            from_registry: dep.get("source").str().is_some(),
            path: dep.get("path").str().map(|p| real_path(Path::new(p))),
        });
        let targets = package.get("targets").arr();
        let target_kinds = targets.iter().flat_map(|t| t.get("kind").arr());
        let sources = targets.iter().filter_map(|t| t.get("src_path").str());
        members.push(Member {
            name: package.get("name").str().unwrap_or_default().to_string(),
            dir: real_path(manifest.parent().unwrap_or(Path::new("."))),
            features: package.get("features").keys().iter().map(|k| k.to_string()).collect(),
            deps: deps.collect(),
            target_kinds: target_kinds.filter_map(|k| k.str().map(str::to_string)).collect(),
            sources: sources.map(|s| real_path(Path::new(s))).collect(),
        });
    }
    let target = metadata.get("target_directory").str().unwrap_or("target");
    Ok((members, PathBuf::from(target)))
}

/// Reports each broken rule; exit 1 when there is any.
pub fn verdict(check: &str, broken: &[String]) -> Result<bool> {
    for line in broken {
        println!("{check}: {line}");
    }
    if broken.is_empty() {
        println!("{check}: ok");
    }
    Ok(broken.is_empty())
}

/// The files of a crate as path and tokens, read from disk. Every file counts, so what `include!`
/// or a macro's input brings in is here too.
fn scans(root: &Path, dir: &Path) -> Vec<(String, crate::source::Scan)> {
    let mut out = Vec::new();
    for path in source_files(dir, root) {
        if let Ok(bytes) = fs::read(&path) {
            let shown = path.strip_prefix(root).unwrap_or(&path).display().to_string();
            out.push((shown, scan(&String::from_utf8_lossy(&bytes))));
        }
    }
    out
}

/// Build settings that reach every compile from inside the tree: a wrapper can swap the target and
/// `--cap-lints` can lower every lint, with no attribute anywhere.
fn build_settings(root: &Path) -> Vec<String> {
    if root.join(".cargo").exists() {
        return vec![".cargo/ holds build settings; the checks build with none".to_string()];
    }
    Vec::new()
}

/// What makes rustc read a file the crate's own directory does not hold, or a file by a name the
/// reader can't see. The scans would then not read everything rustc reads.
fn reads_elsewhere(tokens: &[String]) -> Vec<String> {
    let mut found = Vec::new();
    if tokens.iter().any(|t| t == "include") {
        found.push("include! brings in code a reader can't see here".to_string());
    }
    if attributes(tokens)
        .iter()
        .any(|attribute| attribute.iter().any(|t| t == "path"))
    {
        found.push("#[path] brings in code a reader can't see here".to_string());
    }
    found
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
    let core_dirs: BTreeSet<&Path> = core_members.iter().map(|m| m.dir.as_path()).collect();
    if core.is_empty() {
        return Err("no core crate is in the workspace, so there is nothing to build".to_string());
    }
    let mut broken = build_settings(&root);
    for member in core_members {
        let name = member.name.as_str();
        for feature in &member.features {
            broken.push(format!("{name} declares the feature {feature}"));
        }
        for dep in &member.deps {
            // By path and not by name: a crate elsewhere can carry a core crate's name.
            if !dep.path.as_deref().is_some_and(|path| core_dirs.contains(path)) {
                broken.push(format!("{name} depends on {}, outside the core", dep.name));
            }
        }
        for kind in member.target_kinds.iter().filter(|k| *k != "lib") {
            broken.push(format!("{name} has a {kind} target; a core crate is one library"));
        }
        for source in &member.sources {
            if !source.starts_with(&member.dir) {
                broken.push(format!("{name} builds {}, outside its directory", source.display()));
            } else if !has_no_std(&scan(&fs::read_to_string(source).unwrap_or_default()).tokens) {
                broken.push(format!("{name} is not unconditionally #![no_std]"));
            }
        }
        for (file, scanned) in scans(&root, &member.dir) {
            if scanned.tokens.iter().any(|t| t == "std") {
                broken.push(format!("{file} names std"));
            }
            broken.extend(
                reads_elsewhere(&scanned.tokens)
                    .into_iter()
                    .map(|why| format!("{file}: {why}")),
            );
        }
    }
    // A planted dependency may not even resolve, so a build that can't answer adds nothing to a
    // rule already broken.
    match build_with_no_os(&root, &core) {
        Ok(reached) => broken.extend(reached),
        Err(error) if broken.is_empty() => return Err(error),
        Err(_) => {}
    }
    verdict("core-build", &broken)
}

/// Builds the core for the target with no operating system. Failing because the code reached std
/// breaks the rule, and the compiler's error code says so, not any text the code can print. Failing
/// any other way is not an answer, so it is an error.
fn build_with_no_os(root: &Path, core: &BTreeSet<&str>) -> Result<Vec<String>> {
    let mut command = cargo();
    command.args(["build", "--locked", "--message-format=json", "--target", NO_OS_TARGET]);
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
    let mut reached = Vec::new();
    let mut other = String::from_utf8_lossy(&out.stderr).to_string();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let Ok(message) = Json::parse(line) else { continue };
        let message = message.get("message");
        let text = message.get("message").str().unwrap_or_default();
        let code = message.get("code").get("code").str().unwrap_or_default();
        if matches!(code, "E0463" | "E0433") && text.contains("`std`") {
            reached.push(format!("building for {NO_OS_TARGET}: {text}"));
        } else if let Some(rendered) = message.get("rendered").str() {
            other.push_str(rendered);
        }
    }
    if reached.is_empty() {
        return Err(format!("the core did not build for {NO_OS_TARGET}:\n{other}"));
    }
    Ok(reached)
}

// ---- what must be deterministic ----

/// These whatever class `checks/crates.txt` gives them. Cargo refuses a name that is gone.
const DETERMINISTIC: [&str; 4] = ["temper-kernel", "temper-host", "temper-sim", "temper-scenarios"];

/// What the determinism linter reads: those, and every core crate in the workspace.
pub fn deterministic_crates(root: &Path) -> Result<BTreeSet<String>> {
    let classes = Classes::load(root)?;
    let (members, _) = members(root)?;
    let core = members.iter().filter(|m| classes.class(&m.name) == Some("core"));
    Ok(core
        .map(|m| m.name.clone())
        .chain(DETERMINISTIC.map(String::from))
        .collect())
}

// ---- crate-graph ----

pub fn crate_graph_cmd() -> Result<bool> {
    let root = repo_root()?;
    let classes = Classes::load(&root)?;
    let (members, _) = members(&root)?;
    let pinned = root.join(PINNED);
    let mut broken = Vec::new();

    let crates_dir = root.join("crates");
    if !crates_dir.is_dir() {
        return Err(format!("{} is missing", crates_dir.display()));
    }
    for file in all_files(&crates_dir, &root) {
        let dir = real_path(file.parent().unwrap_or(&crates_dir));
        if file.ends_with("Cargo.toml") && !members.iter().any(|m| m.dir == dir) {
            broken.push(format!("{} is under crates/ but not in the workspace", dir.display()));
        }
    }
    for member in &members {
        let name = member.name.as_str();
        if !MEMBER_DIRS.iter().any(|dir| member.dir.starts_with(root.join(dir))) {
            broken.push(format!(
                "{name} lives at {}, where no check looks",
                member.dir.display()
            ));
        }
        let Some(class) = classes.class(name) else {
            broken.push(format!("{name} is not listed in checks/crates.txt"));
            continue;
        };
        for dep in &member.deps {
            let dep_name = dep.name.as_str();
            if class == "tool" {
                broken.push(format!("{name} is std-only but depends on {dep_name}"));
            }
            if dep.from_registry && classes.is_kernel(name) && !classes.uses(name, dep_name) {
                broken.push(format!(
                    "{name} depends on {dep_name} from outside; checks/crates.txt does not say it uses it"
                ));
            }
            if dep.path.as_deref().is_some_and(|p| p.starts_with(&pinned)) && !classes.may(name, "runtime") {
                broken.push(format!("{name} depends on the pinned runtime ({dep_name})"));
            }
        }
        let direct: BTreeSet<&str> = member.deps.iter().map(|d| d.name.as_str()).collect();
        broken.extend(link_rules(&classes, name, &direct));
        if class != "tool" && !classes.may(name, "os") {
            for (file, scanned) in scans(&root, &member.dir) {
                for path in std_uses(&scanned.tokens).iter().filter(|p| !is_pure_std(p)) {
                    let what = if path.is_empty() {
                        "std by another name".to_string()
                    } else {
                        format!("std::{path}")
                    };
                    broken.push(format!("{file} reaches {what}; only the I/O crate may"));
                }
                broken.extend(
                    reads_elsewhere(&scanned.tokens)
                        .into_iter()
                        .map(|why| format!("{file}: {why}")),
                );
            }
        }
    }

    // Then what is really linked, through every dependency. If the rules above are already broken,
    // the graph may not resolve, and it has nothing to add.
    match cargo_metadata(&root, &["--locked"]) {
        Ok(full) => {
            let graph = Graph::new(&full, &pinned);
            for (name, dir) in graph.strays() {
                broken.push(format!(
                    "{name} is a path crate at {dir}, neither in the workspace nor the pinned runtime"
                ));
            }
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
        if classes.in_group("os-crate", dep) && !classes.may(name, "os") {
            broken.push(format!(
                "{name} links {dep}, which touches the OS; only the I/O crate may"
            ));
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
        if classes.is_kernel(name) && matches!(classes.class(dep), Some("harness" | "tool")) {
            broken.push(format!("{name} links {dep}, which ships in no node binary"));
        }
    }
    broken
}

/// Is this use of `std` one that reaches nothing outside the program? An empty path is a `std`
/// the scan can't follow.
fn is_pure_std(path: &str) -> bool {
    let module = path.split("::").next().unwrap_or_default();
    PURE_STD.contains(&module)
        || PURE_STD_ITEMS
            .iter()
            .any(|item| path == *item || path.starts_with(&format!("{item}::")))
}

/// The resolved dependency graph. Walks stop at the pinned runtime: what it links for itself, its
/// own bucket client and node transport included, is its own business.
struct Graph {
    names: HashMap<String, String>,
    edges: HashMap<String, Vec<String>>,
    workspace: BTreeSet<String>,
    pinned: BTreeSet<String>,
    /// The path crates that are neither workspace members nor the pinned runtime: name and place.
    strays: Vec<(String, String)>,
}

impl Graph {
    fn new(metadata: &Json, pinned_dir: &Path) -> Graph {
        let mut graph = Graph {
            names: HashMap::new(),
            edges: HashMap::new(),
            workspace: metadata
                .get("workspace_members")
                .arr()
                .iter()
                .filter_map(|id| id.str().map(str::to_string))
                .collect(),
            pinned: BTreeSet::new(),
            strays: Vec::new(),
        };
        for package in metadata.get("packages").arr() {
            let id = package.get("id").str().unwrap_or_default().to_string();
            let name = package.get("name").str().unwrap_or_default().to_string();
            // Through symlinks: the runtime under another name is still the runtime.
            let manifest = real_path(Path::new(package.get("manifest_path").str().unwrap_or_default()));
            let dir = manifest.parent().unwrap_or(Path::new(".")).to_path_buf();
            if dir.starts_with(pinned_dir) {
                graph.pinned.insert(id.clone());
            } else if package.get("source").str().is_none() && !graph.workspace.contains(&id) {
                graph.strays.push((name.clone(), dir.display().to_string()));
            }
            graph.names.insert(id, name);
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

    fn strays(&self) -> &[(String, String)] {
        &self.strays
    }

    /// The workspace crate of this name, and every package it reaches.
    fn walk(&self, name: &str) -> (BTreeSet<&String>, BTreeSet<&String>) {
        let starts: BTreeSet<&String> = self
            .workspace
            .iter()
            .filter(|id| self.names.get(*id).is_some_and(|n| n == name))
            .collect();
        let mut seen = BTreeSet::new();
        let mut pending: Vec<&String> = starts.iter().copied().collect();
        while let Some(id) = pending.pop() {
            if !seen.insert(id) || self.pinned.contains(id) {
                continue;
            }
            pending.extend(self.edges.get(id).into_iter().flatten());
        }
        (starts, seen)
    }

    /// The names of everything `name` links, itself excluded.
    fn linked(&self, name: &str) -> BTreeSet<String> {
        let (starts, seen) = self.walk(name);
        seen.difference(&starts)
            .filter_map(|id| self.names.get(*id).cloned())
            .collect()
    }

    fn reaches_pinned(&self, name: &str) -> bool {
        self.walk(name).1.iter().any(|id| self.pinned.contains(*id))
    }
}

/// A scenario counts only if it runs the simulator over the pinned runtime's real engine (C-09).
/// Says why not, when it does not.
pub fn scenarios_miss_the_simulator(root: &Path, binary: &str) -> Result<Option<String>> {
    let full = cargo_metadata(root, &["--locked"])?;
    let graph = Graph::new(&full, &root.join(PINNED));
    if !graph.linked(binary).contains("temper-sim") {
        return Ok(Some(format!("{binary} does not link temper-sim")));
    }
    if !graph.reaches_pinned("temper-sim") {
        return Ok(Some("temper-sim does not link the pinned runtime".to_string()));
    }
    Ok(None)
}

/// The unit tests the compiler itself finds in the workspace, however their attributes are spelled.
pub fn compiled_unit_tests(root: &Path) -> Result<Vec<String>> {
    let out = cargo()
        .args(["test", "--workspace", "--lib", "--bins", "--locked", "--", "--list"])
        .current_dir(root)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cargo test: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "listing tests failed:\n{}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let listed = String::from_utf8_lossy(&out.stdout).to_string();
    let tests = listed
        .lines()
        .filter(|l| l.ends_with(": test") || l.ends_with(": benchmark"));
    Ok(tests.map(str::to_string).collect())
}

// ---- no-escapes ----

pub fn no_escapes_cmd() -> Result<bool> {
    let root = repo_root()?;
    let classes = Classes::load(&root)?;
    let (members, _) = members(&root)?;
    let mut broken = build_settings(&root);

    let manifest = root.join("Cargo.toml");
    let manifest = fs::read_to_string(&manifest).map_err(|e| format!("{}: {e}", manifest.display()))?;
    broken.extend(loose_lints(
        &toml::entries(&manifest).map_err(|e| format!("Cargo.toml: {e}"))?,
    ));

    for member in members.iter().filter(|m| classes.is_kernel(&m.name)) {
        let path = member.dir.join("Cargo.toml");
        let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let entries = toml::entries(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        if !entries
            .iter()
            .any(|(key, value)| key == "lints.workspace" && value == "true")
        {
            broken.push(format!("{} does not set [lints] workspace = true", member.name));
        }
        // These run code at build time, or read what no scan reads.
        for kind in member
            .target_kinds
            .iter()
            .filter(|k| matches!(k.as_str(), "custom-build" | "proc-macro"))
        {
            broken.push(format!("{} has a {kind} target", member.name));
        }
        for source in member.sources.iter().filter(|s| !s.starts_with(&member.dir)) {
            broken.push(format!(
                "{} builds {}, outside its directory",
                member.name,
                source.display()
            ));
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
fn loose_lints(entries: &[(String, String)]) -> Vec<String> {
    let mut broken = Vec::new();
    let mut seen = BTreeSet::new();
    for (key, value) in entries {
        let Some(lint) = key.strip_prefix("workspace.lints.") else {
            continue;
        };
        // A lint is `tool.name = "level"`, or a table holding `level`, `priority` and the like.
        let parts: Vec<&str> = lint.split('.').collect();
        let (name, level) = match parts[..] {
            [_, name] => (name, value.as_str()),
            [_, name, "level"] => (name, value.as_str()),
            _ => continue,
        };
        seen.insert(name.to_string());
        if level != "forbid" {
            broken.push(format!("workspace lint {name} is at {level}, not forbid"));
        }
    }
    for lint in FORBIDDEN_LINTS.iter().filter(|lint| !seen.contains(**lint)) {
        broken.push(format!("workspace lint {lint} is missing"));
    }
    broken
}

/// Lint suppressions, expect attributes, Verus trust escapes, mutation-skip markers, and what brings
/// in code no scan sees (C-16).
fn escapes(tokens: &[String]) -> Vec<String> {
    let word = |i: usize| tokens.get(i).map_or("", String::as_str);
    let mut found = reads_elsewhere(tokens);
    for attribute in attributes(tokens) {
        let has = |name: &str| attribute.iter().any(|t| t == name);
        for suppression in ["allow", "expect", "warn"] {
            if has(suppression) {
                found.push(format!("lint suppression #[{suppression}]"));
            }
        }
        // Built from macro input, it could be any of these, and the token would not be here.
        if has("$") {
            found.push("an attribute built from a macro's input".to_string());
        }
        if has("verifier") && attribute.iter().any(|t| t.starts_with("external")) {
            found.push("Verus trust escape verifier external".to_string());
        }
    }
    for i in 0..tokens.len() {
        if TRUST_ESCAPES.contains(&word(i)) {
            found.push(format!("Verus trust escape {}", word(i)));
        }
        if matches!(word(i), "assume" | "admit") && word(i + 1) == "(" {
            found.push(format!("Verus trust escape {}()", word(i)));
        }
        if word(i) == "mutants" && word(i + 1) == "::" {
            found.push(format!("mutation-skip marker mutants::{}", word(i + 2)));
        }
    }
    found
}
